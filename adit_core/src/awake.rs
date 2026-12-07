//! Keeps Windows from sleeping while a server runs, which would drop everyone playing.

use crate::core::Core;
use std::sync::Arc;
use std::time::Duration;

#[cfg(windows)]
fn hold(on: bool) {
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    let flags = if on {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe {
        SetThreadExecutionState(flags);
    }
}

#[cfg(not(windows))]
fn hold(_: bool) {}

pub async fn run(core: Arc<Core>) {
    // the request belongs to the thread that made it, so one thread has to make and drop it
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    std::thread::spawn(move || {
        while let Ok(on) = rx.recv() {
            hold(on);
        }
    });
    let mut held = false;
    loop {
        let wanted = !core.running().is_empty();
        if wanted != held {
            held = wanted;
            dev!("power", "keeping the computer awake: {held}");
            if tx.send(held).is_err() {
                return;
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}
