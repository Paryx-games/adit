//! Keeps the interface connected to the service, starting or restarting it when needed.

use crate::tray;
use adit_core::client::{connect_or_start, Client};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::{broadcast::error::RecvError, RwLock};
use tokio::time::{interval, sleep, Instant};

pub struct Link {
    pub root: PathBuf,
    pub exe: PathBuf,
    client: RwLock<Option<Arc<Client>>>,
    /// Set when Adit is quitting, so the service it stops is not started again.
    quitting: AtomicBool,
}

impl Link {
    pub fn new(root: PathBuf, exe: PathBuf) -> Self {
        // taken before a rebuild can replace the file on disk
        adit_core::update::build_id();
        Self {
            root,
            exe,
            client: RwLock::new(None),
            quitting: AtomicBool::new(false),
        }
    }

    /// Stops the service for good; the window is expected to exit next.
    pub async fn quit(&self) {
        self.quitting.store(true, Ordering::SeqCst);
        // the service may already be gone, which is as good as quitting
        let _ = self.call("quit", json!({})).await;
    }

    pub async fn current(&self) -> Option<Arc<Client>> {
        self.client.read().await.clone()
    }

    /// Calls the service, waiting a while for it to come up, which covers the first start.
    pub async fn call(&self, method: &str, args: Value) -> Result<Value, String> {
        let until = Instant::now() + Duration::from_secs(25);
        loop {
            if let Some(client) = self.current().await {
                return client.call(method, args).await;
            }
            if Instant::now() > until {
                return Err("Could not reach the Adit service. It may still be starting.".into());
            }
            sleep(Duration::from_millis(150)).await;
        }
    }
}

/// Connects, forwards what the service says to the window, and reconnects when it goes away.
pub async fn supervise(app: AppHandle, link: Arc<Link>) {
    let mut failures = 0u32;
    // once per run, so a service that still differs afterwards is not restarted over and over
    let mut retired = false;
    while !link.quitting.load(Ordering::SeqCst) {
        match connect_or_start(&link.root, &link.exe, "interface").await {
            Ok(client) => {
                failures = 0;
                let client = Arc::new(client);
                if !retired && client.outdated() && client.retire_if_idle(&link.root).await {
                    retired = true;
                    continue;
                }
                let mut idle_check = interval(Duration::from_secs(30));
                let mut feed = client.subscribe();
                *link.client.write().await = Some(client.clone());
                let _ = app.emit(
                    "service-status",
                    json!({ "connected": true, "pid": client.pid, "version": client.version }),
                );
                if let Ok(snapshot) = client.call("snapshot", json!({})).await {
                    tray::state(&app, &snapshot);
                }
                loop {
                    tokio::select! {
                        event = feed.recv() => match event {
                            Ok(e) => {
                                match e.name.as_str() {
                                    "state" => tray::state(&app, &e.payload),
                                    "alert" => tray::alert(&app, &e.payload),
                                    _ => {}
                                }
                                let _ = app.emit(&e.name, e.payload);
                            }
                            Err(RecvError::Lagged(_)) => {}
                            Err(RecvError::Closed) => break,
                        },
                        () = client.closed() => break,
                        // a busy one is replaced as soon as its servers have stopped
                        _ = idle_check.tick(), if !retired && client.outdated() => {
                            if client.retire_if_idle(&link.root).await {
                                retired = true;
                                break;
                            }
                        }
                    }
                }
                *link.client.write().await = None;
                let _ = app.emit(
                    "service-status",
                    json!({ "connected": false, "error": null }),
                );
                // a service that vanished is started again straight away by the next round
            }
            Err(e) => {
                failures += 1;
                let _ = app.emit("service-status", json!({ "connected": false, "error": e }));
                sleep(Duration::from_secs(u64::from(failures.min(5)))).await;
            }
        }
    }
}
