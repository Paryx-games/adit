//! The tray icon, which outlives the window, and the notifications that go with it.

use crate::link::Link;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewWindowBuilder};
use tauri_plugin_notification::NotificationExt;

const ID: &str = "main";

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", "Open Adit", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", "Stop servers and quit", true, None::<&str>)?,
        ],
    )?;
    let mut tray = TrayIconBuilder::with_id(ID)
        .tooltip("Adit")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => open_window(app),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn build_window(app: &AppHandle) -> tauri::Result<()> {
    if let Some(config) = app.config().app.windows.first() {
        WebviewWindowBuilder::from_config(app, config)?.build()?;
    }
    Ok(())
}

/// Brings the window back, making a new one if it was closed to the tray.
pub fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let app = app.clone();
    // building a webview inside an event handler deadlocks on Windows
    tauri::async_runtime::spawn(async move {
        if let Err(e) = build_window(&app) {
            eprintln!("Could not open the window: {e}");
        }
    });
}

fn quit(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let link = app.state::<Arc<Link>>().inner().clone();
        let _ = link.call("quit", json!({})).await;
        app.exit(0);
    });
}

/// Keeps the tooltip saying what is running.
pub fn state(app: &AppHandle, snapshot: &Value) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let running: Vec<&str> = snapshot["servers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["status"] != "stopped")
        .filter_map(|s| s["name"].as_str())
        .collect();
    let text = if running.is_empty() {
        "Adit".to_string()
    } else {
        // Windows cuts tray tooltips off at 127 characters
        format!("Adit: {} running", running.join(", "))
            .chars()
            .take(127)
            .collect()
    };
    let _ = tray.set_tooltip(Some(text));
}

/// A Windows notification, unless the window is in front and already shows it.
pub fn alert(app: &AppHandle, payload: &Value) {
    let watching = app
        .get_webview_window("main")
        .is_some_and(|w| w.is_focused().unwrap_or(false));
    if watching {
        return;
    }
    let text = |key: &str| payload[key].as_str().unwrap_or_default().to_string();
    let _ = app
        .notification()
        .builder()
        .title(text("title"))
        .body(text("body"))
        .show();
}
