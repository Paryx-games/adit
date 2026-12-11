//! Everything the interface can ask the service to do.

use crate::config::{Kind, Settings};
use crate::core::{Core, Line, Sample};
use crate::diagnose::Fix;
use crate::util::{Ctx, R};
use crate::{
    assets, autostart, backups, bedrock, clientpack, content, curseforge, discover, files, icons,
    inspect, java, manage, modpack, net, players, playit, props, providers, runtime, scripts,
    skins, srv, sync, update, worlds,
};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Runs blocking disk work off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tokio::task::spawn_blocking(f).await.ctx("Task failed")?
}

/// The arguments of one call. The interface sends them in camelCase.
pub struct Args(Value);

impl Args {
    pub fn new(value: Value) -> Self {
        Self(value)
    }

    fn get<T: DeserializeOwned>(&self, name: &str) -> R<T> {
        let camel = camel_case(name);
        let found = self
            .0
            .get(&camel)
            .or_else(|| self.0.get(name))
            .cloned()
            .unwrap_or(Value::Null);
        serde_json::from_value(found).map_err(|e| {
            dev!("api", "argument {camel} was rejected: {e}");
            if crate::devlog::on() {
                format!("Missing or invalid argument: {camel} ({e})")
            } else {
                format!("Missing or invalid argument: {camel}")
            }
        })
    }
}

fn camel_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for c in name.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

fn out<T: Serialize>(result: R<T>) -> R<Value> {
    result.and_then(|v| serde_json::to_value(v).ctx("Could not encode the answer"))
}

fn done() -> R<Value> {
    Ok(Value::Null)
}

#[derive(Serialize)]
struct Feed {
    console: Vec<Line>,
    history: Vec<Sample>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct System {
    memory_mb: u64,
    lan_ip: String,
    data_dir: String,
    servers_dir: String,
    version: &'static str,
    pid: u32,
    started_at: i64,
    clients: usize,
    start_at_login: bool,
    /// A folder that syncs online, offered for backup copies.
    cloud_dir: Option<String>,
    /// Whether the diagnostic log is on, so the interface can add its own.
    dev: bool,
}

fn system_info(core: &Core) -> System {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    System {
        memory_mb: sys.total_memory() / 1_048_576,
        lan_ip: net::lan_ip().map(|i| i.to_string()).unwrap_or_default(),
        data_dir: core.root.to_string_lossy().into_owned(),
        servers_dir: core.servers_dir().to_string_lossy().into_owned(),
        version: env!("CARGO_PKG_VERSION"),
        pid: std::process::id(),
        started_at: core.started_at,
        clients: core.clients.load(std::sync::atomic::Ordering::Relaxed),
        start_at_login: autostart::is_enabled(),
        cloud_dir: std::env::var_os("OneDrive")
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
            .map(|p| p.join("Adit backups").to_string_lossy().into_owned()),
        dev: crate::devlog::on(),
    }
}

pub(crate) fn suggest_port(core: &Core) -> R<u16> {
    let taken: Vec<u16> = core
        .servers()
        .iter()
        .map(|s| props::port(&s.game_dir()))
        .collect();
    (25565..25665)
        .find(|p| !taken.contains(p) && std::net::TcpListener::bind(("0.0.0.0", *p)).is_ok())
        .ok_or_else(|| "No free port found".into())
}

/// Does what the current problem offers to do.
async fn apply_fix(core: &Arc<Core>, id: &str) -> R<()> {
    let problem = core
        .live(id, |l| l.problem.clone())
        .ok_or("There is nothing to fix")?;
    if core.live(id, |l| l.faked) {
        return Err("Developer test: nothing was changed".into());
    }
    let result = match problem.fix.clone() {
        Some(Fix::Memory { mb }) => core.edit_server(id, |s| s.memory_mb = mb),
        Some(Fix::Java { major }) => core.edit_server(id, |s| {
            s.java_major = major;
            s.java_path.clear();
        }),
        Some(Fix::Port { port }) => {
            let changes = [("server-port".to_string(), port.to_string())].into();
            props::update(&core.server(id)?.game_dir(), &changes)
        }
        Some(Fix::Install { projects }) => install_missing(core, id, &projects).await,
        Some(Fix::Disable { file }) => content::toggle(core, id, &file),
        Some(Fix::Eula) => props::write_eula(&core.server(id)?.game_dir()),
        Some(Fix::Backups | Fix::Script { .. }) | None => {
            Err("That needs doing by hand".to_string())
        }
    };
    core.live(id, |l| match &result {
        Ok(()) => {
            l.error = None;
            l.problem = None;
        }
        // a failed fix leaves the problem on screen to try again
        Err(_) => l.problem = Some(problem),
    });
    core.changed();
    result
}

async fn install_missing(core: &Arc<Core>, id: &str, projects: &[String]) -> R<()> {
    for project in projects {
        let mut result = content::install(core, id, "modrinth", project).await;
        // mod ids often use underscores where the project name has hyphens
        if result.is_err() && project.contains('_') {
            result = content::install(core, id, "modrinth", &project.replace('_', "-")).await;
        }
        result.map_err(|e| format!("Could not get {project}: {e}"))?;
    }
    Ok(())
}

/// The folder a "show in file manager" request refers to. The interface opens it itself.
fn reveal_target(core: &Core, id: Option<String>, what: &str, path: &str) -> R<PathBuf> {
    match (what, id) {
        ("server", Some(id)) => crate::util::safe_join(&core.server(&id)?.game_dir(), path),
        ("backup", Some(id)) => backups::path(core, &id, path),
        ("console", Some(id)) => {
            core.server(&id)?;
            Ok(core.logs.dir_for(&id))
        }
        ("data", _) => Ok(core.root.clone()),
        _ => Err("Nothing to open".into()),
    }
}

async fn save_settings(core: &Arc<Core>, settings: Settings) -> R<()> {
    let mut settings = settings;
    settings.default_memory_mb = manage::check_memory(settings.default_memory_mb)?;
    settings.servers_dir = settings.servers_dir.trim().to_string();
    if !settings.servers_dir.is_empty() && !Path::new(&settings.servers_dir).is_absolute() {
        return Err("Use a full folder path".into());
    }
    let settings = settings.checked()?;
    let startup = settings.start_at_login;
    if startup != autostart::is_enabled() {
        let exe = std::env::current_exe().ctx("Could not find Adit")?;
        autostart::set(startup, &exe)?;
    }
    core.edit(|s| {
        s.settings = settings;
        Ok(())
    })
}

async fn curseforge_set_key(core: &Arc<Core>, key: String) -> R<()> {
    let key = key.trim().to_string();
    if !key.is_empty() {
        if key.len() > 200 || !key.chars().all(|c| c.is_ascii_graphic()) {
            return Err("That doesn't look like an API key".into());
        }
        curseforge::check_key(core, &key).await?;
    }
    core.edit(|s| {
        s.curseforge_key = key;
        Ok(())
    })
}

/// Runs one call. Unknown methods are an error, never a panic.
pub async fn call(core: &Arc<Core>, method: &str, args: Value) -> R<Value> {
    // these run every few seconds and would bury everything else
    let loud = crate::devlog::on()
        && !matches!(
            method,
            "snapshot"
                | "feed"
                | "system_info"
                | "playit_status"
                | "shells"
                | "suggest_port"
                | "player_detail"
                | "item_icons"
                | "item_catalog"
        );
    if loud {
        dev!("api", "-> {method} {}", crate::devlog::show(&args, 600));
    }
    let started = std::time::Instant::now();
    let out = dispatch(core, method, args).await;
    if loud {
        let ms = started.elapsed().as_millis();
        match &out {
            Ok(v) => dev!(
                "api",
                "<- {method} ok in {ms} ms: {}",
                crate::devlog::show(v, 300)
            ),
            Err(e) => dev!("api", "<- {method} FAILED in {ms} ms: {e}"),
        }
    }
    out
}

async fn dispatch(core: &Arc<Core>, method: &str, args: Value) -> R<Value> {
    let a = Args::new(args);
    let id = || a.get::<String>("id");
    match method {
        "snapshot" => out(Ok(core.snapshot())),
        "feed" => {
            let id = id()?;
            core.server(&id)?;
            out(Ok(core.live(&id, |l| Feed {
                console: l.console.iter().cloned().collect(),
                history: l.history.iter().copied().collect(),
            })))
        }
        "clear_console" => {
            core.live(&id()?, |l| l.console.clear());
            done()
        }
        "system_info" => out(Ok(system_info(core))),
        "suggest_port" => out(suggest_port(core)),
        "versions" => out(providers::versions(&core.http, a.get::<Kind>("kind")?).await),
        "create_server" => out(manage::create(core, a.get("request")?).await),
        "modpack_search" => {
            out(modpack::search(core, &a.get::<String>("query")?, a.get("offset")?).await)
        }
        "create_from_modpack" => out(modpack::create(core, a.get("request")?).await),
        "add_command_server" => out(manage::add_command(core, a.get("request")?)),
        "retry_install" => manage::spawn_install(core, &id()?).and_then(|()| done()),
        "inspect_folder" => {
            let path: String = a.get("path")?;
            out(blocking(move || manage::inspect(Path::new(&path))).await)
        }
        "import_server" => out(manage::import(core, a.get("request")?).await),
        "playit_status" => out(Ok(playit::status(core))),
        "shells" => {
            let open = a.get::<Option<String>>("open")?;
            out(Ok(scripts::shells(core, open.as_deref())))
        }
        "shell_input" => {
            scripts::input(core, &a.get::<String>("shell")?, &a.get::<String>("text")?)
                .and_then(|()| done())
        }
        "shell_stop" => scripts::stop(core, &a.get::<String>("shell")?).and_then(|()| done()),
        "script_save" => scripts::save(core, &id()?, a.get("script")?).and_then(|()| done()),
        "script_remove" => {
            scripts::remove(core, &id()?, &a.get::<String>("script")?).and_then(|()| done())
        }
        "script_run" => {
            scripts::run_now(core, &id()?, &a.get::<String>("script")?).and_then(|()| done())
        }
        "playit_install" => playit::install(core).and_then(|()| done()),
        "playit_claim" => out(playit::claim_start(core)),
        "playit_claim_cancel" => {
            playit::claim_cancel(core);
            done()
        }
        "playit_start" => playit::start(core).and_then(|()| done()),
        "playit_stop" => {
            playit::stop(core);
            done()
        }
        "playit_unlink" => playit::unlink(core).and_then(|()| done()),
        "playit_refresh" => out(playit::refresh_now(core).await),
        "playit_tunnel" => {
            let force = a
                .get::<Option<bool>>("force")
                .ok()
                .flatten()
                .unwrap_or(false);
            out(playit::create_tunnel(core, &id()?, force).await)
        }
        "playit_use_tunnel" => {
            out(playit::use_tunnel(core, &id()?, &a.get::<String>("tunnelId")?).await)
        }
        "playit_delete_tunnel" => {
            out(playit::delete_tunnel(core, &a.get::<String>("tunnelId")?).await)
        }
        "folder_icon" => out(Ok(icons::read_folder(std::path::Path::new(
            &a.get::<String>("path")?,
        )))),
        "server_icon" => out(icons::read(core, &id()?)),
        "server_icon_set" => out(icons::set_file(core, &id()?, &a.get::<String>("data")?)),
        "icon_convert" => out(icons::convert(&a.get::<String>("data")?)),
        "dns_provider" => out(srv::provider(core, &a.get::<String>("domain")?).await),
        "srv_check" => {
            let (domain, host, port) = (
                a.get::<String>("domain")?,
                a.get::<String>("host")?,
                a.get::<u16>("port")?,
            );
            out(srv::check(core, &domain, &host, port).await)
        }
        "sync_now" => out(sync::run(core, &id()?, a.get("direction")?).await),
        "update_server" => manage::update(core, &id()?, a.get("patch")?).and_then(|()| done()),
        "software_update" => out(manage::software_update(core, &id()?).await),
        "change_version" => manage::change_version(core, &id()?, &a.get::<String>("version")?)
            .await
            .and_then(|()| done()),
        "delete_server" => {
            let (core, id, delete_files) = (core.clone(), id()?, a.get::<bool>("delete_files")?);
            blocking(move || manage::delete(&core, &id, delete_files))
                .await
                .and_then(|()| done())
        }
        "accept_eula" => {
            let id = id()?;
            props::write_eula(&core.server(&id)?.game_dir())?;
            core.live(&id, |l| {
                l.error = None;
                l.problem = None;
            });
            core.changed();
            done()
        }
        "dev_faults" => {
            let armed = *core.fault.lock().unwrap_or_else(|e| e.into_inner());
            out(Ok(
                serde_json::json!({ "faults": crate::faults::ALL, "armed": armed }),
            ))
        }
        "dev_arm" => {
            let wanted = a.get::<String>("fault")?;
            *core.fault.lock().unwrap_or_else(|e| e.into_inner()) = crate::faults::known(&wanted);
            done()
        }
        // sent a little later if asked, so the window can be left to see the Windows notification
        "dev_alert" => {
            let (title, body) = (a.get::<String>("title")?, a.get::<String>("body")?);
            let delay = a.get::<u64>("delay")?.min(30);
            let core = core.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
                core.events.emit(
                    "alert",
                    serde_json::json!({ "id": "", "title": title, "body": body }),
                );
            });
            done()
        }
        "apply_fix" => apply_fix(core, &id()?).await.and_then(|()| done()),
        "dismiss_error" => {
            core.live(&id()?, |l| {
                l.error = None;
                l.problem = None;
            });
            core.changed();
            done()
        }
        "start_server" => runtime::start_user(core, &id()?)
            .await
            .and_then(|()| done()),
        "stop_server" => runtime::stop(core, &id()?).and_then(|()| done()),
        "restart_server" => runtime::restart(core, &id()?).await.and_then(|()| done()),
        "kill_server" => runtime::kill(core, &id()?).and_then(|()| done()),
        "send_command" => {
            runtime::send(core, &id()?, &a.get::<String>("command")?).and_then(|()| done())
        }
        "get_properties" => out(Ok(props::read(&core.server(&id()?)?.game_dir()))),
        "set_properties" => {
            let id = id()?;
            let changes: BTreeMap<String, String> = a.get("changes")?;
            if let Some(p) = changes.get("server-port") {
                if !p.parse::<u16>().is_ok_and(|p| p > 0) {
                    return Err("The port must be between 1 and 65535".into());
                }
            }
            props::update(&core.server(&id)?.game_dir(), &changes)?;
            core.changed();
            done()
        }
        "player_data" => out(players::data(core, &id()?)),
        "discord_get" => out(Ok(crate::discord::view(core))),
        "discord_save" => out(crate::discord::save(core, a.get("choices")?)),
        "discord_put" => out(crate::discord::put(
            core,
            a.get("hookId").ok(),
            &a.get::<String>("name")?,
            a.get("webhook").ok(),
        )),
        "discord_remove" => out(crate::discord::remove(core, &a.get::<String>("hookId")?)),
        "discord_test" => crate::discord::test(core, a.get("hookId").ok(), a.get("webhook").ok())
            .await
            .and_then(|()| done()),
        "sleep_set" => {
            let id = id()?;
            let enabled: bool = a.get("enabled")?;
            let mins: u32 = a.get("afterMins")?;
            if !(1..=1440).contains(&mins) {
                return Err("Choose between 1 and 1440 minutes".into());
            }
            if enabled && core.server(&id)?.unmanaged() {
                return Err("Sleep is only available for servers Adit manages".into());
            }
            core.edit_server(&id, |s| {
                s.sleep = crate::config::SleepPlan {
                    enabled,
                    after_mins: mins,
                };
            })?;
            if !enabled && crate::sleep::is_sleeping(core, &id) {
                crate::sleep::cancel(core, &id).await;
            }
            core.changed();
            out(core.server(&id).map(|s| s.sleep))
        }
        "gamerules_get" => out(crate::gamerules::read(core, &id()?).await),
        "gamerule_set" => out(crate::gamerules::set(
            core,
            &id()?,
            &a.get::<String>("key")?,
            &a.get::<String>("value")?,
        )
        .await),
        "player_history" => {
            let id = id()?;
            core.server(&id)?;
            out(Ok(core.history.view(&id)))
        }
        "player_action" => out(players::action(
            core,
            &id()?,
            &a.get::<String>("action")?,
            &a.get::<String>("target")?,
            &a.get::<String>("extra")?,
        )
        .await),
        "content_list" => out(content::list(core, &id()?, a.get("check_updates")?).await),
        "client_pack_plan" => out(clientpack::plan(core, &id()?).await),
        "client_pack_export" => out(clientpack::export(
            core,
            &id()?,
            &a.get::<String>("format")?,
            &a.get::<String>("path")?,
        )
        .await),
        "content_search" => out(content::search(
            core,
            &id()?,
            &a.get::<String>("source")?,
            &a.get::<String>("query")?,
            &a.get::<String>("sort")?,
            a.get("offset")?,
        )
        .await),
        "content_install" => out(content::install(
            core,
            &id()?,
            &a.get::<String>("source")?,
            &a.get::<String>("project")?,
        )
        .await),
        "content_plan" => out(content::plan(
            core,
            &id()?,
            &a.get::<String>("source")?,
            &a.get::<String>("project")?,
        )
        .await),
        "content_without_build" => {
            out(content::without_build(core, &id()?, &a.get::<String>("version")?).await)
        }
        "free_memory" => {
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            out(Ok(system.available_memory() / 1_048_576))
        }
        "content_update" => content::upgrade(
            core,
            &id()?,
            &a.get::<String>("file")?,
            &a.get::<String>("source")?,
            &a.get::<String>("project")?,
            &a.get::<String>("version")?,
        )
        .await
        .and_then(|()| done()),
        "content_toggle" => {
            content::toggle(core, &id()?, &a.get::<String>("file")?).and_then(|()| done())
        }
        "content_remove" => {
            let (core, id, file) = (core.clone(), id()?, a.get::<String>("file")?);
            blocking(move || content::remove(&core, &id, &file))
                .await
                .and_then(|()| done())
        }
        "content_add" => {
            let (core, id, paths) = (core.clone(), id()?, a.get::<Vec<String>>("paths")?);
            out(blocking(move || content::add_files(&core, &id, &paths)).await)
        }
        "folder_scan" => out(discover::scan(core, &id()?, &a.get::<String>("path")?).await),
        "folder_import" => out(discover::import(
            core,
            &id()?,
            &a.get::<String>("path")?,
            a.get("picks")?,
            a.get("replace_config")?,
        )
        .await),
        "curseforge_has_key" => out(Ok(core.curseforge_key().is_some())),
        "curseforge_set_key" => curseforge_set_key(core, a.get("key")?)
            .await
            .and_then(|()| done()),
        "files_list" => {
            let root = core.server(&id()?)?.game_dir();
            let path: String = a.get("path")?;
            out(blocking(move || files::list(&root, &path)).await)
        }
        "files_read" => {
            let root = core.server(&id()?)?.game_dir();
            let path: String = a.get("path")?;
            out(blocking(move || files::read(&root, &path)).await)
        }
        "files_write" => {
            let root = core.server(&id()?)?.game_dir();
            let (path, content, expected): (String, String, Option<i64>) =
                (a.get("path")?, a.get("content")?, a.get("expected")?);
            let written = blocking(move || files::write(&root, &path, &content, expected)).await?;
            // server.properties or eula.txt may have changed
            core.changed();
            out(Ok(written))
        }
        "files_create" => {
            let root = core.server(&id()?)?.game_dir();
            let (path, name, folder): (String, String, bool) =
                (a.get("path")?, a.get("name")?, a.get("folder")?);
            out(blocking(move || files::create(&root, &path, &name, folder)).await)
        }
        "files_rename" => {
            let root = core.server(&id()?)?.game_dir();
            let (path, name): (String, String) = (a.get("path")?, a.get("name")?);
            out(blocking(move || files::rename(&root, &path, &name)).await)
        }
        "files_delete" => {
            let root = core.server(&id()?)?.game_dir();
            let paths: Vec<String> = a.get("paths")?;
            out(blocking(move || files::delete(&root, &paths)).await)
        }
        "files_import" => {
            let root = core.server(&id()?)?.game_dir();
            let (path, sources): (String, Vec<String>) = (a.get("path")?, a.get("sources")?);
            out(blocking(move || files::import(&root, &path, &sources)).await)
        }
        "logs_list" => {
            let id = id()?;
            let (game, own) = (core.server(&id)?.game_dir(), core.logs.dir_for(&id));
            out(blocking(move || Ok(crate::logs::list_files(&game, &own))).await)
        }
        "logs_read" => {
            let id = id()?;
            let (from, name): (String, String) = (a.get("from")?, a.get("name")?);
            let dir = match from.as_str() {
                "server" => core.server(&id)?.game_dir().join("logs"),
                "adit" => {
                    core.server(&id)?;
                    core.logs.dir_for(&id)
                }
                _ => return Err("Unknown log".into()),
            };
            out(blocking(move || crate::logs::read_file(&dir, &name, &from)).await)
        }
        "backups_list" => {
            let id = id()?;
            core.server(&id)?;
            out(backups::list(core, &id))
        }
        "backup_create" => out(backups::create(
            core,
            &id()?,
            &a.get::<String>("name")?,
            &a.get::<String>("scope")?,
            "manual",
        )
        .await
        .map(|_| ())),
        "backup_restore" => out(backups::restore(core, &id()?, &a.get::<String>("backup")?).await),
        "backup_browse" => {
            let (core, id) = (core.clone(), id()?);
            let (bid, path): (String, String) = (a.get("backup")?, a.get("path")?);
            out(blocking(move || backups::browse(&core, &id, &bid, &path)).await)
        }
        "backup_restore_files" => {
            out(
                backups::restore_files(core, &id()?, &a.get::<String>("backup")?, a.get("paths")?)
                    .await,
            )
        }
        "backup_delete" => {
            let id = id()?;
            core.server(&id)?;
            out(backups::delete(core, &id, &a.get::<String>("backup")?))
        }
        "set_bedrock" => {
            let id = id()?;
            if a.get::<bool>("on")? {
                bedrock::enable(core, &id).await.and_then(|()| done())
            } else {
                let core = core.clone();
                blocking(move || bedrock::disable(&core, &id))
                    .await
                    .and_then(|()| done())
            }
        }
        "duplicate_server" => {
            let (core, id, name) = (core.clone(), id()?, a.get::<String>("name")?);
            blocking(move || manage::duplicate(&core, &id, &name))
                .await
                .and_then(|new| out(Ok(new)))
        }
        "move_server" => {
            let (core, id, parent) = (core.clone(), id()?, a.get::<String>("folder")?);
            blocking(move || manage::relocate(&core, &id, &parent))
                .await
                .and_then(|()| done())
        }
        "backups_prune" => {
            let id = id()?;
            core.server(&id)?;
            out(backups::prune_now(core, &id))
        }
        "reveal_target" => {
            let target = reveal_target(
                core,
                a.get("id")?,
                &a.get::<String>("what")?,
                &a.get::<String>("path")?,
            )?;
            out(Ok(json!({ "path": target, "dir": target.is_dir() })))
        }
        "java_list" => out(runtime::javas(core, a.get("refresh")?).await),
        "java_install" => {
            let major: u32 = a.get("major")?;
            if !(8..=99).contains(&major) {
                return Err("Unsupported Java version".into());
            }
            java::install(&core.http, &core.java_dir(), major, |_, _| {}).await?;
            runtime::javas(core, true).await?;
            done()
        }
        "save_settings" => save_settings(core, a.get("settings")?)
            .await
            .and_then(|()| done()),
        "player_skin" => out(skins::skin(core, &a.get::<String>("name")?).await),
        "player_detail" => out(inspect::detail(core, &id()?, &a.get::<String>("name")?).await),
        "player_change" => {
            out(inspect::change(core, &id()?, &a.get::<String>("name")?, a.get("change")?).await)
        }
        "item_catalog" => out(assets::catalog(core, &id()?).await),
        "item_icons" => out(assets::icons(core, &id()?, a.get("items")?).await),
        "worlds_list" => {
            let dir = core.server(&id()?)?.game_dir();
            out(blocking(move || worlds::list(&dir)).await)
        }
        "world_create" => out(worlds::create(core, &id()?, a.get("world")?)),
        "world_activate" => out(worlds::activate(core, &id()?, &a.get::<String>("name")?)),
        "world_duplicate" => {
            let (core, id) = (core.clone(), id()?);
            let (name, copy): (String, String) = (a.get("name")?, a.get("copy")?);
            out(blocking(move || worlds::duplicate(&core, &id, &name, &copy)).await)
        }
        "world_delete" => {
            let (core, id, name) = (core.clone(), id()?, a.get::<String>("name")?);
            out(blocking(move || worlds::delete(&core, &id, &name)).await)
        }
        "world_reset" => {
            let (core, id) = (core.clone(), id()?);
            let (name, part): (String, String) = (a.get("name")?, a.get("part")?);
            out(blocking(move || worlds::reset(&core, &id, &name, &part)).await)
        }
        "port_report" => out(net::report(core, &id()?, a.get("internet")?).await),
        "update_check" => out(update::check().await),
        "update_stage" => out(update::stage(&a.get::<String>("version")?).await),
        "update_discard" => {
            update::discard(Path::new(&a.get::<String>("path")?));
            done()
        }
        "can_close" => {
            let servers = core.servers();
            // schedules and automatic backups only happen while the service runs
            let planned = servers
                .iter()
                .any(|s| s.backups.automatic() || s.schedules.iter().any(|x| x.enabled));
            // a sleeping server only wakes while the service is there to listen
            let running = core.running().len()
                + servers
                    .iter()
                    .filter(|s| crate::sleep::is_sleeping(core, &s.id))
                    .count();
            out(Ok(json!({
                "active": core.active(),
                "keepRunning": core.settings().keep_running,
                "running": running,
                "needsService": running > 0 || core.active() || planned,
            })))
        }
        // stops every server cleanly, then asks the service itself to exit
        "quit" => {
            runtime::shut_down(core).await;
            core.shutdown.notify_one();
            done()
        }
        _ => Err(format!("Unknown request: {method}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argument_names_are_found_in_either_case() {
        let a = Args::new(json!({ "deleteFiles": true, "check_updates": false, "id": "x" }));
        assert!(a.get::<bool>("delete_files").unwrap());
        assert!(!a.get::<bool>("check_updates").unwrap());
        assert_eq!(a.get::<String>("id").unwrap(), "x");
    }

    #[test]
    fn missing_arguments_name_themselves() {
        let a = Args::new(json!({}));
        assert!(a
            .get::<String>("replace_config")
            .unwrap_err()
            .contains("replaceConfig"));
        // optional ones may be absent
        assert_eq!(a.get::<Option<String>>("id").unwrap(), None);
    }

    #[test]
    fn camel_case_matches_what_the_interface_sends() {
        assert_eq!(camel_case("delete_files"), "deleteFiles");
        assert_eq!(camel_case("id"), "id");
    }
}
