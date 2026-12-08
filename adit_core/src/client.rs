//! The interface's side of the conversation with the service.

use crate::events::Event;
use crate::protocol::{
    read_frame, write_frame, FromService, ToService, HELLO_LIMIT, MAX_REQUEST, MAX_RESPONSE,
    PROTOCOL,
};
use crate::service::read_info;
use crate::util::{Ctx, R};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::{broadcast, mpsc, oneshot, Notify};
use tokio::time::{sleep, timeout};

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<R<Value>>>>>;

pub struct Client {
    out: mpsc::UnboundedSender<ToService>,
    pending: Pending,
    next: AtomicU64,
    events: broadcast::Sender<Event>,
    /// Listening since before the first message, so the opening picture is never missed.
    first: Mutex<Option<broadcast::Receiver<Event>>>,
    alive: Arc<AtomicBool>,
    closed: Arc<Notify>,
    pub pid: u32,
    pub version: String,
    pub build: String,
}

impl Client {
    /// Connects to the running service named by `service.json`.
    pub async fn connect(root: &Path, who: &str) -> R<Self> {
        let info = read_info(root).ok_or("The Adit service is not running")?;
        let mut stream = timeout(
            Duration::from_secs(3),
            TcpStream::connect(("127.0.0.1", info.port)),
        )
        .await
        .map_err(|_| "The Adit service did not answer".to_string())?
        .map_err(|_| "The Adit service is not running".to_string())?;
        let _ = stream.set_nodelay(true);
        let hello = ToService::Hello {
            token: info.token,
            protocol: PROTOCOL,
            client: who.to_string(),
        };
        write_frame(&mut stream, &hello, HELLO_LIMIT)
            .await
            .ctx("Could not greet the service")?;
        let welcome = timeout(
            Duration::from_secs(5),
            read_frame::<_, FromService>(&mut stream, HELLO_LIMIT),
        )
        .await
        .map_err(|_| "The Adit service did not answer".to_string())?
        .ctx("The Adit service sent something unexpected")?;
        let (pid, version, build) = match welcome {
            Some(FromService::Welcome {
                pid,
                version,
                build,
                ..
            }) => (pid, version, build),
            Some(FromService::Refused { reason }) => return Err(reason),
            _ => return Err("The Adit service sent something unexpected".into()),
        };

        let (mut reader, mut writer) = stream.into_split();
        let (out, mut queue) = mpsc::unbounded_channel::<ToService>();
        let pending: Pending = Arc::default();
        let (events, first) = broadcast::channel(2048);
        let alive = Arc::new(AtomicBool::new(true));
        let closed = Arc::new(Notify::new());

        tokio::spawn(async move {
            while let Some(message) = queue.recv().await {
                if write_frame(&mut writer, &message, MAX_REQUEST)
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
        {
            let (pending, events, alive, closed) = (
                pending.clone(),
                events.clone(),
                alive.clone(),
                closed.clone(),
            );
            tokio::spawn(async move {
                while let Ok(Some(message)) =
                    read_frame::<_, FromService>(&mut reader, MAX_RESPONSE).await
                {
                    match message {
                        FromService::Reply { id, ok, err } => {
                            let waiting = pending
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .remove(&id);
                            if let Some(tx) = waiting {
                                let _ = tx.send(match err {
                                    Some(e) => Err(e),
                                    None => Ok(ok.unwrap_or(Value::Null)),
                                });
                            }
                        }
                        FromService::Event { name, payload } => {
                            let _ = events.send(Event { name, payload });
                        }
                        _ => {}
                    }
                }
                alive.store(false, Ordering::SeqCst);
                let dropped: Vec<_> = pending
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .drain()
                    .collect();
                for (_, tx) in dropped {
                    let _ = tx.send(Err("The Adit service stopped".into()));
                }
                closed.notify_waiters();
                closed.notify_one();
            });
        }
        Ok(Self {
            out,
            pending,
            next: AtomicU64::new(1),
            events,
            first: Mutex::new(Some(first)),
            alive,
            closed,
            pid,
            version,
            build,
        })
    }

    pub async fn call(&self, method: &str, args: Value) -> R<Value> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err("The Adit service stopped".into());
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, tx);
        let call = ToService::Call {
            id,
            method: method.to_string(),
            args,
        };
        if self.out.send(call).is_err() {
            self.pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&id);
            return Err("The Adit service stopped".into());
        }
        rx.await
            .unwrap_or_else(|_| Err("The Adit service stopped".into()))
    }

    /// The first subscriber also gets what arrived before it asked.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.first
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_else(|| self.events.subscribe())
    }

    /// Whether the service was started by an earlier build of Adit.
    pub fn outdated(&self) -> bool {
        crate::update::is_outdated(&self.version, &self.build)
    }

    /// Stops the service when no server or file operation would be interrupted.
    pub async fn retire_if_idle(&self, root: &Path) -> bool {
        let Ok(status) = self.call("can_close", serde_json::json!({})).await else {
            return false;
        };
        // anything unreadable counts as busy
        if status["active"].as_bool() != Some(false) || status["running"].as_u64() != Some(0) {
            return false;
        }
        // the reply can be lost as the service exits, so wait for it to withdraw service.json
        let _ = self.call("quit", serde_json::json!({})).await;
        for _ in 0..100 {
            if read_info(root).is_none_or(|info| info.pid != self.pid) {
                return true;
            }
            sleep(Duration::from_millis(100)).await;
        }
        false
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Resolves once the connection is gone.
    pub async fn closed(&self) {
        while self.is_alive() {
            let _ = timeout(Duration::from_millis(500), self.closed.notified()).await;
        }
    }
}

/// Starts the service as a hidden background process that outlives this one.
pub fn spawn_service(exe: &Path) -> R<()> {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--service").stdin(std::process::Stdio::null());
    // a development build keeps the terminal it was started from, so the service's logging shows there
    if !cfg!(debug_assertions) {
        cmd.stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
    }
    #[cfg(all(windows, debug_assertions))]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0200);
    }
    #[cfg(all(windows, not(debug_assertions)))]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED: u32 = 0x0000_0008;
        const NEW_GROUP: u32 = 0x0000_0200;
        const NO_WINDOW: u32 = 0x0800_0000;
        const BREAKAWAY: u32 = 0x0100_0000;
        // breaking away keeps the service alive when whatever launched the window ends its job,
        // but it fails when that job forbids it, so fall back to a plain detached start
        let base = DETACHED | NEW_GROUP | NO_WINDOW;
        if cmd.creation_flags(base | BREAKAWAY).spawn().is_ok() {
            return Ok(());
        }
        cmd.creation_flags(base);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start the Adit service: {e}"))
}

/// Connects to the service, starting it first when it is not running.
pub async fn connect_or_start(root: &Path, exe: &Path, who: &str) -> R<Client> {
    if let Ok(client) = Client::connect(root, who).await {
        return Ok(client);
    }
    spawn_service(exe)?;
    let mut last = "The Adit service did not start".to_string();
    for _ in 0..60 {
        sleep(Duration::from_millis(250)).await;
        match Client::connect(root, who).await {
            Ok(client) => return Ok(client),
            Err(e) => last = e,
        }
    }
    Err(last)
}
