//! Sleep when empty, wake on join.
//!
//! After a set time with nobody online, Adit stops the server to give its memory and CPU back, and
//! a small stand-in listens on the server's port. It answers the server list with "Sleeping, join
//! to wake it", and when someone joins it tells them to join again in a minute and starts the server.
//!
//! This is unlike Minecraft's own `pause-when-empty-seconds` (1.21.2 and later), which only stops
//! ticking: the process keeps its memory, and joining is instant. Adit also notices that pause, and
//! shows it, from the same count of how long the server has been empty.

use crate::core::{Core, Status};
use crate::util::now_ms;
use crate::{net, props, runtime};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};

/// Held by a sleeping server. Dropping it, as removing the server does, ends the stand-in.
pub struct Sleeper {
    stop: Option<oneshot::Sender<()>>,
    done: Option<oneshot::Receiver<()>>,
}

const CHECK: Duration = Duration::from_secs(15);
const SLEEPING: &str = "Sleeping, join to wake it";
const WAKING: &str = "Starting the server. Join again in a minute.";

/// Whether a version has Minecraft's own pause: 1.21.2 and later, and snapshots from 24w33a.
pub fn pauses(version: &str) -> bool {
    let v = version.trim();
    if let Some((year, week)) = v.split_once('w').filter(|(y, _)| y.len() == 2) {
        let year: u32 = year.parse().unwrap_or(0);
        let week: u32 = week.get(..2).and_then(|w| w.parse().ok()).unwrap_or(0);
        return (year, week) >= (24, 33);
    }
    let mut parts = v.split(['.', '-', ' ']);
    match (
        parts.next().and_then(|p| p.parse::<u32>().ok()),
        parts.next().and_then(|p| p.parse::<u32>().ok()),
    ) {
        (Some(1), Some(minor)) => {
            let patch: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
            (minor, patch) >= (21, 2)
        }
        (Some(major), _) => major > 1,
        _ => false,
    }
}

/// Seconds of nobody online before Minecraft pauses the server, or None when it never does.
pub fn pause_after(server_dir: &std::path::Path, version: &str) -> Option<i64> {
    if !pauses(version) {
        return None;
    }
    let secs = props::read(server_dir)
        .get("pause-when-empty-seconds")
        .map_or(Some(60), |v| v.trim().parse::<i64>().ok())?;
    (secs > 0).then_some(secs)
}

/// Watches running servers: marks Minecraft's own pause, and puts empty servers to sleep.
pub async fn run(core: Arc<Core>) {
    let mut tick = tokio::time::interval(CHECK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tick.tick().await;
        let now = now_ms();
        for server in core.servers() {
            if server.unmanaged() {
                continue;
            }
            let id = server.id.clone();
            let (running, empty_since, known, busy, faked) = core.live(&id, |l| {
                (
                    l.status == Status::Running,
                    l.empty_since,
                    l.pause_after.is_some(),
                    l.task.is_some(),
                    l.faked,
                )
            });
            if !running {
                continue;
            }
            if !known {
                let (dir, version) = (server.game_dir(), server.mc_version.clone());
                let after = tokio::task::spawn_blocking(move || pause_after(&dir, &version))
                    .await
                    .ok()
                    .flatten();
                core.live(&id, |l| l.pause_after = Some(after));
            }
            let Some(since) = empty_since else {
                continue;
            };
            let empty_for = now - since;
            let paused = core
                .live(&id, |l| l.pause_after.flatten())
                .is_some_and(|s| empty_for >= s * 1000);
            if core.live(&id, |l| std::mem::replace(&mut l.paused, paused) != paused) {
                core.changed();
            }
            let plan = server.sleep;
            if plan.enabled
                && !busy
                && !faked
                && empty_for >= i64::from(plan.after_mins.max(1)) * 60_000
            {
                put_to_sleep(&core, &id, plan.after_mins);
            }
        }
    }
}

fn put_to_sleep(core: &Arc<Core>, id: &str, mins: u32) {
    // checked again, as a player may have joined since the count was read
    let ready = core.live(id, |l| {
        let ok = l.status == Status::Running && l.players.is_empty() && l.empty_since.is_some();
        if ok {
            l.to_sleep = true;
        }
        ok
    });
    if !ready {
        return;
    }
    let span = if mins == 1 {
        "a minute".to_string()
    } else {
        format!("{mins} minutes")
    };
    core.log(id, "you", format!("Nobody has been online for {span}, so the server is going to sleep. It wakes when someone joins."));
    if let Err(e) = runtime::stop(core, id) {
        core.live(id, |l| l.to_sleep = false);
        core.log(
            id,
            "warn",
            format!("Could not put the server to sleep: {e}"),
        );
    }
}

pub fn is_sleeping(core: &Core, id: &str) -> bool {
    core.live(id, |l| l.sleeper.is_some())
}

/// Starts the stand-in once a server has stopped to sleep.
pub fn begin(core: &Arc<Core>, id: &str) {
    let (core, id) = (core.clone(), id.to_string());
    tokio::spawn(async move {
        let Ok(server) = core.server(&id) else { return };
        let dir = server.game_dir();
        let (port, ip) = tokio::task::spawn_blocking(move || {
            let p = props::read(&dir);
            let port = p
                .get("server-port")
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(25565u16);
            let ip = p
                .get("server-ip")
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            (port, ip)
        })
        .await
        .unwrap_or((25565, None));
        let address = ip.unwrap_or_else(|| "0.0.0.0".into());
        // the server has only just let the port go
        let mut listener = None;
        for _ in 0..10 {
            match TcpListener::bind((address.as_str(), port)).await {
                Ok(l) => {
                    listener = Some(l);
                    break;
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
            }
        }
        let Some(listener) = listener else {
            core.log(&id, "warn", format!("The server stopped, but Adit could not listen on port {port} to wake it, so it stays stopped."));
            net::close_for(&core, &id).await;
            return;
        };
        let (stop_tx, stop_rx) = oneshot::channel();
        let (done_tx, done_rx) = oneshot::channel();
        // the server may have been started or removed while the port was being taken
        let placed = core.live(&id, |l| {
            if l.status != Status::Stopped || l.sleeper.is_some() {
                return false;
            }
            l.sleeper = Some(Sleeper {
                stop: Some(stop_tx),
                done: Some(done_rx),
            });
            true
        });
        if !placed || core.server(&id).is_err() {
            return;
        }
        let version = server.mc_version.clone();
        let max = props::max_players(&server.game_dir());
        core.log(
            &id,
            "you",
            format!("Asleep. Listening on port {port} and waking when someone joins."),
        );
        core.changed();
        stand_in(core, id, listener, stop_rx, done_tx, version, max).await;
    });
}

async fn stand_in(
    core: Arc<Core>,
    id: String,
    listener: TcpListener,
    mut stop: oneshot::Receiver<()>,
    done: oneshot::Sender<()>,
    version: String,
    max: u32,
) {
    let (wake_tx, mut wake_rx) = mpsc::channel::<String>(4);
    let woke = loop {
        tokio::select! {
            _ = &mut stop => break None,
            who = wake_rx.recv() => break who,
            accepted = listener.accept() => {
                if let Ok((stream, _)) = accepted {
                    let (wake, version) = (wake_tx.clone(), version.clone());
                    tokio::spawn(async move {
                        let _ = tokio::time::timeout(Duration::from_secs(10), answer(stream, &version, max, wake)).await;
                    });
                }
            }
        }
    };
    drop(listener);
    let _ = done.send(());
    let Some(who) = woke else { return };
    // the stand-in is gone, so start can take the port; nobody else may have taken this sleep
    let ours = core.live(&id, |l| l.sleeper.take().is_some());
    if !ours {
        return;
    }
    core.log(
        &id,
        "you",
        format!("{who} is joining, so the server is waking up."),
    );
    core.changed();
    let line = format!("**Woken by:** {}", crate::discord::safe_text(&who, 32));
    crate::discord::notify(
        &core,
        &id,
        crate::discord::Event::Online,
        "is waking up",
        vec![line],
    );
    if let Err(e) = runtime::start(&core, &id).await {
        core.alert(&id, "did not wake", e);
    }
}

/// Ends the stand-in and waits until its port is free. Does nothing for a server that is awake.
pub async fn end(core: &Core, id: &str) {
    let Some(mut sleeper) = core.live(id, |l| l.sleeper.take()) else {
        return;
    };
    drop(sleeper.stop.take());
    if let Some(done) = sleeper.done.take() {
        let _ = tokio::time::timeout(Duration::from_secs(3), done).await;
    }
    core.changed();
}

/// Turns sleeping off for now: the stand-in goes and the server stays stopped.
pub async fn cancel(core: &Arc<Core>, id: &str) {
    end(core, id).await;
    core.log(id, "you", "No longer asleep. The server stays stopped.");
    net::close_for(core, id).await;
}

/* ---------- the little bit of the Minecraft protocol the stand-in speaks ---------- */

async fn read_varint(s: &mut TcpStream) -> Option<i32> {
    let mut value: i32 = 0;
    for i in 0..5 {
        let b = s.read_u8().await.ok()?;
        value |= i32::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn varint(mut v: i32, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v = ((v as u32) >> 7) as i32;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            return;
        }
    }
}

/// Reads one packet, refusing anything larger than a handshake could be.
async fn packet(s: &mut TcpStream) -> Option<Vec<u8>> {
    let len = read_varint(s).await?;
    if !(1..=1024).contains(&len) {
        return None;
    }
    let mut body = vec![0; len as usize];
    s.read_exact(&mut body).await.ok()?;
    Some(body)
}

fn take_varint(data: &mut &[u8]) -> Option<i32> {
    let mut value: i32 = 0;
    for i in 0..5 {
        let (&b, rest) = data.split_first()?;
        *data = rest;
        value |= i32::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn take_string(data: &mut &[u8]) -> Option<String> {
    let len = usize::try_from(take_varint(data)?).ok()?;
    if len > data.len() || len > 1024 {
        return None;
    }
    let (text, rest) = data.split_at(len);
    *data = rest;
    String::from_utf8(text.to_vec()).ok()
}

/// The handshake: protocol version and what the client wants next (1 status, 2 login, 3 transfer).
fn handshake(body: &[u8]) -> Option<(i32, i32)> {
    let mut data = body;
    if take_varint(&mut data)? != 0 {
        return None;
    }
    let protocol = take_varint(&mut data)?;
    take_string(&mut data)?;
    if data.len() < 2 {
        return None;
    }
    data = &data[2..];
    Some((protocol, take_varint(&mut data)?))
}

fn framed(id: i32, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(payload.len() + 5);
    varint(id, &mut body);
    body.extend_from_slice(payload);
    let mut out = Vec::with_capacity(body.len() + 5);
    varint(body.len() as i32, &mut out);
    out.extend(body);
    out
}

fn string_packet(id: i32, text: &str) -> Vec<u8> {
    let mut payload = Vec::with_capacity(text.len() + 5);
    varint(text.len() as i32, &mut payload);
    payload.extend_from_slice(text.as_bytes());
    framed(id, &payload)
}

/// What the server list shows: the client's own protocol, so it does not say "outdated".
pub fn status_json(protocol: i32, version: &str, max: u32) -> String {
    json!({
        "version": { "name": if version.is_empty() { "Sleeping" } else { version }, "protocol": protocol },
        "players": { "max": max, "online": 0, "sample": [] },
        "description": { "text": SLEEPING, "color": "gray" },
    })
    .to_string()
}

async fn answer(
    mut s: TcpStream,
    version: &str,
    max: u32,
    wake: mpsc::Sender<String>,
) -> Option<()> {
    let first = packet(&mut s).await?;
    let (protocol, next) = handshake(&first)?;
    match next {
        1 => {
            // status request, then a ping to echo
            let request = packet(&mut s).await?;
            if request.first() != Some(&0) {
                return None;
            }
            s.write_all(&string_packet(0, &status_json(protocol, version, max)))
                .await
                .ok()?;
            let ping = packet(&mut s).await?;
            if ping.len() == 9 && ping[0] == 1 {
                s.write_all(&framed(1, &ping[1..])).await.ok()?;
            }
        }
        2 | 3 => {
            // login start carries the player's name first
            let start = packet(&mut s).await?;
            let mut data = start.as_slice();
            let name = (take_varint(&mut data) == Some(0))
                .then(|| take_string(&mut data))
                .flatten()
                .unwrap_or_default();
            let reason = json!({ "text": WAKING }).to_string();
            s.write_all(&string_packet(0, &reason)).await.ok()?;
            let _ = s.flush().await;
            let who = if name.is_empty() {
                "Someone".to_string()
            } else {
                name
            };
            let _ = wake.send(who).await;
        }
        _ => {}
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handshake_bytes(protocol: i32, next: i32) -> Vec<u8> {
        let mut p = Vec::new();
        varint(protocol, &mut p);
        varint(9, &mut p);
        p.extend_from_slice(b"localhost");
        p.extend_from_slice(&25565u16.to_be_bytes());
        varint(next, &mut p);
        framed(0, &p)
    }

    #[test]
    fn versions_with_their_own_pause() {
        assert!(pauses("1.21.2"));
        assert!(pauses("1.21.11"));
        assert!(pauses("26.1"));
        assert!(pauses("24w33a"));
        assert!(!pauses("24w32a"));
        assert!(!pauses("1.21.1"));
        assert!(!pauses("1.20.4"));
        assert!(!pauses(""));
    }

    #[test]
    fn the_pause_follows_server_properties() {
        let d = tempfile::tempdir().unwrap();
        let props = |text: &str| std::fs::write(d.path().join("server.properties"), text).unwrap();
        assert_eq!(pause_after(d.path(), "1.21.4"), Some(60));
        props("pause-when-empty-seconds=-1\n");
        assert_eq!(pause_after(d.path(), "1.21.4"), None);
        props("pause-when-empty-seconds=300\n");
        assert_eq!(pause_after(d.path(), "1.21.4"), Some(300));
        assert_eq!(pause_after(d.path(), "1.20.4"), None);
        props("pause-when-empty-seconds=soon\n");
        assert_eq!(pause_after(d.path(), "1.21.4"), None);
    }

    #[test]
    fn varints_round_trip() {
        for v in [0, 1, 127, 128, 255, 25565, 2_097_151, 767] {
            let mut out = Vec::new();
            varint(v, &mut out);
            assert_eq!(take_varint(&mut out.as_slice()), Some(v));
        }
        let mut out = Vec::new();
        varint(300, &mut out);
        assert_eq!(out, [0xac, 0x02]);
    }

    #[test]
    fn handshakes_are_read_and_junk_refused() {
        let bytes = handshake_bytes(767, 1);
        let mut data = bytes.as_slice();
        let len = take_varint(&mut data).unwrap() as usize;
        assert_eq!(handshake(&data[..len]), Some((767, 1)));
        assert_eq!(handshake(&[0xfe, 0x01, 0xfa]), None);
        assert_eq!(handshake(&[]), None);
        let status = status_json(767, "1.21.4", 20);
        let v: serde_json::Value = serde_json::from_str(&status).unwrap();
        assert_eq!(v["version"]["protocol"], 767);
        assert_eq!(v["players"]["online"], 0);
        assert_eq!(v["description"]["text"], SLEEPING);
    }

    #[tokio::test]
    async fn the_stand_in_answers_the_server_list_and_wakes_on_join() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (wake_tx, mut wake_rx) = mpsc::channel(4);
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let (s, _) = listener.accept().await.unwrap();
                answer(s, "1.21.4", 20, wake_tx.clone()).await;
            }
        });

        // the server list: status, then ping
        let mut c = TcpStream::connect(addr).await.unwrap();
        c.write_all(&handshake_bytes(767, 1)).await.unwrap();
        c.write_all(&framed(0, &[])).await.unwrap();
        let reply = packet(&mut c).await.unwrap();
        let mut data = reply.as_slice();
        assert_eq!(take_varint(&mut data), Some(0));
        assert!(take_string(&mut data).unwrap().contains(SLEEPING));
        c.write_all(&framed(1, &42i64.to_be_bytes())).await.unwrap();
        let pong = packet(&mut c).await.unwrap();
        assert_eq!(pong[0], 1);
        assert_eq!(&pong[1..], &42i64.to_be_bytes());

        // joining: told to come back, and the server is woken
        let mut c = TcpStream::connect(addr).await.unwrap();
        c.write_all(&handshake_bytes(767, 2)).await.unwrap();
        let mut login = Vec::new();
        varint(5, &mut login);
        login.extend_from_slice(b"Steve");
        login.extend_from_slice(&[0; 16]);
        c.write_all(&framed(0, &login)).await.unwrap();
        let reply = packet(&mut c).await.unwrap();
        let mut data = reply.as_slice();
        assert_eq!(take_varint(&mut data), Some(0));
        assert!(take_string(&mut data).unwrap().contains("Join again"));
        assert_eq!(wake_rx.recv().await.as_deref(), Some("Steve"));
        server.await.unwrap();
    }
}
