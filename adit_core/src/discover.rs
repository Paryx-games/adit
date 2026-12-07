//! "Upload folder": looks through any folder for mods, plugins, datapacks, worlds and configs.

use crate::config::{Kind, Server};
use crate::content::{self, Slot};
use crate::core::{Busy, Core};
use crate::util::{safe_join, valid_file_name, Ctx, R};
use crate::worlds;
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::HashSet;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

const LIMIT: usize = 30_000;
const DEPTH: usize = 6;
/// Folders that never hold anything worth importing.
const SKIP: [&str; 12] = [
    ".git",
    ".fabric",
    ".mixin.out",
    "assets",
    "backups",
    "cache",
    "crash-reports",
    "libraries",
    "logs",
    "node_modules",
    "screenshots",
    "versions",
];

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*displayName\s*=\s*["']([^"'\r\n]+)"#).unwrap());
static VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*version\s*=\s*["']([^"'\r\n]+)"#).unwrap());
static CLIENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*clientSideOnly\s*=\s*true").unwrap());
static NEO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"modId\s*=\s*["']neoforge["']"#).unwrap());
static MOD_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?s)\[\[mods\]\].*?modId\s*=\s*["']([^"']+)"#).unwrap());
static YAML_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^name:\s*["']?([^"'\r\n#]+)"#).unwrap());
static YAML_VERSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^version:\s*["']?([^"'\r\n#]+)"#).unwrap());

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// Relative to the picked folder, empty for the folder itself.
    pub path: String,
    /// mod, plugin, datapack, resourcepack, world, config or jar.
    pub kind: &'static str,
    pub name: String,
    pub version: String,
    pub loaders: Vec<&'static str>,
    pub size: u64,
    pub files: u32,
    /// ready, warn, installed or no.
    pub status: &'static str,
    pub note: String,
    /// Whether it starts out ticked.
    pub pick: bool,
    /// Modrinth page, when the exact file is published there.
    pub url: String,
    #[serde(skip)]
    pub client_only: bool,
    #[serde(skip)]
    pub sha1: String,
}

#[derive(Serialize)]
pub struct Scan {
    pub items: Vec<Found>,
    /// True when the folder was too big to look through completely.
    pub truncated: bool,
}

#[derive(Serialize, Default)]
pub struct Report {
    pub added: u32,
    pub skipped: u32,
    pub worlds: Vec<String>,
}

fn entry_text<R2: Read + Seek>(zip: &mut zip::ZipArchive<R2>, name: &str) -> Option<String> {
    let mut out = Vec::new();
    zip.by_name(name)
        .ok()?
        .take(1 << 20)
        .read_to_end(&mut out)
        .ok()?;
    Some(String::from_utf8_lossy(&out).into_owned())
}

fn captured(re: &Regex, text: &str) -> String {
    re.captures(text)
        .map(|c| c[1].trim().to_string())
        // build placeholders such as ${file.jarVersion} say nothing
        .filter(|v| !v.contains("${"))
        .unwrap_or_default()
}

fn text(v: &Value) -> String {
    v.as_str()
        .filter(|s| !s.contains("${"))
        .unwrap_or_default()
        .to_string()
}

/// The mod ids a jar declares.
pub(crate) fn mod_ids(path: &Path) -> Vec<String> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let Ok(mut zip) = zip::ZipArchive::new(std::io::BufReader::new(file)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, pointer) in [
        ("fabric.mod.json", "/id"),
        ("quilt.mod.json", "/quilt_loader/id"),
    ] {
        if let Some(t) = entry_text(&mut zip, name) {
            let v: Value = serde_json::from_str(&t).unwrap_or_default();
            out.extend(v.pointer(pointer).and_then(Value::as_str).map(String::from));
        }
    }
    for name in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(t) = entry_text(&mut zip, name) {
            out.extend(MOD_ID.captures_iter(&t).map(|c| c[1].to_string()));
        }
    }
    out
}

/// Reads what a jar says about itself.
fn read_jar(path: &Path) -> Found {
    let mut out = Found {
        kind: "jar",
        ..Default::default()
    };
    let Ok(file) = std::fs::File::open(path) else {
        return out;
    };
    let Ok(mut zip) = zip::ZipArchive::new(std::io::BufReader::new(file)) else {
        return out;
    };
    let fill = |out: &mut Found, name: String, version: String| {
        if out.name.is_empty() {
            out.name = name;
        }
        if out.version.is_empty() {
            out.version = version;
        }
    };
    let mut client = Vec::new();
    if let Some(t) = entry_text(&mut zip, "fabric.mod.json") {
        let v: Value = serde_json::from_str(&t).unwrap_or_default();
        out.loaders.push("fabric");
        client.push(v["environment"] == "client");
        fill(&mut out, text(&v["name"]), text(&v["version"]));
    }
    if let Some(t) = entry_text(&mut zip, "quilt.mod.json") {
        let v: Value = serde_json::from_str(&t).unwrap_or_default();
        out.loaders.push("quilt");
        client.push(v["minecraft"]["environment"] == "client");
        fill(
            &mut out,
            text(&v["quilt_loader"]["metadata"]["name"]),
            text(&v["quilt_loader"]["version"]),
        );
    }
    for (name, loader) in [
        ("META-INF/neoforge.mods.toml", "neoforge"),
        ("META-INF/mods.toml", "forge"),
    ] {
        if let Some(t) = entry_text(&mut zip, name) {
            out.loaders.push(loader);
            // early NeoForge releases still used the Forge file name
            if loader == "forge" && NEO.is_match(&t) && !out.loaders.contains(&"neoforge") {
                out.loaders.push("neoforge");
            }
            client.push(CLIENT.is_match(&t));
            fill(&mut out, captured(&NAME, &t), captured(&VERSION, &t));
        }
    }
    if out.loaders.is_empty() {
        if let Some(t) = entry_text(&mut zip, "mcmod.info") {
            let v: Value = serde_json::from_str(&t).unwrap_or_default();
            let first = if v.is_array() {
                &v[0]
            } else {
                &v["modList"][0]
            };
            out.loaders.push("forge");
            fill(&mut out, text(&first["name"]), text(&first["version"]));
        }
    }
    let plugin =
        entry_text(&mut zip, "paper-plugin.yml").or_else(|| entry_text(&mut zip, "plugin.yml"));
    if let Some(t) = plugin {
        if out.loaders.is_empty() {
            out.kind = "plugin";
        } else {
            out.kind = "mod";
        }
        out.loaders.push("paper");
        fill(
            &mut out,
            captured(&YAML_NAME, &t),
            captured(&YAML_VERSION, &t),
        );
    } else if !out.loaders.is_empty() {
        out.kind = "mod";
    }
    out.client_only = !client.is_empty() && client.iter().all(|c| *c);
    out
}

/// Reads what a zip holds, if it is anything Minecraft knows.
fn read_zip(path: &Path) -> Option<&'static str> {
    let file = std::fs::File::open(path).ok()?;
    let zip = zip::ZipArchive::new(std::io::BufReader::new(file)).ok()?;
    let names: Vec<String> = zip.file_names().flatten().map(|n| n.into_owned()).collect();
    let has = |n: &str| names.iter().any(|x| x == n);
    let under = |p: &str| names.iter().any(|n| n.starts_with(p));
    if has("pack.mcmeta") && under("data/") {
        Some("datapack")
    } else if has("pack.mcmeta") {
        Some("resourcepack")
    } else {
        None
    }
}

fn measure(dir: &Path) -> (u64, u32) {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .take(LIMIT)
        .fold((0, 0), |(size, n), e| {
            (size + e.metadata().map_or(0, |m| m.len()), n + 1)
        })
}

fn hash(path: &Path) -> String {
    let mut h = Sha1::new();
    match std::fs::File::open(path).and_then(|mut f| std::io::copy(&mut f, &mut h)) {
        Ok(_) => crate::download::hex(&h.finalize()),
        Err(_) => String::new(),
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

fn base_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Finds everything of interest below `root`, without judging whether the server can use it.
fn walk(root: &Path) -> (Vec<Found>, bool) {
    let mut out = Vec::new();
    let mut seen = 0;
    let mut entries = walkdir::WalkDir::new(root)
        .max_depth(DEPTH)
        .sort_by_file_name()
        .into_iter();
    while let Some(entry) = entries.next() {
        let Ok(entry) = entry else { continue };
        seen += 1;
        if seen > LIMIT || out.len() >= 1000 {
            return (out, true);
        }
        let path = entry.path();
        let name = base_name(path);
        let lower = name.to_lowercase();
        let item = |kind: &'static str| Found {
            path: relative(root, path),
            kind,
            name: name.clone(),
            ..Default::default()
        };
        if entry.file_type().is_dir() {
            let folder = if path.join("level.dat").is_file() {
                Some("world")
            } else if path.join("pack.mcmeta").is_file() {
                Some(if path.join("data").is_dir() {
                    "datapack"
                } else {
                    "resourcepack"
                })
            } else if lower == "config" {
                Some("config")
            } else {
                None
            };
            if let Some(kind) = folder {
                let (size, files) = measure(path);
                if files > 0 {
                    out.push(Found {
                        size,
                        files,
                        ..item(kind)
                    });
                }
                entries.skip_current_dir();
            } else if entry.depth() > 0 && SKIP.contains(&lower.as_str()) {
                entries.skip_current_dir();
            }
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        let stem = lower.strip_suffix(".disabled").unwrap_or(&lower);
        let size = entry.metadata().map_or(0, |m| m.len());
        let mut found = if stem.ends_with(".jar") {
            let meta = read_jar(path);
            // a server or installer jar is not content
            if meta.kind == "jar" && (stem == "server.jar" || stem.contains("installer")) {
                continue;
            }
            let title = if meta.name.is_empty() {
                name.clone()
            } else {
                meta.name.clone()
            };
            Found {
                path: relative(root, path),
                name: title,
                ..meta
            }
        } else if stem.ends_with(".zip") {
            match read_zip(path) {
                Some(kind) => item(kind),
                None => continue,
            }
        } else {
            continue;
        };
        found.size = size;
        found.files = 1;
        found.sha1 = hash(path);
        out.push(found);
    }
    (out, false)
}

/// What the server already has, as lower case file names and hashes.
fn present(dir: &Path) -> (HashSet<String>, HashSet<String>) {
    let mut names = HashSet::new();
    let mut hashes = HashSet::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let lower = entry.file_name().to_string_lossy().to_lowercase();
        names.insert(
            lower
                .strip_suffix(".disabled")
                .unwrap_or(&lower)
                .to_string(),
        );
        if entry.path().is_file() {
            hashes.insert(hash(&entry.path()));
        }
    }
    (names, hashes)
}

/// The loader names a mod may declare to run on this server.
fn accepted(server: &Server, slot: Slot) -> Vec<&'static str> {
    let mut out = content::loaders(server, slot);
    // NeoForge for 1.20.1 still loads Forge mods
    if server.kind == Kind::NeoForge && server.mc_version == "1.20.1" {
        out.push("forge");
    }
    out
}

fn title(loader: &str) -> &str {
    match loader {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "paper" => "Paper",
        other => other,
    }
}

/// Decides what can be imported into this server.
fn judge(server: &Server, items: &mut [Found]) -> R<()> {
    let slot = Slot::of(server);
    let content_dir = slot.dir(server)?;
    let packs_dir = Slot::Datapacks.dir(server)?;
    let (names, hashes) = present(&content_dir);
    let (pack_names, _) = present(&packs_dir);
    let loaders = accepted(server, slot);
    let mut batch = HashSet::new();
    for f in items {
        let file = f.path.rsplit('/').next().unwrap_or_default().to_lowercase();
        let file = file.strip_suffix(".disabled").unwrap_or(&file).to_string();
        let (status, note): (&'static str, String) = match f.kind {
            "mod" | "plugin" | "jar" if slot == Slot::Datapacks => (
                "no",
                format!("{} servers don't load jars", server.kind.label()),
            ),
            "mod" | "plugin" | "jar" => {
                let fits = match slot {
                    Slot::Plugins => f.loaders.contains(&"paper"),
                    _ => f.loaders.iter().any(|l| loaders.contains(l)),
                };
                if names.contains(&file) || hashes.contains(&f.sha1) {
                    ("installed", "Already on this server".into())
                } else if !batch.insert(file.clone()) {
                    ("installed", "Listed twice in this folder".into())
                } else if f.kind == "jar" {
                    ("warn", "Couldn't tell what this jar is".into())
                } else if !fits && f.kind == "plugin" {
                    ("no", "A plugin, which this server can't load".into())
                } else if !fits {
                    let made: Vec<&str> = f.loaders.iter().map(|l| title(l)).collect();
                    ("no", format!("Made for {}", made.join(" and ")))
                } else if f.client_only && slot == Slot::Mods {
                    ("warn", "Client only, a server doesn't need it".into())
                } else {
                    ("ready", String::new())
                }
            }
            "datapack" if pack_names.contains(&file) => {
                ("installed", "Already in the active world".into())
            }
            "datapack" => ("ready", "Goes into the active world".into()),
            "resourcepack" => ("no", "Resource packs are loaded by players' games".into()),
            "world" => (
                "ready",
                "Copied in as a new world. Switch to it on the Worlds tab.".into(),
            ),
            "config" if slot != Slot::Mods => ("no", "Mod settings, for modded servers".into()),
            _ => ("ready", format!("{} settings files", f.files)),
        };
        f.pick = status == "ready" && !matches!(f.kind, "world" | "config");
        f.status = status;
        f.note = note;
    }
    Ok(())
}

fn source(server: &Server, path: &str) -> R<PathBuf> {
    let root = PathBuf::from(path);
    if !root.is_absolute() || !root.is_dir() {
        return Err("Pick a folder".into());
    }
    let real = root.canonicalize().ctx("Could not open the folder")?;
    let own = server
        .dir
        .canonicalize()
        .ctx("Could not open the server folder")?;
    if real.starts_with(&own) || own.starts_with(&real) {
        return Err("Pick a folder outside this server".into());
    }
    Ok(root)
}

fn look(server: &Server, path: &str) -> R<(PathBuf, Vec<Found>, bool)> {
    let root = source(server, path)?;
    let (mut items, truncated) = walk(&root);
    judge(server, &mut items)?;
    Ok((root, items, truncated))
}

pub async fn scan(core: &Core, id: &str, path: &str) -> R<Scan> {
    let server = core.server(id)?;
    let (s, p) = (server.clone(), path.to_string());
    let (_, mut items, truncated) = tokio::task::spawn_blocking(move || look(&s, &p))
        .await
        .ctx("Could not scan the folder")??;
    // Modrinth knows the exact file, so it can add a link and catch the wrong game version
    content::check_found(core, &server, &mut items).await;
    Ok(Scan { items, truncated })
}

fn copy_tree(from: &Path, to: &Path, replace: bool, report: &mut Report) -> R<()> {
    for entry in walkdir::WalkDir::new(from) {
        let entry = entry.ctx("Could not read the folder")?;
        let rel = entry.path().strip_prefix(from).ctx("Bad path")?;
        let target = safe_join(to, &rel.to_string_lossy())?;
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target).ctx("Could not create a folder")?;
        } else if entry.file_type().is_file() && entry.file_name() != "session.lock" {
            if target.exists() {
                if !replace {
                    report.skipped += 1;
                    continue;
                }
                trash::delete(&target).ctx("Could not move the old file to the Recycle Bin")?;
            }
            std::fs::copy(entry.path(), &target).ctx("Could not copy a file")?;
        }
    }
    Ok(())
}

fn copy_in(server: &Server, root: &Path, f: &Found, replace: bool, report: &mut Report) -> R<()> {
    let from = safe_join(root, &f.path)?;
    let file = base_name(&from);
    match f.kind {
        "mod" | "plugin" | "jar" | "datapack" => {
            let slot = if f.kind == "datapack" {
                Slot::Datapacks
            } else {
                Slot::of(server)
            };
            valid_file_name(&file)?;
            let dir = slot.dir(server)?;
            std::fs::create_dir_all(&dir).ctx("Could not create the folder")?;
            let target = dir.join(&file);
            if target.exists() {
                report.skipped += 1;
                return Ok(());
            }
            if from.is_dir() {
                copy_tree(&from, &target, false, report)?;
            } else {
                std::fs::copy(&from, &target).ctx("Could not copy the file")?;
            }
        }
        "world" => {
            let name = worlds::free_name(&server.dir, &file)?;
            copy_tree(&from, &server.dir.join(&name), false, report)?;
            report.worlds.push(name);
        }
        "config" => copy_tree(&from, &safe_join(&server.dir, "config")?, replace, report)?,
        _ => return Ok(()),
    }
    report.added += 1;
    Ok(())
}

/// Copies the chosen items in. Only things a fresh scan still offers can be named.
pub async fn import(
    core: &Arc<Core>,
    id: &str,
    path: &str,
    picks: Vec<String>,
    replace_config: bool,
) -> R<Report> {
    let server = core.server(id)?;
    let busy = Busy::begin(core, id, "Importing from a folder")?;
    let (s, p) = (server.clone(), path.to_string());
    let report = tokio::task::spawn_blocking(move || {
        let (root, items, _) = look(&s, &p)?;
        let mut report = Report::default();
        for f in items
            .iter()
            .filter(|f| matches!(f.status, "ready" | "warn") && picks.contains(&f.path))
        {
            copy_in(&s, &root, f, replace_config, &mut report)?;
        }
        if report.added == 0 && report.skipped == 0 {
            return Err("Nothing was imported".to_string());
        }
        Ok(report)
    })
    .await
    .ctx("Import failed")??;
    drop(busy);
    core.log(
        id,
        "you",
        format!("Imported {} items from {path}", report.added),
    );
    if Slot::of(&server) == Slot::Datapacks {
        content::reload_datapacks(core, id, Slot::Datapacks);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(path: &Path, files: &[(&str, &str)]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, body) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn server(dir: &Path, kind: &str) -> Server {
        serde_json::from_value(serde_json::json!({
            "id": "a", "name": "a", "dir": dir, "kind": kind, "mcVersion": "1.21.1",
            "jar": "server.jar", "javaMajor": 21, "memoryMb": 2048, "icon": "stone", "createdAt": 0,
        }))
        .unwrap()
    }

    fn pack(root: &Path) {
        archive(
            &root.join("mods/a.jar"),
            &[("fabric.mod.json", r#"{"name":"Alpha","version":"1.0"}"#)],
        );
        archive(
            &root.join("mods/b.jar"),
            &[(
                "fabric.mod.json",
                r#"{"name":"Looks","environment":"client"}"#,
            )],
        );
        archive(
            &root.join("mods/c.jar"),
            &[(
                "META-INF/neoforge.mods.toml",
                "[[mods]]\ndisplayName=\"Gamma\"\nversion=\"${file.jarVersion}\"\n",
            )],
        );
        archive(
            &root.join("plugins/d.jar"),
            &[("plugin.yml", "name: Delta\nversion: '2.1'\n")],
        );
        archive(
            &root.join("packs/e.zip"),
            &[("pack.mcmeta", "{}"), ("data/x/y.json", "{}")],
        );
        archive(&root.join("packs/f.zip"), &[("pack.mcmeta", "{}")]);
        std::fs::create_dir_all(root.join("saves/Home")).unwrap();
        std::fs::write(root.join("saves/Home/level.dat"), b"x").unwrap();
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::write(root.join("config/a.toml"), b"new").unwrap();
        std::fs::create_dir_all(root.join("libraries")).unwrap();
        archive(&root.join("libraries/lib.jar"), &[("x", "y")]);
    }

    #[test]
    fn sorts_a_folder_by_what_the_server_can_use() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        pack(source.path());
        let s = server(target.path(), "fabric");
        let (_, items, _) = look(&s, source.path().to_str().unwrap()).unwrap();
        let get = |p: &str| items.iter().find(|f| f.path == p).unwrap();
        assert_eq!(items.len(), 8, "{items:?}");
        assert_eq!(
            (get("mods/a.jar").name.as_str(), get("mods/a.jar").status),
            ("Alpha", "ready")
        );
        assert_eq!(get("mods/b.jar").status, "warn");
        assert_eq!(
            (get("mods/c.jar").status, get("mods/c.jar").note.as_str()),
            ("no", "Made for NeoForge")
        );
        assert_eq!(get("mods/c.jar").version, "");
        assert_eq!(
            (get("plugins/d.jar").kind, get("plugins/d.jar").status),
            ("plugin", "no")
        );
        assert_eq!(get("packs/e.zip").kind, "datapack");
        assert_eq!(get("packs/f.zip").status, "no");
        assert!(!get("saves/Home").pick && get("saves/Home").kind == "world");
        assert_eq!(get("config").kind, "config");
    }

    #[test]
    fn copies_only_what_was_picked_and_keeps_existing_settings() {
        let source = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        pack(source.path());
        std::fs::create_dir_all(target.path().join("config")).unwrap();
        std::fs::write(target.path().join("config/a.toml"), b"old").unwrap();
        let s = server(target.path(), "fabric");
        let (root, items, _) = look(&s, source.path().to_str().unwrap()).unwrap();
        let mut report = Report::default();
        for f in items
            .iter()
            .filter(|f| ["mods/a.jar", "saves/Home", "config"].contains(&f.path.as_str()))
        {
            copy_in(&s, &root, f, false, &mut report).unwrap();
        }
        assert!(target.path().join("mods/a.jar").is_file());
        assert!(!target.path().join("mods/b.jar").exists());
        assert!(target.path().join("Home/level.dat").is_file());
        assert_eq!(
            std::fs::read(target.path().join("config/a.toml")).unwrap(),
            b"old"
        );
        assert_eq!((report.added, report.skipped), (3, 1));
        let (_, again, _) = look(&s, source.path().to_str().unwrap()).unwrap();
        assert_eq!(
            again
                .iter()
                .find(|f| f.path == "mods/a.jar")
                .unwrap()
                .status,
            "installed"
        );
    }

    #[test]
    fn refuses_the_server_folder_itself() {
        let target = tempfile::tempdir().unwrap();
        let s = server(target.path(), "fabric");
        assert!(look(&s, target.path().to_str().unwrap()).is_err());
    }

    #[test]
    fn reads_names_from_plugins() {
        let d = tempfile::tempdir().unwrap();
        archive(
            &d.path().join("p.jar"),
            &[("plugin.yml", "name: Delta\nversion: '2.1'\n")],
        );
        let f = read_jar(&d.path().join("p.jar"));
        assert_eq!((f.name.as_str(), f.version.as_str()), ("Delta", "2.1"));
    }
}
