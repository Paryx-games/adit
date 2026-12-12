//! Creating, importing, updating and removing servers.

use crate::config::{
    BackupPlan, Kind, Origin, PublicPlan, Recovery, Schedule, Server, SyncPlan, Upnp,
};
use crate::core::{Busy, Core, Status};
use crate::download::{self};
use crate::util::{new_id, now_ms, valid_file_name, Ctx, R};
use crate::{detect, props, providers, runtime, sync};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const JAR: &str = "server.jar";
const INSTALLER: &str = "adit-installer.jar";
const ARGS: &str = if cfg!(windows) {
    "win_args.txt"
} else {
    "unix_args.txt"
};

/// What an installer produced, as a launch target.
fn installed_target(dir: &Path, kind: Kind, mc: &str, build: &str) -> Option<String> {
    let args = match kind {
        Kind::NeoForge => format!("libraries/net/neoforged/neoforge/{build}/{ARGS}"),
        Kind::Forge => format!("libraries/net/minecraftforge/forge/{mc}-{build}/{ARGS}"),
        Kind::Quilt => {
            let jar = "quilt-server-launch.jar";
            return dir.join(jar).is_file().then(|| jar.to_string());
        }
        _ => return None,
    };
    if dir.join(&args).is_file() {
        return Some(format!("@{args}"));
    }
    // Forge before 1.17 leaves a launchable jar in the server folder
    let prefix = format!("forge-{mc}-{build}");
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.starts_with(&prefix) && n.ends_with(".jar") && !n.contains("installer"))
        .min_by_key(|n| (!n.ends_with("-shim.jar"), n.len()))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewServer {
    pub name: String,
    pub kind: Kind,
    pub mc_version: String,
    pub memory_mb: u32,
    pub port: u16,
    pub icon: String,
    pub motd: String,
    pub max_players: u32,
    pub online_mode: bool,
    pub gamemode: String,
    pub difficulty: String,
    pub seed: String,
    pub level_type: String,
    pub accept_eula: bool,
    /// Extra server.properties values chosen by a preset.
    #[serde(default)]
    pub properties: BTreeMap<String, String>,
    #[serde(default)]
    pub jvm_args: String,
    /// A folder to put this server in, instead of Adit's servers folder. Empty uses that folder.
    #[serde(default)]
    pub folder: String,
}

/// The folder servers are placed in: `choice` when given, else the one from settings.
fn parent_for(core: &Core, choice: &str) -> R<PathBuf> {
    let choice = choice.trim();
    if choice.is_empty() {
        return Ok(core.servers_dir());
    }
    let path = PathBuf::from(choice);
    if !path.is_absolute() {
        return Err("Pick a full folder path".into());
    }
    Ok(path)
}

fn copy_tree(from: &Path, to: &Path) -> R<()> {
    std::fs::create_dir_all(to).ctx("Could not create the new folder")?;
    for entry in std::fs::read_dir(from).ctx("Could not read the server folder")? {
        let entry = entry.ctx("Could not read the server folder")?;
        let target = to.join(entry.file_name());
        if entry
            .file_type()
            .ctx("Could not read the server folder")?
            .is_dir()
        {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target).ctx("Could not copy a file")?;
        }
    }
    Ok(())
}

/// Moves a stopped server's folder into `parent`. The old folder goes to the Recycle Bin when the
/// move has to copy, for example across drives.
pub fn relocate(core: &Arc<Core>, id: &str, parent: &str) -> R<()> {
    let server = core.server(id)?;
    if server.external() {
        return Err("Adit does not move a command server's folder".into());
    }
    if server.origin.is_some() {
        return Err(
            "This server works on a copy of another folder, so it stays where it is".into(),
        );
    }
    let _busy = Busy::begin(core, id, "Moving")?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    let parent = parent_for(core, parent)?;
    std::fs::create_dir_all(&parent).ctx("Could not create the folder")?;
    let real_parent = parent.canonicalize().ctx("Could not resolve the folder")?;
    let real_old = server
        .dir
        .canonicalize()
        .ctx("Could not find the server folder")?;
    if real_parent.starts_with(&real_old) {
        return Err("Pick a folder outside the server's own folder".into());
    }
    if real_old.parent() == Some(real_parent.as_path()) {
        return Ok(());
    }
    let dir = folder_for(&parent, &server.name);
    if std::fs::rename(&server.dir, &dir).is_err() {
        copy_tree(&server.dir, &dir)?;
        if trash::delete(&server.dir).is_err() {
            core.log(
                id,
                "err",
                "The old folder could not be moved to the Recycle Bin",
            );
        }
    }
    core.edit_server(id, |s| s.dir = dir.clone())?;
    core.log(id, "you", format!("Server moved to {}", dir.display()));
    core.changed();
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandServer {
    pub name: String,
    pub command: String,
    pub folder: String,
    #[serde(default)]
    pub stop_command: String,
}

fn check_line(text: &str) -> R<String> {
    let text = text.trim();
    if text.contains(['\r', '\n']) {
        return Err("Use a single line".into());
    }
    Ok(text.to_string())
}

/// Adds a server Adit does not manage: something to run, and a folder to run it in.
pub fn add_command(core: &Arc<Core>, req: CommandServer) -> R<String> {
    let name = check_name(&req.name)?;
    let command = check_line(&req.command)?;
    if command.is_empty() {
        return Err("Enter what to run".into());
    }
    let dir = PathBuf::from(req.folder.trim());
    if !dir.is_absolute() || !dir.is_dir() {
        return Err("Pick the folder to run it in".into());
    }
    let id = new_id();
    let server: Server = serde_json::from_value(serde_json::json!({
        "id": id,
        "name": name,
        "kind": Kind::Custom,
        "mcVersion": "",
        "dir": dir,
        "jar": "",
        "javaMajor": 0,
        "memoryMb": 0,
        "icon": "grass",
        "monitoring": false,
        "imported": true,
        "createdAt": now_ms(),
        "command": command,
        "stopCommand": check_line(&req.stop_command)?,
    }))
    .ctx("Could not add the server")?;
    core.edit(|s| {
        s.servers.push(server);
        Ok(())
    })?;
    core.changed();
    Ok(id)
}

/// Left out of a duplicate: records of past runs, and half finished restores.
const NOT_COPIED: [&str; 5] = [
    "logs",
    "cache",
    "crash-reports",
    ".adit-restore",
    ".adit-old",
];

fn files_in(root: &Path, at: &Path, out: &mut Vec<(PathBuf, u64)>) -> R<()> {
    for entry in std::fs::read_dir(at).ctx("Could not read the server folder")? {
        let entry = entry.ctx("Could not read the server folder")?;
        let name = entry.file_name();
        let kind = entry.file_type().ctx("Could not read the server folder")?;
        if kind.is_dir() {
            if at != root || !NOT_COPIED.iter().any(|skip| name == *skip) {
                files_in(root, &entry.path(), out)?;
            }
        } else if name != "session.lock" {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            let path = entry.path();
            let relative = path
                .strip_prefix(root)
                .ctx("Could not read the server folder")?;
            out.push((relative.to_path_buf(), size));
        }
    }
    Ok(())
}

fn copy_server(from: &Path, to: &Path, mut progress: impl FnMut(u64, u64)) -> R<()> {
    let mut files = Vec::new();
    files_in(from, from, &mut files)?;
    let total = files.iter().map(|(_, size)| size).sum();
    let mut done = 0;
    for (relative, size) in files {
        let target = to.join(&relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).ctx("Could not create the new folder")?;
        }
        std::fs::copy(from.join(&relative), target).ctx("Could not copy a file")?;
        done += size;
        progress(done, total);
    }
    Ok(())
}

/// Everything that makes the server reachable or automatic stays with the original.
fn copy_of(source: &Server, id: String, name: String, dir: PathBuf) -> Server {
    let mut server = source.clone();
    server.id = id;
    server.name = name;
    server.dir = dir;
    server.created_at = now_ms();
    server.public_address.clear();
    server.public_custom = false;
    server.public = PublicPlan::default();
    server.upnp = Upnp::default();
    server.auto_start = false;
    server.origin = None;
    server.imported = false;
    server.backups.last_auto = 0;
    for schedule in &mut server.schedules {
        schedule.enabled = false;
    }
    // assigned again once the copy is known, as two servers cannot share a port
    server.bedrock.port = 0;
    server
}

/// Makes a second, independent server from a stopped one, world and all.
pub fn duplicate(core: &Arc<Core>, id: &str, name: &str) -> R<String> {
    let source = core.server(id)?;
    let name = check_name(name)?;
    if source.external() {
        return Err("A command server cannot be duplicated".into());
    }
    if !source.installed {
        return Err("This server has not finished installing".into());
    }
    let mut busy = Busy::begin(core, id, "Duplicating")?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    let dir = folder_for(&core.servers_dir(), &name);
    if dir.starts_with(&source.dir) {
        return Err("The folder for new servers is inside this server's folder".into());
    }
    let new = new_id();
    let made = copy_server(&source.dir, &dir, |done, total| {
        busy.progress("Duplicating", done, Some(total))
    })
    .and_then(|()| {
        let port = crate::api::suggest_port(core)?;
        let changes = BTreeMap::from([("server-port".to_string(), port.to_string())]);
        props::update(&dir, &changes)?;
        let mut server = copy_of(&source, new.clone(), name, dir.clone());
        if source.bedrock.port != 0 {
            server.bedrock.port = crate::bedrock::free_port(core)?;
        }
        core.edit(|store| {
            store.servers.push(server);
            Ok(())
        })
    });
    if let Err(e) = made {
        // only ever the folder made a moment ago, which nothing else knows about
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    crate::icons::copy(core, id, &new);
    core.log(&new, "you", format!("Duplicated from {}", source.name));
    Ok(new)
}

pub fn check_name(name: &str) -> R<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Err("Give the server a name of up to 40 characters".into());
    }
    Ok(name.into())
}

pub fn check_memory(mb: u32) -> R<u32> {
    let total = {
        let mut s = sysinfo::System::new();
        s.refresh_memory();
        (s.total_memory() / 1_048_576) as u32
    };
    if mb < 512 || mb > total {
        return Err(format!("Memory must be between 512 MB and {total} MB"));
    }
    Ok(mb)
}

/// A readable, unique folder name derived from the server name.
fn folder_for(root: &Path, name: &str) -> PathBuf {
    let mut slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let slug = slug.trim_matches('-');
    // the prefix keeps names like "con" or "nul" from colliding with Windows devices
    let slug = match slug {
        "" => "server".to_string(),
        s if matches!(s, "con" | "prn" | "aux" | "nul")
            || s.starts_with("com")
            || s.starts_with("lpt") =>
        {
            format!("server-{s}")
        }
        s => s.to_string(),
    };
    let mut dir = root.join(&slug);
    let mut n = 2;
    while dir.exists() {
        dir = root.join(format!("{slug}-{n}"));
        n += 1;
    }
    dir
}

pub async fn create(core: &Arc<Core>, req: NewServer) -> R<String> {
    create_with(core, req, None).await
}

/// Creates a server, leaving a modpack in its folder for the install to unpack.
pub async fn create_with(core: &Arc<Core>, req: NewServer, pack: Option<&Path>) -> R<String> {
    let name = check_name(&req.name)?;
    if req.kind == Kind::Custom {
        return Err("Pick a server type".into());
    }
    if !req.accept_eula {
        return Err("You need to agree to the Minecraft EULA to run a server".into());
    }
    if req.port < 1024 {
        return Err("Use a port of 1024 or higher".into());
    }
    let memory = check_memory(req.memory_mb)?;
    let dir = folder_for(&parent_for(core, &req.folder)?, &name);
    std::fs::create_dir_all(&dir).ctx("Could not create the server folder")?;
    let id = new_id();

    let values: BTreeMap<String, String> = [
        ("server-port", req.port.to_string()),
        ("query.port", req.port.to_string()),
        ("motd", req.motd.clone()),
        ("max-players", req.max_players.clamp(1, 100_000).to_string()),
        ("online-mode", req.online_mode.to_string()),
        ("gamemode", req.gamemode.clone()),
        ("difficulty", req.difficulty.clone()),
        ("level-seed", req.seed.clone()),
        ("level-type", req.level_type.clone()),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| (k.to_string(), v))
    .collect::<BTreeMap<String, String>>();
    let mut values = values;
    values.extend(req.properties);
    props::update(&dir, &values)?;
    props::write_eula(&dir)?;
    if let Some(pack) = pack {
        std::fs::copy(pack, dir.join(crate::modpack::PACK)).ctx("Could not copy the modpack")?;
    }

    let server = Server {
        id: id.clone(),
        name,
        kind: req.kind,
        mc_version: req.mc_version,
        build: String::new(),
        dir,
        jar: JAR.into(),
        java_major: 21,
        java_path: String::new(),
        memory_mb: memory,
        jvm_args: req.jvm_args.replace(['\r', '\n'], " "),
        icon: req.icon,
        public_address: String::new(),
        public_custom: false,
        auto_start: false,
        auto_restart: false,
        recovery: Default::default(),
        sleep: Default::default(),
        upnp: Default::default(),
        schedules: Vec::new(),
        monitoring: true,
        command: String::new(),
        stop_command: String::new(),
        run_playit: false,
        playit_path: String::new(),
        playit_window: false,
        bedrock: Default::default(),
        scripts: Vec::new(),
        imported: false,
        origin: None,
        public: Default::default(),
        motd_rotation: Default::default(),
        installed: false,
        created_at: now_ms(),
        backups: BackupPlan::default(),
    };
    core.edit(|s| {
        s.servers.push(server);
        Ok(())
    })?;
    spawn_install(core, &id)?;
    Ok(id)
}

/// Downloads the server software in the background. Safe to call again after a failure.
pub fn spawn_install(core: &Arc<Core>, id: &str) -> R<()> {
    let server = core.server(id)?;
    // an imported server has nothing to download, only files left to copy
    if server.origin.is_some() && !server.installed {
        return spawn_copy(core, id, props::eula_accepted(&server.dir));
    }
    let busy = Busy::begin(core, id, "Installing")?;
    let core = core.clone();
    tokio::spawn(async move {
        let id = server.id.clone();
        let version = server.mc_version.clone();
        if let Err(e) = install(&core, server, &version, busy).await {
            core.live(&id, |l| l.error = Some(e.clone()));
            core.log(&id, "err", format!("Install failed: {e}"));
            core.changed();
        }
    });
    Ok(())
}

async fn install(core: &Arc<Core>, server: Server, version: &str, mut busy: Busy) -> R<()> {
    let id = server.id.clone();
    busy.step("Looking up the download");
    let pinned = crate::modpack::loader(&server.dir);
    let jar = providers::jar(&core.http, server.kind, version, pinned.as_deref()).await?;
    let label = format!("Downloading {} {version}", server.kind.label());
    core.log(&id, "you", label.clone());
    busy.step(&label);
    let name = if jar.installer.is_some() {
        INSTALLER
    } else {
        JAR
    };
    download::file(
        &core.http,
        &jar.url,
        &server.dir.join(name),
        jar.sum,
        |d, t| busy.progress(&label, d, t),
    )
    .await?;
    let launch = match &jar.installer {
        None => JAR.to_string(),
        Some(args) => {
            let mut wanted = server.clone();
            wanted.java_major = jar.java_major;
            let java = runtime::resolve_java(core, &wanted, &mut busy).await?;
            let label = format!("Running the {} installer", server.kind.label());
            busy.step(&label);
            core.log(&id, "you", label);
            let result = runtime::run_installer(core, &wanted, &java, INSTALLER, args).await;
            for file in [INSTALLER.to_string(), format!("{INSTALLER}.log")] {
                let _ = std::fs::remove_file(server.dir.join(file));
            }
            result?;
            installed_target(&server.dir, server.kind, version, &jar.build)
                .ok_or("The installer finished but left nothing to launch. Check the console.")?
        }
    };
    // until the pack is in, the server is not installed, so trying again picks it back up
    if server.dir.join(crate::modpack::PACK).is_file() {
        crate::modpack::apply(core, &server, &mut busy).await?;
    }
    // the new software is in place, so record it even if fetching Java fails afterwards
    core.edit_server(&id, |s| {
        s.mc_version = version.into();
        s.build = jar.build.clone();
        s.jar = launch.clone();
        s.java_major = jar.java_major;
        s.installed = true;
    })?;
    runtime::resolve_java(core, &core.server(&id)?, &mut busy).await?;
    core.log(&id, "you", "Ready to start");
    Ok(())
}

/// Whether Adit can tell if this server's software is behind, and may replace it.
fn follows_builds(server: &Server) -> bool {
    server.installed
        && server.command.is_empty()
        && !server.build.is_empty()
        && !matches!(server.kind, Kind::Custom | Kind::Vanilla)
        // a modpack chooses its own loader
        && crate::modpack::loader(&server.dir).is_none()
}

/// A newer build of the server's software for the Minecraft version it already runs.
pub async fn software_update(core: &Arc<Core>, id: &str) -> R<Option<String>> {
    let server = core.server(id)?;
    if !follows_builds(&server) {
        return Ok(None);
    }
    let jar = providers::jar(&core.http, server.kind, &server.mc_version, None).await?;
    Ok(providers::build_newer(&jar.build, &server.build).then_some(jar.build))
}

/// Replaces the server jar with another version, backing the world up first.
pub async fn change_version(core: &Arc<Core>, id: &str, version: &str) -> R<()> {
    let server = core.server(id)?;
    if server.kind == Kind::Custom {
        return Err("Custom servers are updated by hand".into());
    }
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    if server.installed && crate::backups::has_content(&server) {
        crate::backups::create(core, id, &format!("Before {version}"), "full", "safety").await?;
    }
    let busy = Busy::begin(core, id, "Changing version")?;
    install(core, server, version, busy).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub name: String,
    pub jars: Vec<String>,
    pub jar: String,
    pub kind: Kind,
    pub mc_version: String,
    /// Where the version was read from, or empty when it could not be worked out.
    pub mc_version_source: String,
    pub port: u16,
    pub eula: bool,
}

/// Guesses what an existing server folder contains.
pub fn inspect(dir: &Path) -> R<Found> {
    if !dir.is_dir() {
        return Err("That folder does not exist".into());
    }
    let mut jars: Vec<String> = std::fs::read_dir(dir)
        .ctx("Could not read the folder")?
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.to_lowercase().ends_with(".jar"))
        .collect();
    jars.sort();
    for base in [
        "libraries/net/neoforged/neoforge",
        "libraries/net/minecraftforge/forge",
    ] {
        if let Ok(entries) = std::fs::read_dir(dir.join(base)) {
            for e in entries.flatten() {
                if e.path().join(ARGS).is_file() {
                    jars.insert(
                        0,
                        format!("@{base}/{}/{ARGS}", e.file_name().to_string_lossy()),
                    );
                }
            }
        }
    }
    let rank = |n: &str| {
        let n = n.to_lowercase();
        if n.starts_with('@') {
            0
        } else if ["paper", "purpur", "fabric-server", "quilt-server", "forge-"]
            .iter()
            .any(|p| n.starts_with(p))
        {
            1
        } else if n == JAR {
            2
        } else {
            3
        }
    };
    let jar = jars
        .iter()
        .min_by_key(|j| rank(j))
        .cloned()
        .ok_or("No server jar was found in that folder")?;
    let lower = jar.to_lowercase();
    let kind = if lower.contains("purpur") || dir.join("purpur.yml").is_file() {
        Kind::Purpur
    } else if lower.contains("paper") || dir.join("config/paper-global.yml").is_file() {
        Kind::Paper
    } else if lower.contains("neoforge") {
        Kind::NeoForge
    } else if lower.contains("quilt") || dir.join(".quilt").is_dir() {
        Kind::Quilt
    } else if lower.contains("forge") {
        Kind::Forge
    } else if lower.contains("fabric") || dir.join(".fabric").is_dir() {
        Kind::Fabric
    } else if lower.starts_with('@') || dir.join("mods").is_dir() {
        Kind::Custom
    } else if lower == JAR && !dir.join("plugins").is_dir() {
        Kind::Vanilla
    } else {
        Kind::Custom
    };
    let detected = detect::detect(dir, &jar);
    Ok(Found {
        name: dir.file_name().map_or("server".into(), |n| {
            n.to_string_lossy().chars().take(40).collect()
        }),
        jars,
        jar,
        kind,
        mc_version: detected
            .as_ref()
            .map(|d| d.version.clone())
            .unwrap_or_default(),
        mc_version_source: detected.map(|d| d.source).unwrap_or_default(),
        port: props::port(dir),
        eula: props::eula_accepted(dir),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Import {
    pub path: String,
    pub name: String,
    pub jar: String,
    pub kind: Kind,
    pub mc_version: String,
    pub memory_mb: u32,
    pub icon: String,
    pub accept_eula: bool,
    #[serde(default)]
    pub sync: SyncPlan,
}

/// Copies an existing server folder into Adit's own server folder and manages the copy, so the
/// original is never touched unless a sync is asked for.
pub async fn import(core: &Arc<Core>, req: Import) -> R<String> {
    let source = PathBuf::from(&req.path);
    let found = inspect(&source)?;
    if !found.jars.contains(&req.jar) {
        return Err("Pick a jar from the folder".into());
    }
    let real = source.canonicalize().ctx("Could not resolve folder")?;
    let root = core.servers_dir();
    std::fs::create_dir_all(&root).ctx("Could not create the servers folder")?;
    let root_real = root
        .canonicalize()
        .ctx("Could not resolve the servers folder")?;
    // copying a folder into itself would never finish
    if real.starts_with(&root_real) || root_real.starts_with(&real) {
        return Err("Pick a folder outside Adit's own servers folder".into());
    }
    if core.servers().iter().any(|s| {
        s.dir.canonicalize().is_ok_and(|d| d == real)
            || s.origin
                .as_ref()
                .is_some_and(|o| o.path.canonicalize().is_ok_and(|p| p == real))
    }) {
        return Err("That folder is already in the panel".into());
    }
    let version = req.mc_version.trim().to_string();
    let java_major = if version.is_empty() {
        21
    } else {
        providers::java_for(&core.http, &version)
            .await
            .unwrap_or(21)
    };
    let name = check_name(&req.name)?;
    let dir = folder_for(&root, &name);
    let server = Server {
        id: new_id(),
        name,
        kind: req.kind,
        mc_version: if version.is_empty() {
            "unknown".into()
        } else {
            version
        },
        build: String::new(),
        dir,
        jar: req.jar,
        java_major,
        java_path: String::new(),
        memory_mb: check_memory(req.memory_mb)?,
        jvm_args: String::new(),
        icon: req.icon,
        public_address: String::new(),
        public_custom: false,
        auto_start: false,
        auto_restart: false,
        recovery: Default::default(),
        sleep: Default::default(),
        upnp: Default::default(),
        schedules: Vec::new(),
        monitoring: true,
        command: String::new(),
        stop_command: String::new(),
        run_playit: false,
        playit_path: String::new(),
        playit_window: false,
        bedrock: Default::default(),
        scripts: Vec::new(),
        imported: true,
        public: Default::default(),
        motd_rotation: Default::default(),
        origin: Some(Origin {
            path: source,
            sync: req.sync,
            ..Origin::default()
        }),
        installed: false,
        created_at: now_ms(),
        backups: BackupPlan::default(),
    };
    let id = server.id.clone();
    core.edit(|s| {
        s.servers.push(server);
        Ok(())
    })?;
    spawn_copy(core, &id, req.accept_eula)?;
    Ok(id)
}

/// Copies the original folder in the background. Safe to call again after a failure, which only
/// copies what is still missing.
fn spawn_copy(core: &Arc<Core>, id: &str, accept_eula: bool) -> R<()> {
    let server = core.server(id)?;
    let origin = server
        .origin
        .clone()
        .ok_or("This server was not imported")?;
    let busy = Busy::begin(core, id, "Copying server files")?;
    let core = core.clone();
    tokio::spawn(async move {
        let id = server.id.clone();
        core.log(&id, "you", format!("Copying {}", origin.path.display()));
        let done = sync::copy_in(origin.path, server.dir.clone(), busy).await;
        let result = done.and_then(|report| {
            if accept_eula {
                props::write_eula(&server.dir)?;
            }
            core.edit_server(&id, |s| s.installed = true)?;
            Ok(report)
        });
        match result {
            Ok(report) => core.log(
                &id,
                "you",
                format!("Copied {} files. Ready to start", report.copied),
            ),
            Err(e) => {
                core.live(&id, |l| l.error = Some(e.clone()));
                core.log(&id, "err", format!("Copy failed: {e}"));
            }
        }
        core.changed();
    });
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
pub struct Patch {
    pub name: Option<String>,
    pub memory_mb: Option<u32>,
    pub jvm_args: Option<String>,
    pub java_path: Option<String>,
    pub java_major: Option<u32>,
    pub icon: Option<String>,
    pub public_address: Option<String>,
    pub public_custom: Option<bool>,
    pub auto_start: Option<bool>,
    pub recovery: Option<Recovery>,
    pub upnp: Option<Upnp>,
    pub schedules: Option<Vec<Schedule>>,
    pub monitoring: Option<bool>,
    pub command: Option<String>,
    pub stop_command: Option<String>,
    pub run_playit: Option<bool>,
    pub playit_path: Option<String>,
    pub playit_window: Option<bool>,
    pub jar: Option<String>,
    pub backups: Option<BackupPlan>,
    pub sync: Option<SyncPlan>,
    pub public: Option<PublicPlan>,
    pub motd_rotation: Option<crate::config::MotdPlan>,
}

pub fn update(core: &Arc<Core>, id: &str, p: Patch) -> R<()> {
    let name = p.name.as_deref().map(check_name).transpose()?;
    let memory = p.memory_mb.map(check_memory).transpose()?;
    if let Some(path) = p.java_path.as_deref().filter(|p| !p.is_empty()) {
        crate::java::probe(Path::new(path)).ok_or("That file is not a working Java executable")?;
    }
    let recovery = p.recovery.clone().map(Recovery::checked).transpose()?;
    if let Some(path) = p.playit_path.as_deref().filter(|p| !p.is_empty()) {
        let exe = Path::new(path);
        if !exe.is_absolute() || !exe.is_file() || !path.to_ascii_lowercase().ends_with(".exe") {
            return Err("Pick the playit program".into());
        }
    }
    let p = Patch {
        public: p
            .public
            .map(|mut v| -> R<PublicPlan> {
                v.domain = v.domain.trim().trim_end_matches('.').to_ascii_lowercase();
                v.target_host = v
                    .target_host
                    .trim()
                    .trim_end_matches('.')
                    .to_ascii_lowercase();
                if !v.domain.is_empty() {
                    crate::srv::valid_domain(&v.domain)?;
                }
                if !v.target_host.is_empty() {
                    crate::net::valid_host(&v.target_host)?;
                }
                Ok(v)
            })
            .transpose()?,
        ..p
    };
    let schedules = p
        .schedules
        .clone()
        .map(|list| {
            if list.len() > 50 {
                return Err("A server can have at most 50 schedules".to_string());
            }
            list.into_iter()
                .map(Schedule::checked)
                .collect::<R<Vec<_>>>()
        })
        .transpose()?;
    let motd = p
        .motd_rotation
        .clone()
        .map(crate::motd::checked)
        .transpose()?;
    let current = core.server(id)?;
    if let Some(jar) = p.jar.as_deref().filter(|j| *j != current.jar) {
        valid_file_name(jar)?;
        if !current.dir.join(jar).is_file() {
            return Err(format!("{jar} is not in the server folder"));
        }
    }
    core.edit_server(id, |s| {
        if let Some(v) = name {
            s.name = v;
        }
        if let Some(v) = memory {
            s.memory_mb = v;
        }
        if let Some(v) = p.jvm_args {
            s.jvm_args = v.replace(['\r', '\n'], " ");
        }
        if let Some(v) = p.java_path {
            s.java_path = v;
        }
        if let Some(v) = p.java_major.filter(|v| (8..=99).contains(v)) {
            s.java_major = v;
        }
        if let Some(v) = p.icon {
            s.icon = v;
        }
        // switching the override off hands the address back to the tunnel
        if let Some(v) = p.public_custom {
            s.public_custom = v;
            if !v {
                s.public_address.clear();
            }
        }
        if let Some(v) = p.public_address.filter(|_| s.public_custom) {
            s.public_address = v.trim().chars().take(120).collect();
        }
        if let Some(v) = p.auto_start {
            s.auto_start = v;
        }
        if let Some(v) = recovery {
            s.recovery = v;
        }
        if let Some(v) = p.upnp {
            s.upnp = v;
        }
        if let Some(mut v) = schedules {
            // a rewritten list keeps the run history of schedules that already existed
            for new in &mut v {
                if let Some(old) = s.schedules.iter().find(|o| o.id == new.id) {
                    new.last_run = old.last_run;
                } else if new.id.is_empty() {
                    new.id = crate::util::new_id();
                    new.last_run = now_ms();
                } else {
                    new.last_run = now_ms();
                }
            }
            s.schedules = v;
        }
        if let Some(v) = p.monitoring {
            s.monitoring = v;
        }
        if let Some(v) = p.jar {
            s.jar = v;
        }
        if let Some(v) = p.public {
            let changed = v.domain != s.public.domain
                || v.target_host != s.public.target_host
                || v.target_port != s.public.target_port;
            s.public.domain = v.domain;
            s.public.target_host = v.target_host;
            s.public.target_port = v.target_port;
            // saving a new target is the person saying the record now matches
            if changed {
                s.public.stale = false;
            }
            // only a lookup that saw the record sets this, and it is then no longer waiting for an update
            s.public.detected = v.detected;
            if v.detected {
                s.public.stale = false;
            }
        }
        if let Some(v) = motd {
            let was_on = s.motd_rotation.enabled;
            let same = v.entries == s.motd_rotation.entries
                && v.interval_min == s.motd_rotation.interval_min;
            s.motd_rotation = crate::config::MotdPlan {
                // a new rotation starts with its first message
                anchor: if was_on && same {
                    s.motd_rotation.anchor
                } else {
                    now_ms()
                },
                ..v
            };
        }
        if let Some(v) = p.sync {
            if let Some(origin) = s.origin.as_mut() {
                origin.sync = v;
            }
        }
        if s.unmanaged() {
            if let Some(v) = p.playit_window {
                s.playit_window = v;
            }
            if let Some(v) = p.run_playit {
                s.run_playit = v;
            }
            if let Some(v) = p.playit_path.clone() {
                s.playit_path = v;
            }
        }
        if s.external() {
            if let Some(v) = p.command.as_deref().and_then(|v| check_line(v).ok()) {
                if !v.is_empty() {
                    s.command = v;
                }
            }
            if let Some(v) = p.stop_command.as_deref().and_then(|v| check_line(v).ok()) {
                s.stop_command = v;
            }
        }
        if let Some(mut v) = p.backups {
            v.keep = v.keep.clamp(1, 100);
            v.interval_hours = v.interval_hours.min(24 * 30);
            v.every_mins = if v.every_mins == 0 {
                0
            } else {
                v.every_mins.clamp(5, 60 * 24 * 30)
            };
            v.prune_hours = v.prune_hours.min(24 * 30);
            v.max_age_days = v.max_age_days.min(3650);
            v.last_prune = if s.backups.prune_hours == 0 {
                now_ms()
            } else {
                s.backups.last_prune
            };
            v.days.retain(|d| *d < 7);
            v.days.sort_unstable();
            v.days.dedup();
            if v.days.len() == 7 {
                v.days.clear();
            }
            let window = (
                crate::schedule::parse_time(&v.from),
                crate::schedule::parse_time(&v.to),
            );
            if window.0.is_none() || window.1.is_none() || window.0 == window.1 {
                v.from.clear();
                v.to.clear();
            }
            if !["online", "empty"].contains(&v.players.as_str()) {
                v.players = "any".into();
            }
            v.scope = if v.scope == "world" {
                "world".into()
            } else {
                "full".into()
            };
            // a newly enabled schedule waits one interval before its first run
            v.last_auto = if s.backups.every() == 0 {
                now_ms()
            } else {
                s.backups.last_auto
            };
            s.backups = v;
        }
    })
}

pub fn delete(core: &Arc<Core>, id: &str, delete_files: bool) -> R<()> {
    let server = core.server(id)?;
    let busy = Busy::begin(core, id, "Deleting")?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    // Adit does not manage a custom server, so removing one never touches its files
    if delete_files && !server.unmanaged() {
        // everything goes to the Recycle Bin so a mistake can be undone
        if server.dir.exists() {
            trash::delete(&server.dir).ctx("Could not move the folder to the Recycle Bin")?;
        }
        let backups = core.backups_dir(id);
        if backups.exists() {
            trash::delete(&backups).ctx("Could not move the backups to the Recycle Bin")?;
        }
    }
    drop(busy);
    core.edit(|s| {
        s.servers.retain(|s| s.id != id);
        Ok(())
    })?;
    core.forget(id);
    crate::scripts::forget(core, id);
    if let Err(e) = core.history.forget(id) {
        dev!("server", "{id}: {e}");
    }
    core.want_running(id, false);
    core.logs.close(id);
    // Adit's own copy of the console goes with the server
    let _ = std::fs::remove_dir_all(core.logs.dir_for(id));
    core.changed();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duplicate_leaves_logs_and_locks_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let from = tmp.path().join("from");
        for file in [
            "server.jar",
            "logs/a.log",
            "world/session.lock",
            "world/logs/keep",
        ] {
            let path = from.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        let to = tmp.path().join("to");
        copy_server(&from, &to, |_, _| {}).unwrap();
        assert!(to.join("server.jar").is_file());
        assert!(to.join("world/logs/keep").is_file());
        assert!(!to.join("logs").exists());
        assert!(!to.join("world/session.lock").exists());
    }

    #[test]
    fn a_folder_is_copied_with_everything_in_it() {
        let d = tempfile::tempdir().unwrap();
        let from = d.path().join("a");
        std::fs::create_dir_all(from.join("world/region")).unwrap();
        std::fs::write(from.join("server.properties"), b"x").unwrap();
        std::fs::write(from.join("world/region/r.0.0.mca"), b"y").unwrap();
        let to = d.path().join("b");
        copy_tree(&from, &to).unwrap();
        assert_eq!(
            std::fs::read(to.join("world/region/r.0.0.mca")).unwrap(),
            b"y"
        );
        assert!(to.join("server.properties").is_file());
    }

    #[test]
    fn folders_are_safe_and_unique() {
        let d = tempfile::tempdir().unwrap();
        let a = folder_for(d.path(), "Survival SMP!");
        assert_eq!(a.file_name().unwrap(), "survival-smp");
        std::fs::create_dir(&a).unwrap();
        assert_eq!(
            folder_for(d.path(), "survival smp").file_name().unwrap(),
            "survival-smp-2"
        );
        assert_eq!(
            folder_for(d.path(), "CON").file_name().unwrap(),
            "server-con"
        );
        assert_eq!(folder_for(d.path(), "../..").file_name().unwrap(), "server");
    }

    #[test]
    fn inspects_folders() {
        let d = tempfile::tempdir().unwrap();
        assert!(inspect(d.path()).is_err());
        std::fs::write(d.path().join("paper-1.21.4-232.jar"), b"x").unwrap();
        std::fs::write(d.path().join("helper.jar"), b"x").unwrap();
        let f = inspect(d.path()).unwrap();
        assert_eq!(f.jar, "paper-1.21.4-232.jar");
        assert_eq!(f.kind, Kind::Paper);
        assert_eq!(f.mc_version, "1.21.4");
    }

    #[test]
    fn reads_the_version_inside_a_server_jar() {
        use std::io::Write;
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("quilt-server-launch.jar"), b"x").unwrap();
        let file = std::fs::File::create(d.path().join(JAR)).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file("version.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"id":"1.21.1"}"#).unwrap();
        zip.finish().unwrap();
        let f = inspect(d.path()).unwrap();
        assert_eq!((f.kind, f.mc_version.as_str()), (Kind::Quilt, "1.21.1"));
    }

    #[test]
    fn finds_what_installers_leave_behind() {
        let d = tempfile::tempdir().unwrap();
        let put = |rel: &str| {
            let p = d.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        };
        put("forge-1.12.2-14.23.5.2859.jar");
        assert_eq!(
            installed_target(d.path(), Kind::Forge, "1.12.2", "14.23.5.2859").unwrap(),
            "forge-1.12.2-14.23.5.2859.jar"
        );
        put(&format!("libraries/net/neoforged/neoforge/21.1.200/{ARGS}"));
        let target = installed_target(d.path(), Kind::NeoForge, "1.21.1", "21.1.200").unwrap();
        assert!(target.starts_with('@'));
        let f = inspect(d.path()).unwrap();
        assert_eq!((f.kind, f.mc_version.as_str()), (Kind::NeoForge, "1.21.1"));
        assert!(installed_target(d.path(), Kind::Quilt, "26.2", "0.30.2").is_none());
    }

    #[tokio::test]
    async fn every_developer_test_ends_in_a_stopped_server_that_says_why() {
        use crate::core::Status;
        let tmp = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::new(
            tmp.path().join("data"),
            crate::config::Store::default(),
        ));
        let id = add_command(
            &core,
            CommandServer {
                name: "Test".into(),
                command: "never-run".into(),
                folder: tmp.path().display().to_string(),
                stop_command: "stop".into(),
            },
        )
        .unwrap();
        // read as a Minecraft server, so that its failures are explained
        core.edit_server(&id, |s| s.command.clear()).unwrap();
        for fault in crate::faults::ALL {
            let seq = core.live(&id, |l| l.seq);
            *core.fault.lock().unwrap() = Some(fault.id);
            let _ = crate::runtime::start(&core, &id).await;
            if fault.id == "stop_timeout" {
                crate::runtime::stop(&core, &id).unwrap();
            }
            for _ in 0..120 {
                if core.live(&id, |l| l.status == Status::Stopped) {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            core.live(&id, |l| {
                assert_eq!(l.status, Status::Stopped, "{}", fault.id);
                let said = l.console.iter().filter(|c| c.seq > seq).count();
                assert!(said > 1, "{}", fault.id);
                let explained = l.error.is_some() || l.problem.is_some();
                assert!(explained || fault.id == "stop_timeout", "{}", fault.id);
                let needs_reason = [
                    "heap",
                    "wrong_java",
                    "bind",
                    "world_open",
                    "missing_mod",
                    "client_mod",
                    "bad_world",
                    "missing_plugin",
                    "disk_full",
                    "bad_jar",
                    "file_locked",
                    "bad_plugin",
                    "new_plugin",
                    "bad_properties",
                ];
                if needs_reason.contains(&fault.id) {
                    assert!(l.problem.is_some(), "{}", fault.id);
                }
            });
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_command_server_is_read_from_the_folder_its_script_runs_in() {
        use crate::core::Status;
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("my server & more");
        let scripts = root.join("scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(root.join("server.properties"), "server-port=25599\n").unwrap();
        std::fs::write(root.join("playit-windows.exe"), "").unwrap();
        // answers like a Minecraft console, and ends in `pause` as many start scripts do
        std::fs::write(
            scripts.join("run.bat"),
            [
                "@echo off",
                "cd /d \"%~dp0..\"",
                "echo [12:00:00] [Server thread/INFO]: Done (1.0s)! For help",
                ":wait",
                "set x=",
                "set /p x=",
                "if \"%x%\"==\"stop\" goto end",
                "goto wait",
                ":end",
                "echo [12:00:00] [Server thread/INFO]: Stopping the server",
                "pause",
            ]
            .join("\r\n"),
        )
        .unwrap();
        let core = Arc::new(Core::new(
            tmp.path().join("data"),
            crate::config::Store::default(),
        ));
        let id = add_command(
            &core,
            CommandServer {
                name: "Mine".into(),
                command: "run.bat".into(),
                folder: scripts.display().to_string(),
                stop_command: "stop".into(),
            },
        )
        .unwrap();

        let view = core.view(core.server(&id).unwrap());
        assert_eq!(view.port, 25599);
        assert!(view
            .playit_exe
            .is_some_and(|p| p.ends_with("playit-windows.exe")));
        assert_eq!(view.kind_label, "Script");

        // one pointed out elsewhere is used instead of the one found
        let other = tmp.path().join("agent.exe");
        std::fs::write(&other, "").unwrap();
        let patch = |path: &str| serde_json::from_value(serde_json::json!({ "playitPath": path }));
        assert!(update(&core, &id, patch("nowhere.exe").unwrap()).is_err());
        update(&core, &id, patch(&other.display().to_string()).unwrap()).unwrap();
        assert_eq!(core.server(&id).unwrap().playit_exe(), Some(other));

        crate::runtime::start(&core, &id).await.unwrap();
        let wait = |what: fn(&mut crate::core::Live) -> bool| {
            let (core, id) = (core.clone(), id.clone());
            async move {
                for _ in 0..200 {
                    if core.live(&id, what) {
                        return true;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                false
            }
        };
        assert!(wait(|l| l.status == Status::Running).await);
        crate::runtime::stop(&core, &id).unwrap();
        assert!(wait(|l| l.status == Status::Stopped).await);
        assert!(core.live(&id, |l| l.error.is_none()));
    }

    #[tokio::test]
    async fn a_command_server_runs_stops_and_keeps_its_files() {
        let data = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::new(
            data.path().to_path_buf(),
            crate::config::Store::default(),
        ));
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("keep.txt"), "x").unwrap();
        let waits = if cfg!(windows) {
            "echo hello && ping -n 60 127.0.0.1 >nul"
        } else {
            "echo hello && sleep 60"
        };
        let id = add_command(
            &core,
            CommandServer {
                name: "Scripted".into(),
                command: waits.into(),
                folder: folder.path().to_string_lossy().into_owned(),
                stop_command: String::new(),
            },
        )
        .unwrap();

        runtime::start(&core, &id).await.unwrap();
        assert!(core.live(&id, |l| l.status == Status::Running));
        for _ in 0..100 {
            if core.live(&id, |l| l.console.iter().any(|x| x.text.contains("hello"))) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert!(core.live(&id, |l| l.console.iter().any(|x| x.text.contains("hello"))));

        // starting it again is refused before anything is pulled over the running server's files
        let original = tempfile::tempdir().unwrap();
        std::fs::write(original.path().join("pulled.txt"), "x").unwrap();
        core.edit_server(&id, |s| {
            s.origin = Some(crate::config::Origin {
                path: original.path().to_path_buf(),
                sync: crate::config::SyncPlan {
                    push_on_stop: false,
                    pull_on_start: true,
                },
                ..Default::default()
            });
        })
        .unwrap();
        assert!(runtime::start(&core, &id).await.is_err());
        assert!(!folder.path().join("pulled.txt").exists());
        core.edit_server(&id, |s| s.origin = None).unwrap();

        // with no stop command, stopping ends the whole process tree
        runtime::stop(&core, &id).unwrap();
        runtime::wait_stopped(&core, &id, std::time::Duration::from_secs(10))
            .await
            .unwrap();

        delete(&core, &id, true).unwrap();
        assert!(folder.path().join("keep.txt").is_file());
    }

    /// Everything the Options page can send at once, as the page sends it.
    #[tokio::test]
    async fn the_options_page_saves_everything_in_one_go() {
        use serde_json::json;
        let data = tempfile::tempdir().unwrap();
        let core = Arc::new(Core::new(
            data.path().to_path_buf(),
            crate::config::Store::default(),
        ));
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("paper-1.21.4-1.jar"), "x").unwrap();
        std::fs::write(
            src.path().join("server.properties"),
            "server-port=25575
",
        )
        .unwrap();
        let id = crate::api::call(
            &core,
            "import_server",
            json!({ "request": { "path": src.path(), "name": "A", "jar": "paper-1.21.4-1.jar", "kind": "paper",
                "mcVersion": "", "memoryMb": 2048, "icon": "grass", "acceptEula": true, "sync": {} } }),
        )
        .await
        .unwrap();
        let id = id.as_str().unwrap().to_string();
        let current = serde_json::to_value(core.server(&id).unwrap()).unwrap();
        let patch = json!({
            "name": "Renamed",
            "publicCustom": true,
            "publicAddress": "play.example.net",
            "autoStart": true,
            "monitoring": true,
            "memoryMb": 4096,
            "javaMajor": 21,
            "javaPath": "",
            "jvmArgs": "-Xmx1G",
            "icon": "creeper",
            "jar": "paper-1.21.4-1.jar",
            "recovery": { "enabled": true, "delaySecs": 10, "maxRestarts": 4, "windowMins": 20, "backoff": false, "onCleanExit": true },
            "upnp": current["upnp"],
            "sync": { "pushOnStop": true, "pullOnStart": false },
            "motdRotation": { "enabled": true, "intervalMin": 60, "entries": ["a", "b"], "anchor": 5 },
        });
        let out =
            crate::api::call(&core, "update_server", json!({ "id": id, "patch": patch })).await;
        assert!(out.is_ok(), "{out:?}");
        let saved = core.server(&id).unwrap();
        assert_eq!(saved.name, "Renamed");
        assert!(saved.public_custom);
        assert_eq!(saved.public_address, "play.example.net");
        assert_eq!(saved.memory_mb, 4096);
        assert!(saved.recovery.enabled && saved.recovery.on_clean_exit);
        let props = crate::api::call(
            &core,
            "set_properties",
            json!({ "id": id, "changes": { "server-port": "25580", "max-players": "10", "pvp": "false", "motd": "§aHi" } }),
        )
        .await;
        assert!(props.is_ok(), "{props:?}");
    }

    #[test]
    fn removing_a_custom_server_never_deletes_its_files() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("keep.txt"), "x").unwrap();
        let core = Arc::new(Core::new(
            tmp.path().join("data"),
            crate::config::Store::default(),
        ));
        let id = add_command(
            &core,
            CommandServer {
                name: "Mine".into(),
                command: "run.bat".into(),
                folder: tmp.path().display().to_string(),
                stop_command: String::new(),
            },
        )
        .unwrap();
        // as an imported folder marked Custom, which has no command
        core.edit_server(&id, |s| s.command.clear()).unwrap();
        delete(&core, &id, true).unwrap();
        assert!(core.server(&id).is_err());
        assert!(tmp.path().join("keep.txt").is_file());
    }

    #[tokio::test]
    async fn a_script_server_is_backed_up_and_restored_where_its_files_are() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("game");
        let scripts = tmp.path().join("scripts");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&scripts).unwrap();
        std::fs::write(game.join("server.properties"), "server-port=25598").unwrap();
        std::fs::write(game.join("notes.txt"), "before").unwrap();
        std::fs::write(scripts.join("run.bat"), "cd ..\\game").unwrap();
        let core = Arc::new(Core::new(
            tmp.path().join("data"),
            crate::config::Store::default(),
        ));
        let id = add_command(
            &core,
            CommandServer {
                name: "Mine".into(),
                command: "run.bat".into(),
                folder: scripts.display().to_string(),
                stop_command: String::new(),
            },
        )
        .unwrap();
        assert!(core.view(core.server(&id).unwrap()).unmanaged);
        assert!(crate::runtime::rcon_for(&core, &id).await.is_err());

        // asking for the worlds only saves everything, as there may be none
        let backup = crate::backups::create(&core, &id, "First", "world", "manual")
            .await
            .unwrap();
        assert_eq!(backup.scope, "full");

        // the script stops leading there, and the backup still goes back to the right place
        std::fs::write(scripts.join("run.bat"), "echo nothing").unwrap();
        std::fs::write(game.join("notes.txt"), "after").unwrap();
        crate::backups::restore(&core, &id, &backup.id)
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(game.join("notes.txt")).unwrap(),
            "before"
        );
        assert!(!scripts.join("notes.txt").exists());
    }
}
