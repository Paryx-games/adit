//! Adit, a local Minecraft server panel.

mod assets;
mod backups;
mod commands;
mod config;
mod content;
mod core;
mod curseforge;
mod discover;
mod download;
mod files;
mod inspect;
mod java;
mod job;
mod manage;
mod nbt;
mod parse;
mod players;
mod props;
mod providers;
mod rcon;
mod runtime;
mod skins;
mod util;
mod worlds;

use crate::core::Core;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Manager, WindowEvent};

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // ADIT_DATA_DIR keeps test runs away from real servers
    let root = match std::env::var_os("ADIT_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => app.path().app_data_dir()?,
    };
    std::fs::create_dir_all(&root)?;
    let file = root.join("panel.json");
    let store = match config::Store::load(&file) {
        Ok(s) => s,
        Err(e) => {
            // keep the damaged file for recovery rather than overwriting it
            let keep = root.join(format!("panel.damaged-{}.json", util::now_ms()));
            std::fs::rename(&file, &keep)?;
            eprintln!("{e}. Moved it to {}", keep.display());
            config::Store::default()
        }
    };
    let core = Arc::new(Core::new(root, app.handle().clone(), store));
    app.manage(core.clone());

    tauri::async_runtime::spawn(runtime::sampler(core.clone()));
    tauri::async_runtime::spawn(backups::scheduler(core.clone()));
    for server in core.servers() {
        if server.auto_start && server.installed {
            let core = core.clone();
            tauri::async_runtime::spawn(async move {
                let _ = runtime::start(&core, &server.id).await;
            });
        }
    }
    Ok(())
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    // a second copy would fight over the same servers, but test runs use their own data
    if std::env::var_os("ADIT_DATA_DIR").is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(setup)
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let core = window.state::<Arc<Core>>();
                if core.active() {
                    api.prevent_close();
                    let _ = window.emit("close-requested", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::feed,
            commands::clear_console,
            commands::system_info,
            commands::suggest_port,
            commands::versions,
            commands::create_server,
            commands::retry_install,
            commands::inspect_folder,
            commands::import_server,
            commands::update_server,
            commands::change_version,
            commands::delete_server,
            commands::accept_eula,
            commands::dismiss_error,
            commands::start_server,
            commands::stop_server,
            commands::restart_server,
            commands::kill_server,
            commands::send_command,
            commands::get_properties,
            commands::set_properties,
            commands::player_data,
            commands::player_action,
            commands::content_list,
            commands::content_search,
            commands::content_install,
            commands::content_update,
            commands::content_toggle,
            commands::content_remove,
            commands::content_add,
            commands::folder_scan,
            commands::folder_import,
            commands::curseforge_has_key,
            commands::curseforge_set_key,
            commands::files_list,
            commands::files_read,
            commands::files_write,
            commands::files_create,
            commands::files_rename,
            commands::files_delete,
            commands::files_import,
            commands::backups_list,
            commands::backup_create,
            commands::backup_restore,
            commands::backup_delete,
            commands::reveal,
            commands::java_list,
            commands::java_install,
            commands::save_settings,
            commands::quit,
            commands::player_skin,
            commands::player_detail,
            commands::player_change,
            commands::item_catalog,
            commands::item_icons,
            commands::worlds_list,
            commands::world_create,
            commands::world_activate,
            commands::world_duplicate,
            commands::world_delete,
            commands::world_reset,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Adit");
}
