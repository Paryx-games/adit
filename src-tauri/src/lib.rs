//! Adit's window. It shows what the background service reports and forwards what you ask of it.

mod link;
mod tray;

use link::Link;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{Emitter, Manager, RunEvent, State, WindowEvent};

type L<'a> = State<'a, Arc<Link>>;

/// Runs the headless service and returns the process exit code.
pub fn run_service() -> i32 {
    let root = match adit_core::paths::data_dir() {
        Ok(root) => root,
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("Could not start the service: {e}");
            return 1;
        }
    };
    match runtime.block_on(adit_core::service::run(root)) {
        Ok(()) => 0,
        // two copies starting at once is not a failure, one of them simply wins
        Err(e) if e.contains("already running") => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Forwards a request to the service.
#[tauri::command]
async fn call(link: L<'_>, method: String, args: Option<Value>) -> Result<Value, String> {
    link.call(&method, args.unwrap_or_else(|| json!({}))).await
}

/// Opens a server's folder or file in the file manager. Only the interface can, the service has no desktop.
#[tauri::command]
async fn reveal(link: L<'_>, id: Option<String>, what: String, path: String) -> Result<(), String> {
    let target = link
        .call(
            "reveal_target",
            json!({ "id": id, "what": what, "path": path }),
        )
        .await?;
    let path = target["path"]
        .as_str()
        .ok_or("Nothing to open")?
        .to_string();
    if target["dir"].as_bool() == Some(true) {
        tauri_plugin_opener::open_path(path, None::<&str>)
            .map_err(|e| format!("Could not open the folder: {e}"))
    } else {
        // files are only shown in their folder, never executed
        tauri_plugin_opener::reveal_item_in_dir(path)
            .map_err(|e| format!("Could not show the file: {e}"))
    }
}

/// Closes the window and leaves the tray icon and the servers running.
#[tauri::command]
async fn close_window(app: tauri::AppHandle, running: Option<String>) {
    // closing the window leaves the servers going, which is easy to forget, so say so
    if let Some(names) = running.filter(|n| !n.trim().is_empty()) {
        use tauri_plugin_notification::NotificationExt;
        let _ = app
            .notification()
            .builder()
            .title("Adit is still running")
            .body(format!("{names} keeps running. Adit stays in the tray."))
            .show();
    }
    // the window goes, the process stays for the tray icon and its alerts
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.destroy();
    }
}

/// Stops every server cleanly, ends the service, then closes the window.
#[tauri::command]
async fn quit(app: tauri::AppHandle, link: L<'_>) -> Result<(), String> {
    link.quit().await;
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn service_outdated(link: L<'_>) -> Result<bool, String> {
    Ok(link.current().await.is_some_and(|c| c.outdated()))
}

/// Stops the service and its servers; the window then starts a service of its own build.
#[tauri::command]
async fn restart_service(link: L<'_>) -> Result<(), String> {
    // it may have been replaced while the question was on screen
    if link.current().await.is_some_and(|c| c.outdated()) {
        let _ = link.call("quit", json!({})).await;
    }
    Ok(())
}

/// Says that an update could not be installed, with the release page open to do it by hand.
fn update_failed(app: &tauri::AppHandle, then: impl FnOnce() + Send + 'static) {
    use tauri_plugin_dialog::DialogExt;
    let _ = tauri_plugin_opener::open_url(adit_core::update::LATEST_PAGE, None::<&str>);
    app.dialog()
        .message("Adit could not finish installing the update. The GitHub release page is open so you can install it by hand.")
        .title("Adit update")
        .show(move |_| then());
}

/// The same message for the developer page, without closing anything.
#[tauri::command]
async fn preview_update_failed(app: tauri::AppHandle) {
    update_failed(&app, || {});
}

/// Installs a downloaded update. The installer replaces the running program, so every server is
/// stopped before it starts.
#[tauri::command]
async fn update_install(app: tauri::AppHandle, link: L<'_>, version: String) -> Result<(), String> {
    let staged = link
        .call("update_stage", json!({ "version": version }))
        .await?;
    let path = staged["path"]
        .as_str()
        .ok_or("The update did not download")?
        .to_string();
    let sha = staged["sha256"]
        .as_str()
        .ok_or("The update did not download")?
        .to_string();
    let installer = std::path::PathBuf::from(&path);
    // checked before anything stops, so a bad download leaves the servers running
    let check = {
        let (installer, sha) = (installer.clone(), sha.clone());
        tokio::task::spawn_blocking(move || adit_core::update::check_staged(&installer, &sha))
    };
    if let Err(e) = check.await.map_err(|e| e.to_string()).and_then(|r| r) {
        let _ = link.call("update_discard", json!({ "path": path })).await;
        return Err(e);
    }
    link.quit().await;
    let launch =
        tokio::task::spawn_blocking(move || adit_core::update::launch_installer(&installer, &sha));
    if matches!(launch.await, Ok(Ok(()))) {
        app.exit(0);
    } else {
        // the service has already stopped, so there is nothing to go back to
        let exit = app.clone();
        update_failed(&app, move || exit.exit(0));
    }
    Ok(())
}

pub fn run(in_tray: bool) {
    let mut builder = tauri::Builder::default();
    // a second window would only be a second view of the same service, but test runs use their own data
    if std::env::var_os("ADIT_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|a| a == "--tray") {
                tray::open_window(app);
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let root = adit_core::paths::data_dir()?;
            let exe = std::env::current_exe()?;
            let link = Arc::new(Link::new(root, exe));
            adit_core::autostart::upgrade(&link.exe);
            app.manage(link.clone());
            tray::build(app.handle())?;
            if !in_tray {
                tray::build_window(app.handle())?;
            }
            tauri::async_runtime::spawn(link::supervise(app.handle().clone(), link));
            Ok(())
        })
        .on_window_event(|window, event| {
            // the page decides what closing means, because it depends on what is running
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.emit("close-requested", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            call,
            reveal,
            close_window,
            quit,
            update_install,
            preview_update_failed,
            service_outdated,
            restart_service
        ])
        .build(tauri::generate_context!())
        .expect("error while running Adit")
        .run(|_, event| {
            // closing the last window is not quitting, only an explicit exit carries a code
            if let RunEvent::ExitRequested {
                code: None, api, ..
            } = event
            {
                api.prevent_exit();
            }
        });
}
