//! Mods, plugins and datapacks, installed from disk or from Modrinth.

use crate::config::{Kind, Server};
use crate::core::{Busy, Core, Status};
use crate::download::{self, Checksum};
use crate::util::{safe_join, valid_file_name, Ctx, R};
use crate::{curseforge, discover, props, runtime};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const API: &str = "https://api.modrinth.com/v2";
const SITE: &str = "https://modrinth.com";
const OFF: &str = ".disabled";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Plugins,
    Mods,
    Datapacks,
}

impl Slot {
    pub fn of(server: &Server) -> Slot {
        match server.kind {
            Kind::Paper | Kind::Purpur => Slot::Plugins,
            Kind::Fabric | Kind::Quilt | Kind::Forge | Kind::NeoForge => Slot::Mods,
            Kind::Vanilla => Slot::Datapacks,
            Kind::Custom if server.dir.join("mods").is_dir() => Slot::Mods,
            Kind::Custom if server.dir.join("plugins").is_dir() => Slot::Plugins,
            Kind::Custom => Slot::Datapacks,
        }
    }

    pub fn noun(self) -> &'static str {
        match self {
            Slot::Plugins => "plugin",
            Slot::Mods => "mod",
            Slot::Datapacks => "datapack",
        }
    }

    pub fn dir(self, server: &Server) -> R<PathBuf> {
        let rel = match self {
            Slot::Plugins => "plugins".to_string(),
            Slot::Mods => "mods".to_string(),
            Slot::Datapacks => format!("{}/datapacks", props::level_name(&server.dir)),
        };
        safe_join(&server.dir, &rel)
    }

    pub fn extension(self) -> &'static str {
        match self {
            Slot::Datapacks => ".zip",
            _ => ".jar",
        }
    }
}

/// The Modrinth loader names a server can run.
pub fn loaders(server: &Server, slot: Slot) -> Vec<&'static str> {
    match (slot, server.kind) {
        (Slot::Datapacks, _) => vec!["datapack"],
        (Slot::Plugins, Kind::Purpur) => vec!["purpur", "paper", "spigot", "bukkit"],
        (Slot::Plugins, _) => vec!["paper", "spigot", "bukkit"],
        (Slot::Mods, Kind::Fabric) => vec!["fabric"],
        // Quilt also loads most Fabric mods
        (Slot::Mods, Kind::Quilt) => vec!["quilt", "fabric"],
        (Slot::Mods, Kind::Forge) => vec!["forge"],
        (Slot::Mods, Kind::NeoForge) => vec!["neoforge"],
        (Slot::Mods, _) => {
            if server.jar.contains("neoforge") {
                vec!["neoforge"]
            } else if server.jar.contains("forge") {
                vec!["forge"]
            } else {
                vec!["fabric", "neoforge", "forge", "quilt"]
            }
        }
    }
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub file: String,
    pub enabled: bool,
    pub size: u64,
    pub title: String,
    pub version: String,
    pub icon: String,
    pub slug: String,
    pub project_id: String,
    pub version_id: String,
    pub update: Option<Update>,
    /// modrinth, curseforge or empty when neither knows the file.
    pub source: &'static str,
    /// The project page, empty when unknown.
    pub url: String,
    /// Projects this file cannot load without.
    pub requires: Vec<String>,
    /// Modrinth's `server_side`: required, optional, unsupported (client only) or unknown.
    #[serde(skip)]
    pub server_side: String,
    /// Modrinth's `client_side`, the same values for a player's game.
    #[serde(skip)]
    pub client_side: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub version_id: String,
    pub number: String,
}

#[derive(Serialize)]
pub struct Listing {
    pub noun: &'static str,
    /// Folder relative to the server.
    pub folder: String,
    pub loaders: Vec<&'static str>,
    pub items: Vec<Item>,
    /// False when Modrinth could not be reached.
    pub online: bool,
    /// Whether a CurseForge key has been added.
    pub curseforge: bool,
    /// Why CurseForge could not be asked.
    pub curseforge_error: Option<String>,
    /// Things enabled files need that are not there.
    pub missing: Vec<Missing>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub project_id: String,
    pub title: String,
    pub needed_by: Vec<String>,
    /// Set when it is installed but turned off.
    pub disabled_file: Option<String>,
    /// Adit cannot tell whether the server needs it or only players do.
    pub unsure: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Needed {
    pub project_id: String,
    pub title: String,
}

/// What installing a project would bring with it.
#[derive(Serialize, Default)]
pub struct Plan {
    pub required: Vec<Needed>,
    pub optional: Vec<Needed>,
    /// Installed things the project says it does not work with.
    pub clashes: Vec<String>,
}

/// The project ids a version lists under one kind of dependency.
pub fn related(version: &Value, kind: &str) -> Vec<String> {
    version["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["dependency_type"] == kind)
        .filter_map(|d| d["project_id"].as_str().map(str::to_string))
        .collect()
}

fn scan(dir: &Path, slot: Slot) -> R<Vec<(Item, String)>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(format!("Could not read the folder: {e}")),
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        if !entry.path().is_file() {
            continue;
        }
        let base = file.strip_suffix(OFF).unwrap_or(&file);
        if !base.to_lowercase().ends_with(slot.extension()) {
            continue;
        }
        let (sha1, size) = download::sha1_file(&entry.path()).ctx("Could not read content")?;
        let item = Item {
            enabled: !file.ends_with(OFF),
            title: base[..base.len() - 4].to_string(),
            file: file.clone(),
            size,
            ..Default::default()
        };
        out.push((item, sha1));
    }
    out.sort_by_key(|(i, _)| i.file.to_lowercase());
    Ok(out)
}

async fn scan_async(dir: PathBuf, slot: Slot) -> R<Vec<(Item, String)>> {
    tokio::task::spawn_blocking(move || scan(&dir, slot))
        .await
        .ctx("Could not scan content")?
}

fn ids_query(ids: &[String]) -> String {
    serde_json::to_string(ids).unwrap_or_else(|_| "[]".into())
}

fn project_page(project: &Value) -> String {
    let kind = project["project_type"].as_str().filter(|k| {
        [
            "mod",
            "modpack",
            "resourcepack",
            "shader",
            "plugin",
            "datapack",
        ]
        .contains(k)
    });
    let kind = kind.unwrap_or("project");
    let slug = project["slug"]
        .as_str()
        .or_else(|| project["id"].as_str())
        .unwrap_or_default();
    format!("{SITE}/{kind}/{slug}")
}

/// Looks the files of a scanned folder up on Modrinth, adding links and flagging misfits.
pub async fn check_found(core: &Core, server: &Server, items: &mut [discover::Found]) {
    let hashes: Vec<&str> = items
        .iter()
        .filter(|f| !f.sha1.is_empty())
        .map(|f| f.sha1.as_str())
        .collect();
    if hashes.is_empty() {
        return;
    }
    let Ok(versions) = download::json::<HashMap<String, Value>>(
        core.http
            .post(format!("{API}/version_files"))
            .json(&json!({ "hashes": hashes, "algorithm": "sha1" })),
    )
    .await
    else {
        return;
    };
    let ids: Vec<String> = versions
        .values()
        .filter_map(|v| v["project_id"].as_str().map(str::to_string))
        .collect();
    if ids.is_empty() {
        return;
    }
    let projects: Vec<Value> = download::json(
        core.http
            .get(format!("{API}/projects"))
            .query(&[("ids", ids_query(&ids))]),
    )
    .await
    .unwrap_or_default();
    for f in items {
        let Some(v) = versions.get(&f.sha1) else {
            continue;
        };
        let project = projects.iter().find(|p| p["id"] == v["project_id"]);
        if let Some(p) = project {
            f.url = project_page(p);
            if let Some(title) = p["title"].as_str() {
                f.name = title.to_string();
            }
        }
        if let Some(n) = v["version_number"].as_str() {
            f.version = n.to_string();
        }
        if f.status != "ready" {
            continue;
        }
        let wrong_game = server.mc_version != "unknown"
            && v["game_versions"]
                .as_array()
                .is_some_and(|g| !g.iter().any(|g| g == server.mc_version.as_str()));
        let note = if wrong_game {
            let made: Vec<&str> = v["game_versions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            Some(format!(
                "Made for Minecraft {}",
                made.last().copied().unwrap_or("another version")
            ))
        } else if project.is_some_and(|p| p["server_side"] == "unsupported") {
            Some("Client only, a server doesn't need it".into())
        } else {
            None
        };
        if let Some(note) = note {
            f.status = "warn";
            f.note = note;
            f.pick = false;
        }
    }
}

async fn describe(
    core: &Core,
    server: &Server,
    slot: Slot,
    found: &mut [(Item, String)],
    check_updates: bool,
) -> R<()> {
    let hashes: Vec<&str> = found.iter().map(|(_, h)| h.as_str()).collect();
    if hashes.is_empty() {
        return Ok(());
    }
    let versions: HashMap<String, Value> = download::json(
        core.http
            .post(format!("{API}/version_files"))
            .json(&json!({ "hashes": hashes, "algorithm": "sha1" })),
    )
    .await?;
    let ids: Vec<String> = versions
        .values()
        .filter_map(|v| v["project_id"].as_str().map(str::to_string))
        .collect();
    let projects: Vec<Value> = if ids.is_empty() {
        vec![]
    } else {
        download::json(
            core.http
                .get(format!("{API}/projects"))
                .query(&[("ids", ids_query(&ids))]),
        )
        .await?
    };
    let updates: HashMap<String, Value> = if check_updates && !versions.is_empty() {
        download::json(
            core.http
                .post(format!("{API}/version_files/update"))
                .json(&json!({
                    "hashes": versions.keys().collect::<Vec<_>>(),
                    "algorithm": "sha1",
                    "loaders": loaders(server, slot),
                    "game_versions": [server.mc_version],
                })),
        )
        .await?
    } else {
        HashMap::new()
    };
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    for (item, hash) in found {
        let Some(v) = versions.get(hash.as_str()) else {
            continue;
        };
        item.version = s(&v["version_number"]);
        item.version_id = s(&v["id"]);
        item.project_id = s(&v["project_id"]);
        item.source = "modrinth";
        item.requires = related(v, "required");
        item.url = format!("{SITE}/project/{}", item.project_id);
        if let Some(p) = projects.iter().find(|p| p["id"] == v["project_id"]) {
            item.title = s(&p["title"]);
            item.slug = s(&p["slug"]);
            item.icon = s(&p["icon_url"]);
            item.server_side = s(&p["server_side"]);
            item.client_side = s(&p["client_side"]);
            item.url = project_page(p);
        }
        if let Some(u) = updates.get(hash.as_str()) {
            if u["id"] != v["id"] {
                item.update = Some(Update {
                    version_id: s(&u["id"]),
                    number: s(&u["version_number"]),
                });
            }
        }
    }
    Ok(())
}

pub async fn list(core: &Core, id: &str, check_updates: bool) -> R<Listing> {
    let server = core.server(id)?;
    let slot = Slot::of(&server);
    let dir = slot.dir(&server)?;
    let folder = dir
        .strip_prefix(&server.dir)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    std::fs::create_dir_all(&dir).ctx("Could not create the folder")?;
    let mut found = scan_async(dir, slot).await?;
    let online = describe(core, &server, slot, &mut found, check_updates)
        .await
        .is_ok();
    let has_key = core.curseforge_key().is_some();
    let mut curseforge_error = None;
    if has_key {
        let folder = slot.dir(&server)?;
        curseforge_error =
            curseforge::describe(core, &server, slot, &folder, &mut found, check_updates)
                .await
                .err();
    }
    let items: Vec<Item> = found.into_iter().map(|(i, _)| i).collect();
    let missing = if slot == Slot::Datapacks {
        Vec::new()
    } else {
        missing(core, &items, &loaders(&server, slot))
            .await
            .unwrap_or_default()
    };
    Ok(Listing {
        missing,
        noun: slot.noun(),
        folder,
        loaders: loaders(&server, slot),
        items,
        online,
        curseforge: has_key,
        curseforge_error,
    })
}

pub async fn versions(core: &Core, ids: &[String]) -> R<Vec<Value>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    download::json(
        core.http
            .get(format!("{API}/versions"))
            .query(&[("ids", ids_query(ids))]),
    )
    .await
}

pub async fn projects(core: &Core, ids: &[String]) -> R<Vec<Value>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    download::json(
        core.http
            .get(format!("{API}/projects"))
            .query(&[("ids", ids_query(ids))]),
    )
    .await
}

/// A requirement no enabled file provides.
#[derive(Debug, PartialEq)]
struct Unmet {
    project_id: String,
    needed_by: Vec<String>,
    /// One of those says itself that it runs on servers.
    on_server: bool,
}

/// Required projects that no enabled file provides. Client only files are not asked what they need,
/// as a server does not run them.
fn unmet(items: &[Item]) -> Vec<Unmet> {
    let have: HashSet<&str> = items
        .iter()
        .filter(|i| i.enabled)
        .map(|i| i.project_id.as_str())
        .collect();
    let mut out: Vec<Unmet> = Vec::new();
    for item in items
        .iter()
        .filter(|i| i.enabled && i.server_side != "unsupported")
    {
        let on_server = item.server_side == "required";
        for id in item.requires.iter().filter(|r| !have.contains(r.as_str())) {
            match out.iter_mut().find(|u| u.project_id == *id) {
                Some(u) => {
                    u.needed_by.push(item.title.clone());
                    u.on_server |= on_server;
                }
                None => out.push(Unmet {
                    project_id: id.clone(),
                    needed_by: vec![item.title.clone()],
                    on_server,
                }),
            }
        }
    }
    out
}

/// Whether a server could use this project at all: not client only, and made for its software.
fn for_server(project: &Value, loaders: &[&str]) -> bool {
    let fits = project["loaders"].as_array().is_none_or(|made| {
        made.is_empty()
            || made
                .iter()
                .any(|m| loaders.iter().any(|l| m.as_str() == Some(l)))
    });
    fits && project["server_side"] != "unsupported"
}

async fn missing(core: &Core, items: &[Item], loaders: &[&str]) -> R<Vec<Missing>> {
    let unmet = unmet(items);
    let ids: Vec<String> = unmet.iter().map(|u| u.project_id.clone()).collect();
    let known = projects(core, &ids).await?;
    Ok(unmet
        .into_iter()
        .filter_map(|u| {
            let Unmet {
                project_id,
                needed_by,
                on_server,
            } = u;
            let project = known
                .iter()
                .find(|p| p["id"] == project_id.as_str())
                .filter(|p| for_server(p, loaders))?;
            let title = project["title"].as_str()?.to_string();
            // the same thing from another site, or under another file, counts as being there
            let provided = items.iter().any(|i| {
                i.enabled && i.project_id != project_id && i.title.eq_ignore_ascii_case(&title)
            });
            let disabled_file = items
                .iter()
                .find(|i| !i.enabled && i.project_id == project_id)
                .map(|i| i.file.clone());
            (!provided).then_some(Missing {
                project_id,
                title,
                needed_by,
                disabled_file,
                unsure: !(on_server && project["server_side"] == "required"),
            })
        })
        .collect())
}

/// What an install would add, so it can be shown first.
pub async fn plan(core: &Core, id: &str, source: &str, project: &str) -> R<Plan> {
    let server = core.server(id)?;
    let slot = Slot::of(&server);
    let dir = slot.dir(&server)?;
    let mut found = scan_async(dir.clone(), slot).await?;
    if source == "curseforge" {
        let present = found.into_iter().map(|(i, _)| i.file).collect();
        return curseforge::plan(core, &server, slot, &dir, present, project).await;
    }
    describe(core, &server, slot, &mut found, false).await?;
    let have: HashMap<String, String> = found
        .into_iter()
        .filter(|(i, _)| !i.project_id.is_empty())
        .map(|(i, _)| (i.project_id, i.title))
        .collect();
    let top = best_version(core, &server, slot, project).await?;
    let mut required: Vec<String> = Vec::new();
    let mut clashes = related(&top, "incompatible");
    let mut queue = related(&top, "required");
    while let Some(next) = queue.pop() {
        if have.contains_key(&next) || required.contains(&next) || required.len() >= 30 {
            continue;
        }
        // a dependency with no build is reported properly by the install itself
        if let Ok(version) = best_version(core, &server, slot, &next).await {
            queue.extend(related(&version, "required"));
            clashes.extend(related(&version, "incompatible"));
        }
        required.push(next);
    }
    let optional: Vec<String> = related(&top, "optional")
        .into_iter()
        .filter(|p| !have.contains_key(p) && !required.contains(p))
        .collect();
    let all: Vec<String> = required.iter().chain(&optional).cloned().collect();
    let known = projects(core, &all).await?;
    let named = |ids: Vec<String>| {
        ids.into_iter()
            .filter_map(|project_id| {
                let title = known.iter().find(|p| p["id"] == project_id.as_str())?["title"]
                    .as_str()?
                    .to_string();
                Some(Needed { project_id, title })
            })
            .collect()
    };
    clashes.sort();
    clashes.dedup();
    Ok(Plan {
        required: named(required),
        optional: named(optional),
        clashes: clashes
            .iter()
            .filter_map(|p| have.get(p).cloned())
            .collect(),
    })
}

/// The installed files that have no build for another Minecraft version.
pub async fn without_build(core: &Core, id: &str, version: &str) -> R<Vec<String>> {
    let server = core.server(id)?;
    let slot = Slot::of(&server);
    let mut found = scan_async(slot.dir(&server)?, slot).await?;
    found.retain(|(i, _)| i.enabled);
    describe(core, &server, slot, &mut found, false).await?;
    found.retain(|(i, _)| !i.project_id.is_empty());
    if found.is_empty() {
        return Ok(vec![]);
    }
    let builds: HashMap<String, Value> = download::json(
        core.http
            .post(format!("{API}/version_files/update"))
            .json(&json!({
                "hashes": found.iter().map(|(_, h)| h).collect::<Vec<_>>(),
                "algorithm": "sha1",
                "loaders": loaders(&server, slot),
                "game_versions": [version],
            })),
    )
    .await?;
    Ok(found
        .into_iter()
        .filter(|(_, hash)| !builds.contains_key(hash))
        .map(|(i, _)| i.title)
        .collect())
}

pub async fn search(
    core: &Core,
    id: &str,
    source: &str,
    query: &str,
    sort: &str,
    offset: u32,
) -> R<Value> {
    let server = core.server(id)?;
    let slot = Slot::of(&server);
    if source == "curseforge" {
        return curseforge::search(core, &server, slot, query, sort, offset).await;
    }
    let mut facets: Vec<Vec<String>> = vec![loaders(&server, slot)
        .iter()
        .map(|l| format!("categories:{l}"))
        .collect()];
    if server.mc_version != "unknown" {
        facets.push(vec![format!("versions:{}", server.mc_version)]);
    }
    if slot != Slot::Datapacks {
        facets.push(vec!["server_side!=unsupported".into()]);
        // packs share the loader tags but cannot be installed as a single file
        facets.push(vec!["project_type!=modpack".into()]);
    }
    let sort = match sort {
        "downloads" | "follows" | "newest" | "updated" => sort,
        _ => "relevance",
    };
    let mut reply: Value = download::json(core.http.get(format!("{API}/search")).query(&[
        ("query", query.to_string()),
        ("facets", serde_json::to_string(&facets).ctx("Bad search")?),
        ("index", sort.to_string()),
        ("offset", offset.to_string()),
        ("limit", "20".to_string()),
    ]))
    .await?;
    for hit in reply["hits"].as_array_mut().into_iter().flatten() {
        hit["url"] = json!(project_page(hit));
    }
    Ok(reply)
}

fn check_id(id: &str) -> R<()> {
    if id.is_empty()
        || id.len() > 64
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
    {
        return Err("Invalid Modrinth id".into());
    }
    Ok(())
}

/// The newest release for this server, falling back to a beta when there is no release.
pub async fn best_version(core: &Core, server: &Server, slot: Slot, project: &str) -> R<Value> {
    check_id(project)?;
    let mut query = vec![(
        "loaders",
        ids_query(
            &loaders(server, slot)
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
        ),
    )];
    if server.mc_version != "unknown" {
        query.push((
            "game_versions",
            ids_query(std::slice::from_ref(&server.mc_version)),
        ));
    }
    let versions: Vec<Value> = download::json(
        core.http
            .get(format!("{API}/project/{project}/version"))
            .query(&query),
    )
    .await?;
    versions
        .iter()
        .find(|v| v["version_type"] == "release")
        .or_else(|| versions.first())
        .cloned()
        .ok_or_else(|| format!("No version of that project supports {}", server.mc_version))
}

async fn fetch(core: &Core, dir: &Path, slot: Slot, version: &Value, busy: &mut Busy) -> R<String> {
    let files = version["files"]
        .as_array()
        .ok_or("That version has no files")?;
    let usable = |f: &&Value| {
        f["filename"]
            .as_str()
            .is_some_and(|n| n.to_lowercase().ends_with(slot.extension()))
    };
    let file = files
        .iter()
        .filter(usable)
        .find(|f| f["primary"] == true)
        .or_else(|| files.iter().find(usable))
        .ok_or_else(|| format!("That version has no {} file", slot.extension()))?;
    let name = file["filename"].as_str().ok_or("Missing file name")?;
    valid_file_name(name)?;
    let url = file["url"].as_str().ok_or("Missing download link")?;
    let sum = file["hashes"]["sha512"]
        .as_str()
        .map(|s| Checksum::Sha512(s.into()))
        .ok_or("Missing checksum")?;
    let label = format!("Downloading {name}");
    download::file(&core.http, url, &dir.join(name), sum, |d, t| {
        busy.progress(&label, d, t)
    })
    .await?;
    Ok(name.to_string())
}

/// Installs a project and everything it requires. Returns the new file names.
pub async fn install(core: &Arc<Core>, id: &str, source: &str, project: &str) -> R<Vec<String>> {
    let server = core.server(id)?;
    let slot = Slot::of(&server);
    let dir = slot.dir(&server)?;
    let mut busy = Busy::begin(core, id, "Installing content")?;
    let mut found = scan_async(dir.clone(), slot).await?;
    if source == "curseforge" {
        std::fs::create_dir_all(&dir).ctx("Could not create the folder")?;
        let present = found.into_iter().map(|(i, _)| i.file).collect();
        let added =
            curseforge::install(core, &server, slot, &dir, present, project, &mut busy).await;
        drop(busy);
        return finish_install(core, id, slot, added?);
    }
    describe(core, &server, slot, &mut found, false).await?;
    let mut have: HashSet<String> = found.iter().map(|(i, _)| i.project_id.clone()).collect();
    let mut queue = vec![(project.to_string(), None::<String>)];
    let mut added = Vec::new();
    while let Some((project, pinned)) = queue.pop() {
        if !have.insert(project.clone()) {
            continue;
        }
        let version = match pinned {
            Some(v) => {
                check_id(&v)?;
                let v: Value = download::json(core.http.get(format!("{API}/version/{v}"))).await?;
                let fits = v["game_versions"]
                    .as_array()
                    .is_some_and(|g| g.iter().any(|g| g == server.mc_version.as_str()));
                if fits {
                    v
                } else {
                    best_version(core, &server, slot, &project).await?
                }
            }
            None => best_version(core, &server, slot, &project).await?,
        };
        added.push(fetch(core, &dir, slot, &version, &mut busy).await?);
        for dep in version["dependencies"].as_array().into_iter().flatten() {
            if dep["dependency_type"] != "required" || added.len() > 30 {
                continue;
            }
            if let Some(p) = dep["project_id"].as_str() {
                queue.push((p.into(), dep["version_id"].as_str().map(str::to_string)));
            }
        }
    }
    drop(busy);
    finish_install(core, id, slot, added)
}

fn finish_install(core: &Core, id: &str, slot: Slot, added: Vec<String>) -> R<Vec<String>> {
    if added.is_empty() {
        return Err("That is already installed".into());
    }
    core.log(id, "you", format!("Installed {}", added.join(", ")));
    reload_datapacks(core, id, slot);
    Ok(added)
}

pub fn reload_datapacks(core: &Core, id: &str, slot: Slot) {
    if slot == Slot::Datapacks && core.live(id, |l| l.status == Status::Running) {
        let _ = runtime::send(core, id, "reload");
    }
}

fn locate(core: &Core, id: &str, file: &str) -> R<(Slot, PathBuf, PathBuf)> {
    let server = core.server(id)?;
    let slot = Slot::of(&server);
    valid_file_name(file)?;
    let dir = slot.dir(&server)?;
    let path = dir.join(file);
    if !path.is_file() {
        return Err("That file no longer exists".into());
    }
    Ok((slot, dir, path))
}

/// Windows keeps loaded jars open, so changing them needs a stopped server.
fn require_unlocked(core: &Core, id: &str, slot: Slot) -> R<()> {
    if slot != Slot::Datapacks && core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server to change loaded files".into());
    }
    Ok(())
}

pub async fn upgrade(
    core: &Arc<Core>,
    id: &str,
    file: &str,
    source: &str,
    project: &str,
    version: &str,
) -> R<()> {
    check_id(version)?;
    let (slot, dir, old) = locate(core, id, file)?;
    require_unlocked(core, id, slot)?;
    let mut busy = Busy::begin(core, id, "Updating content")?;
    let name = if source == "curseforge" {
        curseforge::download_file(core, &dir, slot, project, version, &mut busy).await?
    } else {
        let v: Value = download::json(core.http.get(format!("{API}/version/{version}"))).await?;
        fetch(core, &dir, slot, &v, &mut busy).await?
    };
    if name != file && format!("{name}{OFF}") != file {
        trash::delete(&old).ctx("Could not remove the old version")?;
    }
    if file.ends_with(OFF) {
        std::fs::rename(dir.join(&name), dir.join(format!("{name}{OFF}")))
            .ctx("Could not keep it disabled")?;
    }
    drop(busy);
    core.log(id, "you", format!("Updated {file} to {name}"));
    reload_datapacks(core, id, slot);
    Ok(())
}

pub fn toggle(core: &Core, id: &str, file: &str) -> R<()> {
    let (slot, dir, path) = locate(core, id, file)?;
    require_unlocked(core, id, slot)?;
    let next = match file.strip_suffix(OFF) {
        Some(base) => base.to_string(),
        None => format!("{file}{OFF}"),
    };
    let target = dir.join(next);
    if target.exists() {
        return Err("Both an enabled and a disabled copy exist".into());
    }
    std::fs::rename(path, target).ctx("Could not rename the file")?;
    reload_datapacks(core, id, slot);
    Ok(())
}

pub fn remove(core: &Core, id: &str, file: &str) -> R<()> {
    let (slot, _, path) = locate(core, id, file)?;
    require_unlocked(core, id, slot)?;
    trash::delete(path).ctx("Could not move the file to the Recycle Bin")?;
    reload_datapacks(core, id, slot);
    Ok(())
}

pub fn add_files(core: &Core, id: &str, paths: &[String]) -> R<u32> {
    let server = core.server(id)?;
    let slot = Slot::of(&server);
    let dir = slot.dir(&server)?;
    std::fs::create_dir_all(&dir).ctx("Could not create the folder")?;
    let mut added = 0;
    for p in paths {
        let p = Path::new(p);
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !p.is_file() || !name.to_lowercase().ends_with(slot.extension()) {
            return Err(format!("{name} is not a {} file", slot.extension()));
        }
        let target = dir.join(name);
        if target.exists() {
            return Err(format!("{name} is already there"));
        }
        std::fs::copy(p, target).ctx("Could not copy the file")?;
        added += 1;
    }
    reload_datapacks(core, id, slot);
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_enabled_files_need_and_lack_is_unmet() {
        let item = |id: &str, enabled, requires: &[&str]| Item {
            project_id: id.into(),
            title: id.to_uppercase(),
            enabled,
            requires: requires.iter().map(|r| r.to_string()).collect(),
            ..Default::default()
        };
        let items = [
            item("a", true, &["lib", "api"]),
            item("b", true, &["lib"]),
            item("api", true, &[]),
            item("off", false, &["other"]),
            Item {
                server_side: "unsupported".into(),
                ..item("client", true, &["screens"])
            },
        ];
        assert_eq!(
            unmet(&items),
            vec![Unmet {
                project_id: "lib".into(),
                needed_by: vec!["A".into(), "B".into()],
                on_server: false,
            }]
        );
    }

    #[test]
    fn a_server_is_not_asked_for_what_it_cannot_use() {
        let project = |side: &str, made: &[&str]| json!({ "server_side": side, "loaders": made });
        assert!(for_server(&project("optional", &["fabric"]), &["fabric"]));
        assert!(for_server(&project("unknown", &[]), &["fabric"]));
        assert!(!for_server(
            &project("unsupported", &["fabric"]),
            &["fabric"]
        ));
        // a Quilt library means nothing to a Fabric server
        assert!(!for_server(&project("optional", &["quilt"]), &["fabric"]));
    }
}
