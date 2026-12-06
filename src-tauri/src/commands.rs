//! The functions the interface can call.

use crate::config::{Kind, Settings};
use crate::core::{Core, Line, Sample, Snapshot};
use crate::util::{Ctx, R};
use crate::{
    assets, backups, content, curseforge, discover, files, inspect, java, manage, players, props,
    providers, runtime, skins, worlds,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::net::UdpSocket;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;

type App<'a> = State<'a, Arc<Core>>;

/// Runs blocking disk work off the interface thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tokio::task::spawn_blocking(f).await.ctx("Task failed")?
}

#[tauri::command]
pub async fn snapshot(core: App<'_>) -> R<Snapshot> {
    Ok(core.snapshot())
}

#[derive(Serialize)]
pub struct Feed {
    console: Vec<Line>,
    history: Vec<Sample>,
}

#[tauri::command]
pub async fn feed(core: App<'_>, id: String) -> R<Feed> {
    core.server(&id)?;
    Ok(core.live(&id, |l| Feed {
        console: l.console.iter().cloned().collect(),
        history: l.history.iter().copied().collect(),
    }))
}

#[tauri::command]
pub async fn clear_console(core: App<'_>, id: String) -> R<()> {
    core.live(&id, |l| l.console.clear());
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct System {
    memory_mb: u64,
    lan_ip: String,
    data_dir: String,
    servers_dir: String,
    version: &'static str,
}

#[tauri::command]
pub async fn system_info(core: App<'_>) -> R<System> {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    // connecting a UDP socket sends nothing, it only reveals which local address would be used
    let lan_ip = UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("192.0.2.1:9")?;
            s.local_addr()
        })
        .map(|a| a.ip().to_string())
        .unwrap_or_default();
    Ok(System {
        memory_mb: sys.total_memory() / 1_048_576,
        lan_ip,
        data_dir: core.root.to_string_lossy().into_owned(),
        servers_dir: core.servers_dir().to_string_lossy().into_owned(),
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[tauri::command]
pub async fn suggest_port(core: App<'_>) -> R<u16> {
    let taken: Vec<u16> = core.servers().iter().map(|s| props::port(&s.dir)).collect();
    (25565..25665)
        .find(|p| !taken.contains(p) && std::net::TcpListener::bind(("0.0.0.0", *p)).is_ok())
        .ok_or_else(|| "No free port found".into())
}

#[tauri::command]
pub async fn versions(core: App<'_>, kind: Kind) -> R<Vec<providers::Version>> {
    providers::versions(&core.http, kind).await
}

#[tauri::command]
pub async fn create_server(core: App<'_>, request: manage::NewServer) -> R<String> {
    manage::create(&core, request).await
}

#[tauri::command]
pub async fn retry_install(core: App<'_>, id: String) -> R<()> {
    manage::spawn_install(&core, &id)
}

#[tauri::command]
pub async fn inspect_folder(path: String) -> R<manage::Found> {
    blocking(move || manage::inspect(Path::new(&path))).await
}

#[tauri::command]
pub async fn import_server(core: App<'_>, request: manage::Import) -> R<String> {
    manage::import(&core, request).await
}

#[tauri::command]
pub async fn update_server(core: App<'_>, id: String, patch: manage::Patch) -> R<()> {
    manage::update(&core, &id, patch)
}

#[tauri::command]
pub async fn change_version(core: App<'_>, id: String, version: String) -> R<()> {
    manage::change_version(&core, &id, &version).await
}

#[tauri::command]
pub async fn delete_server(core: App<'_>, id: String, delete_files: bool) -> R<()> {
    let core = core.inner().clone();
    blocking(move || manage::delete(&core, &id, delete_files)).await
}

#[tauri::command]
pub async fn accept_eula(core: App<'_>, id: String) -> R<()> {
    props::write_eula(&core.server(&id)?.dir)?;
    core.live(&id, |l| l.error = None);
    core.changed();
    Ok(())
}

#[tauri::command]
pub async fn dismiss_error(core: App<'_>, id: String) -> R<()> {
    core.live(&id, |l| l.error = None);
    core.changed();
    Ok(())
}

#[tauri::command]
pub async fn start_server(core: App<'_>, id: String) -> R<()> {
    runtime::start(&core, &id).await
}

#[tauri::command]
pub async fn stop_server(core: App<'_>, id: String) -> R<()> {
    runtime::stop(&core, &id)
}

#[tauri::command]
pub async fn restart_server(core: App<'_>, id: String) -> R<()> {
    runtime::restart(&core, &id).await
}

#[tauri::command]
pub async fn kill_server(core: App<'_>, id: String) -> R<()> {
    runtime::kill(&core, &id)
}

#[tauri::command]
pub async fn send_command(core: App<'_>, id: String, command: String) -> R<()> {
    runtime::send(&core, &id, &command)
}

#[tauri::command]
pub async fn get_properties(core: App<'_>, id: String) -> R<BTreeMap<String, String>> {
    Ok(props::read(&core.server(&id)?.dir))
}

#[tauri::command]
pub async fn set_properties(core: App<'_>, id: String, changes: BTreeMap<String, String>) -> R<()> {
    if let Some(p) = changes.get("server-port") {
        if !p.parse::<u16>().is_ok_and(|p| p > 0) {
            return Err("The port must be between 1 and 65535".into());
        }
    }
    props::update(&core.server(&id)?.dir, &changes)?;
    core.changed();
    Ok(())
}

#[tauri::command]
pub async fn player_data(core: App<'_>, id: String) -> R<players::Data> {
    players::data(&core, &id)
}

#[tauri::command]
pub async fn player_action(
    core: App<'_>,
    id: String,
    action: String,
    target: String,
    extra: String,
) -> R<()> {
    players::action(&core, &id, &action, &target, &extra).await
}

#[tauri::command]
pub async fn content_list(core: App<'_>, id: String, check_updates: bool) -> R<content::Listing> {
    content::list(&core, &id, check_updates).await
}

#[tauri::command]
pub async fn content_search(
    core: App<'_>,
    id: String,
    source: String,
    query: String,
    sort: String,
    offset: u32,
) -> R<Value> {
    content::search(&core, &id, &source, &query, &sort, offset).await
}

#[tauri::command]
pub async fn content_install(
    core: App<'_>,
    id: String,
    source: String,
    project: String,
) -> R<Vec<String>> {
    content::install(&core, &id, &source, &project).await
}

#[tauri::command]
pub async fn content_update(
    core: App<'_>,
    id: String,
    file: String,
    source: String,
    project: String,
    version: String,
) -> R<()> {
    content::upgrade(&core, &id, &file, &source, &project, &version).await
}

#[tauri::command]
pub async fn content_toggle(core: App<'_>, id: String, file: String) -> R<()> {
    content::toggle(&core, &id, &file)
}

#[tauri::command]
pub async fn content_remove(core: App<'_>, id: String, file: String) -> R<()> {
    let core = core.inner().clone();
    blocking(move || content::remove(&core, &id, &file)).await
}

#[tauri::command]
pub async fn content_add(core: App<'_>, id: String, paths: Vec<String>) -> R<u32> {
    let core = core.inner().clone();
    blocking(move || content::add_files(&core, &id, &paths)).await
}

#[tauri::command]
pub async fn folder_scan(core: App<'_>, id: String, path: String) -> R<discover::Scan> {
    discover::scan(&core, &id, &path).await
}

#[tauri::command]
pub async fn folder_import(
    core: App<'_>,
    id: String,
    path: String,
    picks: Vec<String>,
    replace_config: bool,
) -> R<discover::Report> {
    let core = core.inner().clone();
    discover::import(&core, &id, &path, picks, replace_config).await
}

#[tauri::command]
pub async fn curseforge_has_key(core: App<'_>) -> R<bool> {
    Ok(core.curseforge_key().is_some())
}

/// Saves a key after CurseForge accepts it. An empty key removes it.
#[tauri::command]
pub async fn curseforge_set_key(core: App<'_>, key: String) -> R<()> {
    let key = key.trim().to_string();
    if !key.is_empty() {
        if key.len() > 200 || !key.chars().all(|c| c.is_ascii_graphic()) {
            return Err("That doesn't look like an API key".into());
        }
        curseforge::check_key(&core, &key).await?;
    }
    core.edit(|s| {
        s.curseforge_key = key;
        Ok(())
    })
}

#[tauri::command]
pub async fn files_list(core: App<'_>, id: String, path: String) -> R<Vec<files::Entry>> {
    let root = core.server(&id)?.dir;
    blocking(move || files::list(&root, &path)).await
}

#[tauri::command]
pub async fn files_read(core: App<'_>, id: String, path: String) -> R<files::Text> {
    let root = core.server(&id)?.dir;
    blocking(move || files::read(&root, &path)).await
}

#[tauri::command]
pub async fn files_write(
    core: App<'_>,
    id: String,
    path: String,
    content: String,
    expected: Option<i64>,
) -> R<i64> {
    let root = core.server(&id)?.dir;
    let out = blocking(move || files::write(&root, &path, &content, expected)).await?;
    // server.properties or eula.txt may have changed
    core.changed();
    Ok(out)
}

#[tauri::command]
pub async fn files_create(
    core: App<'_>,
    id: String,
    path: String,
    name: String,
    folder: bool,
) -> R<()> {
    files::create(&core.server(&id)?.dir, &path, &name, folder)
}

#[tauri::command]
pub async fn files_rename(core: App<'_>, id: String, path: String, name: String) -> R<()> {
    files::rename(&core.server(&id)?.dir, &path, &name)
}

#[tauri::command]
pub async fn files_delete(core: App<'_>, id: String, paths: Vec<String>) -> R<()> {
    let root = core.server(&id)?.dir;
    blocking(move || files::delete(&root, &paths)).await
}

#[tauri::command]
pub async fn files_import(core: App<'_>, id: String, path: String, sources: Vec<String>) -> R<u32> {
    let root = core.server(&id)?.dir;
    blocking(move || files::import(&root, &path, &sources)).await
}

#[tauri::command]
pub async fn backups_list(core: App<'_>, id: String) -> R<Vec<backups::Backup>> {
    core.server(&id)?;
    backups::list(&core, &id)
}

#[tauri::command]
pub async fn backup_create(core: App<'_>, id: String, name: String, scope: String) -> R<()> {
    backups::create(&core, &id, &name, &scope, "manual")
        .await
        .map(|_| ())
}

#[tauri::command]
pub async fn backup_restore(core: App<'_>, id: String, backup: String) -> R<()> {
    backups::restore(&core, &id, &backup).await
}

#[tauri::command]
pub async fn backup_delete(core: App<'_>, id: String, backup: String) -> R<()> {
    core.server(&id)?;
    backups::delete(&core, &id, &backup)
}

/// Opens a folder belonging to a server in the system file manager.
#[tauri::command]
pub async fn reveal(core: App<'_>, id: Option<String>, what: String, path: String) -> R<()> {
    let target: PathBuf = match (what.as_str(), id) {
        ("server", Some(id)) => crate::util::safe_join(&core.server(&id)?.dir, &path)?,
        ("backup", Some(id)) => backups::path(&core, &id, &path)?,
        ("data", _) => core.root.clone(),
        _ => return Err("Nothing to open".into()),
    };
    if target.is_dir() {
        tauri_plugin_opener::open_path(target, None::<&str>).ctx("Could not open the folder")
    } else {
        // files are only shown in their folder, never executed
        tauri_plugin_opener::reveal_item_in_dir(target).ctx("Could not show the file")
    }
}

#[tauri::command]
pub async fn java_list(core: App<'_>, refresh: bool) -> R<Vec<java::Runtime>> {
    runtime::javas(&core, refresh).await
}

#[tauri::command]
pub async fn java_install(core: App<'_>, major: u32) -> R<()> {
    if !(8..=99).contains(&major) {
        return Err("Unsupported Java version".into());
    }
    java::install(&core.http, &core.java_dir(), major, |_, _| {}).await?;
    runtime::javas(&core, true).await?;
    Ok(())
}

#[tauri::command]
pub async fn save_settings(core: App<'_>, settings: Settings) -> R<()> {
    let mut settings = settings;
    settings.default_memory_mb = manage::check_memory(settings.default_memory_mb)?;
    settings.servers_dir = settings.servers_dir.trim().to_string();
    if !settings.servers_dir.is_empty() && !Path::new(&settings.servers_dir).is_absolute() {
        return Err("Use a full folder path".into());
    }
    core.edit(|s| {
        s.settings = settings;
        Ok(())
    })
}

#[tauri::command]
pub async fn quit(core: App<'_>) -> R<()> {
    runtime::shut_down(&core).await;
    core.app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn player_skin(core: App<'_>, name: String) -> R<Option<String>> {
    skins::skin(&core, &name).await
}

#[tauri::command]
pub async fn player_detail(core: App<'_>, id: String, name: String) -> R<inspect::Detail> {
    inspect::detail(&core, &id, &name).await
}

#[tauri::command]
pub async fn player_change(
    core: App<'_>,
    id: String,
    name: String,
    change: inspect::Change,
) -> R<String> {
    inspect::change(&core, &id, &name, change).await
}

#[tauri::command]
pub async fn item_catalog(core: App<'_>, id: String) -> R<Vec<assets::Entry>> {
    assets::catalog(&core, &id).await
}

#[tauri::command]
pub async fn item_icons(
    core: App<'_>,
    id: String,
    items: Vec<String>,
) -> R<std::collections::HashMap<String, String>> {
    assets::icons(&core, &id, items).await
}

#[tauri::command]
pub async fn worlds_list(core: App<'_>, id: String) -> R<Vec<worlds::World>> {
    let dir = core.server(&id)?.dir;
    blocking(move || worlds::list(&dir)).await
}

#[tauri::command]
pub async fn world_create(core: App<'_>, id: String, world: worlds::NewWorld) -> R<()> {
    worlds::create(&core, &id, world)
}

#[tauri::command]
pub async fn world_activate(core: App<'_>, id: String, name: String) -> R<()> {
    worlds::activate(&core, &id, &name)
}

#[tauri::command]
pub async fn world_duplicate(core: App<'_>, id: String, name: String, copy: String) -> R<()> {
    let core = core.inner().clone();
    blocking(move || worlds::duplicate(&core, &id, &name, &copy)).await
}

#[tauri::command]
pub async fn world_delete(core: App<'_>, id: String, name: String) -> R<()> {
    let core = core.inner().clone();
    blocking(move || worlds::delete(&core, &id, &name)).await
}

#[tauri::command]
pub async fn world_reset(core: App<'_>, id: String, name: String, part: String) -> R<()> {
    let core = core.inner().clone();
    blocking(move || worlds::reset(&core, &id, &name, &part)).await
}
