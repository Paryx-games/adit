//! The background service: owns the servers and answers interfaces on a loopback socket.
//!
//! It is the same executable as the interface, started with `--service`. Only one runs per data
//! folder. An interface finds it through `service.json`, which holds the port and a token that
//! every connection must present first.

use crate::config::Store;
use crate::core::Core;
use crate::protocol::{
    read_frame, same_secret, write_frame, FromService, ToService, HELLO_LIMIT, MAX_REQUEST,
    MAX_RESPONSE, PROTOCOL,
};
use crate::util::{random_secret, write_atomic, Ctx, R};
use crate::{api, awake, backups, net, runtime, schedule};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout, Instant};

pub const INFO_FILE: &str = "service.json";
const LOCK_FILE: &str = "service.lock";
/// How long a window may be away, for example while it reloads, before the service counts it gone.
const IDLE_GRACE: Duration = Duration::from_secs(20);
/// How long a service started without an interface waits for one before deciding nobody is coming.
const FIRST_CLIENT: Duration = Duration::from_secs(90);
/// Messages waiting to go to one window. Events missed while it is full come back as a full picture.
const OUTBOX: usize = 1024;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Info {
    pub port: u16,
    pub token: String,
    pub pid: u32,
    pub version: String,
}

pub fn info_path(root: &Path) -> PathBuf {
    root.join(INFO_FILE)
}

pub fn read_info(root: &Path) -> Option<Info> {
    serde_json::from_slice(&std::fs::read(info_path(root)).ok()?).ok()
}

/// Holds the exclusive lock that makes the service a singleton. Released when dropped or when
/// the process dies, so a crash never leaves a stale lock behind.
struct Lock(#[allow(dead_code)] File);

fn acquire_lock(root: &Path) -> R<Lock> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(LOCK_FILE))
        .ctx("Could not open the service lock")?;
    match file.try_lock() {
        Ok(()) => Ok(Lock(file)),
        Err(std::fs::TryLockError::WouldBlock) => Err("The Adit service is already running".into()),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("Could not lock the service: {e}")),
    }
}

/// Runs the service until it is asked to stop. Servers are stopped cleanly on the way out.
pub async fn run(root: PathBuf) -> R<()> {
    std::fs::create_dir_all(&root).ctx("Could not create the data folder")?;
    let _lock = acquire_lock(&root)?;
    crate::update::build_id();
    let store = Store::load_or_recover(&root)?;
    let core = Arc::new(Core::new(root.clone(), store));

    let listener = TcpListener::bind(("127.0.0.1", 0))
        .await
        .ctx("Could not open the service port")?;
    let info = Info {
        port: listener.local_addr().ctx("No service port")?.port(),
        token: random_secret(48),
        pid: std::process::id(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    };
    write_atomic(
        &info_path(&root),
        &serde_json::to_vec(&info).ctx("Could not encode service.json")?,
    )?;

    tokio::spawn(runtime::sampler(core.clone()));
    tokio::spawn(backups::scheduler(core.clone()));
    tokio::spawn(schedule::runner(core.clone()));
    tokio::spawn(housekeeping(core.clone()));
    tokio::spawn(awake::run(core.clone()));
    tokio::spawn(crate::discord::run(core.clone()));
    tokio::spawn(crate::sleep::run(core.clone()));
    runtime::startup(&core).await;

    let token = Arc::new(info.token.clone());
    let signalled = shutdown_signal();
    tokio::pin!(signalled);
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                if let Ok((stream, peer)) = accepted {
                    // the socket only listens on loopback, this is a second line of defence
                    if peer.ip().is_loopback() {
                        tokio::spawn(serve(core.clone(), token.clone(), stream));
                    }
                }
            }
            () = core.shutdown.notified() => break,
            () = &mut signalled => {
                runtime::shut_down(&core).await;
                break;
            }
        }
    }
    let _ = std::fs::remove_file(info_path(&root));
    Ok(())
}

/// Resolves when Windows or the user asks the process to end.
async fn shutdown_signal() {
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown};
        let (Ok(mut a), Ok(mut b), Ok(mut c), Ok(mut d), Ok(mut e)) = (
            ctrl_c(),
            ctrl_break(),
            ctrl_close(),
            ctrl_logoff(),
            ctrl_shutdown(),
        ) else {
            return std::future::pending().await;
        };
        tokio::select! {
            _ = a.recv() => {}
            _ = b.recv() => {}
            _ = c.recv() => {}
            _ = d.recv() => {}
            _ = e.recv() => {}
        }
    }
    #[cfg(not(windows))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Slow chores: router leases, old log files, and stopping when nobody needs the service.
async fn housekeeping(core: Arc<Core>) {
    let began = Instant::now();
    let mut idle_since: Option<Instant> = None;
    let mut last_renew = Instant::now();
    let mut last_prune = Instant::now();
    let mut seen_client = false;
    loop {
        sleep(Duration::from_secs(5)).await;
        if last_renew.elapsed() >= net::RENEW_EVERY {
            last_renew = Instant::now();
            net::renew_all(&core).await;
        }
        if last_prune.elapsed() >= Duration::from_secs(3600) {
            last_prune = Instant::now();
            let cap = u64::from(core.settings().server_log_mb) << 20;
            for server in core.servers() {
                crate::logs::prune_server_logs(&server.dir, cap);
            }
        }
        let clients = core.clients.load(Ordering::Relaxed);
        seen_client |= clients > 0;
        if core.settings().keep_running || clients > 0 {
            idle_since = None;
            continue;
        }
        // without a window and not meant to outlive one, the service has nothing left to do
        let waited = if seen_client {
            IDLE_GRACE
        } else {
            FIRST_CLIENT
        };
        let since = *idle_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= waited && began.elapsed() >= FIRST_CLIENT.min(waited) {
            runtime::shut_down(&core).await;
            core.shutdown.notify_one();
            return;
        }
    }
}

async fn serve(core: Arc<Core>, token: Arc<String>, stream: TcpStream) {
    let _ = stream.set_nodelay(true);
    let (mut reader, mut writer) = stream.into_split();

    let hello = timeout(
        Duration::from_secs(5),
        read_frame::<_, ToService>(&mut reader, HELLO_LIMIT),
    )
    .await;
    let accepted = matches!(
        &hello,
        Ok(Ok(Some(ToService::Hello { token: given, protocol, .. })))
            if *protocol == PROTOCOL && same_secret(given, &token)
    );
    if !accepted {
        let reason = match hello {
            Ok(Ok(Some(ToService::Hello { protocol, .. }))) if protocol != PROTOCOL => {
                "This Adit interface and service are different versions".to_string()
            }
            _ => "Not allowed".to_string(),
        };
        let _ = write_frame(&mut writer, &FromService::Refused { reason }, HELLO_LIMIT).await;
        return;
    }
    let welcome = FromService::Welcome {
        protocol: PROTOCOL,
        pid: std::process::id(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        build: crate::update::build_id().to_string(),
    };
    if write_frame(&mut writer, &welcome, HELLO_LIMIT)
        .await
        .is_err()
    {
        return;
    }
    core.clients.fetch_add(1, Ordering::Relaxed);

    // bounded, so a window that stops reading slows the service's sends instead of growing memory
    let (out, mut queue) = mpsc::channel::<FromService>(OUTBOX);
    let writer_task = tokio::spawn(async move {
        while let Some(message) = queue.recv().await {
            if write_frame(&mut writer, &message, MAX_RESPONSE)
                .await
                .is_err()
            {
                break;
            }
        }
    });

    let events = {
        let (core, out) = (core.clone(), out.clone());
        tokio::spawn(async move {
            let mut feed = core.events.subscribe();
            // a new interface starts from the current picture
            let _ = out.send(state_event(&core)).await;
            loop {
                match feed.recv().await {
                    Ok(e) => {
                        if out
                            .send(FromService::Event {
                                name: e.name,
                                payload: e.payload,
                            })
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    // too slow to keep up, so send the whole picture instead of the missed parts
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        if out.send(state_event(&core)).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        })
    };

    while let Ok(Some(message)) = read_frame::<_, ToService>(&mut reader, MAX_REQUEST).await {
        if let ToService::Call { id, method, args } = message {
            let (core, out) = (core.clone(), out.clone());
            tokio::spawn(async move {
                let reply = match api::call(&core, &method, args).await {
                    Ok(value) => FromService::Reply {
                        id,
                        ok: Some(value),
                        err: None,
                    },
                    Err(e) => FromService::Reply {
                        id,
                        ok: None,
                        err: Some(e),
                    },
                };
                let _ = out.send(reply).await;
            });
        }
    }
    events.abort();
    drop(out);
    let _ = writer_task.await;
    core.clients.fetch_sub(1, Ordering::Relaxed);
}

fn state_event(core: &Core) -> FromService {
    FromService::Event {
        name: "state".into(),
        payload: serde_json::to_value(core.snapshot()).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Client;

    async fn start() -> (tempfile::TempDir, tokio::task::JoinHandle<R<()>>) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let handle = tokio::spawn(run(root.clone()));
        for _ in 0..100 {
            if read_info(&root).is_some() {
                return (dir, handle);
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("the service never published service.json");
    }

    #[tokio::test]
    async fn an_interface_can_connect_ask_and_hear_events() {
        let (dir, service) = start().await;
        let client = Client::connect(dir.path(), "test").await.unwrap();
        let mut events = client.subscribe();
        let snapshot = client
            .call("snapshot", serde_json::json!({}))
            .await
            .unwrap();
        assert!(snapshot["servers"].as_array().unwrap().is_empty());
        // any change the service makes reaches every connected interface
        client
            .call("dismiss_error", serde_json::json!({ "id": "x" }))
            .await
            .unwrap();
        let mut heard = false;
        while let Ok(Ok(event)) = timeout(Duration::from_secs(3), events.recv()).await {
            if event.name == "state" {
                heard = true;
                break;
            }
        }
        assert!(heard, "no state event arrived");
        let err = client
            .call("no_such_call", serde_json::json!({}))
            .await
            .unwrap_err();
        assert!(err.contains("Unknown request"));
        client.call("quit", serde_json::json!({})).await.unwrap();
        timeout(Duration::from_secs(10), service)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(
            read_info(dir.path()).is_none(),
            "service.json should be removed on exit"
        );
    }

    #[tokio::test]
    async fn an_idle_service_can_be_retired() {
        let (dir, service) = start().await;
        let client = Client::connect(dir.path(), "test").await.unwrap();
        assert!(!client.outdated(), "the same build is not outdated");
        assert!(client.retire_if_idle(dir.path()).await);
        timeout(Duration::from_secs(10), service)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn a_wrong_token_is_refused() {
        let (dir, service) = start().await;
        let info = read_info(dir.path()).unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        let hello = ToService::Hello {
            token: "wrong".into(),
            protocol: PROTOCOL,
            client: "t".into(),
        };
        write_frame(&mut stream, &hello, HELLO_LIMIT).await.unwrap();
        match read_frame::<_, FromService>(&mut stream, HELLO_LIMIT)
            .await
            .unwrap()
        {
            Some(FromService::Refused { .. }) => {}
            other => panic!("expected a refusal, got {other:?}"),
        }
        service.abort();
    }

    #[tokio::test]
    async fn plain_http_gets_no_answer() {
        let (dir, service) = start().await;
        let info = read_info(dir.path()).unwrap();
        let mut stream = TcpStream::connect(("127.0.0.1", info.port)).await.unwrap();
        tokio::io::AsyncWriteExt::write_all(&mut stream, b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .await
            .unwrap();
        let mut buf = Vec::new();
        let _ = timeout(
            Duration::from_secs(6),
            tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut buf),
        )
        .await;
        assert!(!String::from_utf8_lossy(&buf).contains("HTTP/1.1 200"));
        service.abort();
    }

    #[tokio::test]
    async fn a_second_service_for_the_same_folder_refuses_to_start() {
        let (dir, service) = start().await;
        let second = run(dir.path().to_path_buf()).await;
        assert!(second.unwrap_err().contains("already running"));
        service.abort();
    }
}
