//! CurseForge, through its official API. Needs the person's own API key.

use crate::config::{Kind, Server};
use crate::content::{Item, Needed, Plan, Slot, Update};
use crate::core::{Busy, Core};
use crate::download::{self, Checksum};
use crate::util::{valid_file_name, Ctx, R};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const API: &str = "https://api.curseforge.com";
const MINECRAFT: u32 = 432;
const PAGE: u32 = 20;

fn base() -> String {
    // test builds can point at a stand-in; release builds only ever send the key to CurseForge
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ADIT_CURSEFORGE_API") {
        return url;
    }
    API.to_string()
}

fn class(slot: Slot) -> u32 {
    match slot {
        Slot::Mods => 6,
        Slot::Plugins => 5,
        Slot::Datapacks => 6945,
    }
}

/// CurseForge loader numbers to try, best first. Empty means any.
fn loader_types(server: &Server, slot: Slot) -> Vec<u32> {
    if slot != Slot::Mods {
        return vec![];
    }
    match server.kind {
        Kind::Forge => vec![1],
        Kind::Fabric => vec![4],
        // Quilt also loads most Fabric mods
        Kind::Quilt => vec![5, 4],
        Kind::NeoForge => vec![6],
        _ => vec![],
    }
}

fn key(core: &Core) -> R<String> {
    core.curseforge_key()
        .ok_or_else(|| "Add your CurseForge API key in Settings first".to_string())
}

async fn send(request: reqwest::RequestBuilder, key: &str) -> R<Value> {
    download::json(
        request
            .header("x-api-key", key)
            .header("accept", "application/json"),
    )
    .await
    .map_err(|e| {
        if e.contains("401") || e.contains("403") {
            "CurseForge rejected the API key".to_string()
        } else {
            e
        }
    })
}

async fn get(core: &Core, path: &str, query: &[(&str, String)]) -> R<Value> {
    send(
        core.http.get(format!("{}{path}", base())).query(query),
        &key(core)?,
    )
    .await
}

async fn post(core: &Core, path: &str, body: Value) -> R<Value> {
    send(
        core.http.post(format!("{}{path}", base())).json(&body),
        &key(core)?,
    )
    .await
}

/// Fails unless CurseForge accepts the key.
pub async fn check_key(core: &Core, key: &str) -> R<()> {
    send(
        core.http.get(format!("{}/v1/games/{MINECRAFT}", base())),
        key,
    )
    .await
    .map(|_| ())
}

/// CurseForge's file fingerprint: MurmurHash2 with seed 1 over the bytes minus whitespace.
pub fn fingerprint(bytes: &[u8]) -> u32 {
    let data: Vec<u8> = bytes
        .iter()
        .copied()
        .filter(|b| !matches!(b, 9 | 10 | 13 | 32))
        .collect();
    murmur2(&data, 1)
}

fn murmur2(data: &[u8], seed: u32) -> u32 {
    const M: u32 = 0x5bd1_e995;
    let mut h = seed ^ data.len() as u32;
    let (words, tail) = data.as_chunks::<4>();
    for word in words {
        let mut k = u32::from_le_bytes(*word).wrapping_mul(M);
        k ^= k >> 24;
        h = h.wrapping_mul(M) ^ k.wrapping_mul(M);
    }
    if !tail.is_empty() {
        for (i, b) in tail.iter().enumerate() {
            h ^= u32::from(*b) << (8 * i);
        }
        h = h.wrapping_mul(M);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(M);
    h ^ (h >> 15)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn number(id: &str) -> R<u64> {
    id.parse().map_err(|_| "Invalid CurseForge id".to_string())
}

/// A project's own page, only ever on the CurseForge website.
fn page(project: &Value) -> String {
    let url = text(&project["links"]["websiteUrl"]);
    if url.starts_with("https://www.curseforge.com/") {
        url
    } else {
        String::new()
    }
}

/// Which CurseForge file each local file is, keyed by file name.
pub async fn identify(
    core: &Core,
    dir: &Path,
    files: Vec<String>,
) -> R<HashMap<String, (u64, Value)>> {
    if files.is_empty() {
        return Ok(HashMap::new());
    }
    let dir: PathBuf = dir.to_path_buf();
    let prints = tokio::task::spawn_blocking(move || {
        files
            .into_iter()
            .filter_map(|f| {
                let bytes = std::fs::read(dir.join(&f)).ok()?;
                Some((f, fingerprint(&bytes)))
            })
            .collect::<Vec<_>>()
    })
    .await
    .ctx("Could not read content")?;
    let reply = post(
        core,
        &format!("/v1/fingerprints/{MINECRAFT}"),
        json!({ "fingerprints": prints.iter().map(|(_, p)| *p).collect::<Vec<_>>() }),
    )
    .await?;
    let mut by_print = HashMap::new();
    for found in reply["data"]["exactMatches"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let file = &found["file"];
        if let (Some(print), Some(project)) = (
            file["fileFingerprint"].as_u64(),
            file["modId"].as_u64().or_else(|| found["id"].as_u64()),
        ) {
            by_print.insert(print, (project, file.clone()));
        }
    }
    Ok(prints
        .into_iter()
        .filter_map(|(f, p)| by_print.get(&u64::from(p)).map(|m| (f, m.clone())))
        .collect())
}

async fn projects(core: &Core, ids: &[u64]) -> R<Vec<Value>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let reply = post(core, "/v1/mods", json!({ "modIds": ids })).await?;
    Ok(reply["data"].as_array().cloned().unwrap_or_default())
}

/// The newest release among `files` that runs on `mc`, falling back to a beta.
fn pick<'a>(files: &'a [Value], mc: &str, extension: &str) -> Option<&'a Value> {
    files
        .iter()
        .filter(|f| f["isServerPack"] != true && f["isAvailable"] != false)
        .filter(|f| {
            f["fileName"]
                .as_str()
                .is_some_and(|n| n.to_lowercase().ends_with(extension))
        })
        .filter(|f| {
            mc == "unknown"
                || f["gameVersions"]
                    .as_array()
                    .is_some_and(|g| g.iter().any(|g| g == mc))
        })
        .max_by_key(|f| (f["releaseType"] == 1, text(&f["fileDate"])))
}

async fn best_file(core: &Core, server: &Server, slot: Slot, project: u64) -> R<Option<Value>> {
    let mut tries: Vec<Option<u32>> = loader_types(server, slot).into_iter().map(Some).collect();
    if tries.is_empty() {
        tries.push(None);
    }
    for loader in tries {
        let mut query = vec![("pageSize", "50".to_string())];
        if server.mc_version != "unknown" {
            query.push(("gameVersion", server.mc_version.clone()));
        }
        if let Some(l) = loader {
            query.push(("modLoaderType", l.to_string()));
        }
        let reply = get(core, &format!("/v1/mods/{project}/files"), &query).await?;
        let files = reply["data"].as_array().cloned().unwrap_or_default();
        if let Some(f) = pick(&files, &server.mc_version, slot.extension()) {
            return Ok(Some(f.clone()));
        }
    }
    Ok(None)
}

/// Fills in names, pictures, links and updates for items Modrinth did not recognise.
pub async fn describe(
    core: &Core,
    server: &Server,
    slot: Slot,
    dir: &Path,
    found: &mut [(Item, String)],
    check_updates: bool,
) -> R<()> {
    let unknown: Vec<String> = found
        .iter()
        .filter(|(i, _)| i.project_id.is_empty())
        .map(|(i, _)| i.file.clone())
        .collect();
    let matched = identify(core, dir, unknown).await?;
    let mut ids: Vec<u64> = matched.values().map(|(p, _)| *p).collect();
    ids.sort_unstable();
    ids.dedup();
    let projects = projects(core, &ids).await?;
    for (item, _) in found {
        let Some((project, file)) = matched.get(&item.file) else {
            continue;
        };
        item.source = "curseforge";
        item.project_id = project.to_string();
        item.version_id = file["id"].as_u64().unwrap_or_default().to_string();
        item.version = text(&file["displayName"]);
        if let Some(p) = projects.iter().find(|p| p["id"] == *project) {
            item.title = text(&p["name"]);
            item.icon = text(&p["logo"]["thumbnailUrl"]);
            item.url = page(p);
        }
        if check_updates {
            if let Some(best) = best_file(core, server, slot, *project).await? {
                if best["id"] != file["id"] && text(&best["fileDate"]) > text(&file["fileDate"]) {
                    item.update = Some(Update {
                        version_id: best["id"].as_u64().unwrap_or_default().to_string(),
                        number: text(&best["displayName"]),
                    });
                }
            }
        }
    }
    Ok(())
}

/// A search result in the same shape the Modrinth results have.
fn hit(m: &Value) -> Value {
    json!({
        "project_id": m["id"].as_u64().unwrap_or_default().to_string(),
        "title": m["name"],
        "description": m["summary"],
        "author": m["authors"][0]["name"],
        "downloads": m["downloadCount"],
        "icon_url": m["logo"]["thumbnailUrl"],
        "url": page(m),
        "blocked": m["allowModDistribution"] == false,
    })
}

pub async fn search(
    core: &Core,
    server: &Server,
    slot: Slot,
    query: &str,
    sort: &str,
    offset: u32,
) -> R<Value> {
    let field = match sort {
        "updated" => 3,
        "downloads" => 6,
        "newest" => 11,
        _ => 2,
    };
    let mut params = vec![
        ("gameId", MINECRAFT.to_string()),
        ("classId", class(slot).to_string()),
        ("sortField", field.to_string()),
        ("sortOrder", "desc".to_string()),
        // the API refuses to page past 10,000 results
        ("index", offset.min(10_000 - PAGE).to_string()),
        ("pageSize", PAGE.to_string()),
    ];
    if !query.trim().is_empty() {
        params.push(("searchFilter", query.trim().to_string()));
    }
    if server.mc_version != "unknown" {
        params.push(("gameVersion", server.mc_version.clone()));
        // Quilt searches the much larger Fabric list, which it can also load
        if let Some(loader) = loader_types(server, slot).last() {
            params.push(("modLoaderType", loader.to_string()));
        }
    }
    let reply = get(core, "/v1/mods/search", &params).await?;
    let hits: Vec<Value> = reply["data"]
        .as_array()
        .into_iter()
        .flatten()
        .map(hit)
        .collect();
    let total = reply["pagination"]["totalCount"]
        .as_u64()
        .unwrap_or(hits.len() as u64);
    Ok(json!({ "hits": hits, "total_hits": total.min(10_000) }))
}

fn checksum(file: &Value) -> R<Checksum> {
    let of = |algo: u64| {
        file["hashes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|h| h["algo"] == algo)
            .and_then(|h| h["value"].as_str())
            .map(str::to_string)
    };
    of(1)
        .map(Checksum::Sha1)
        .or_else(|| of(2).map(Checksum::Md5))
        .ok_or_else(|| "CurseForge gave no checksum for that file".to_string())
}

/// Downloads one file into `dir` and returns its name.
async fn fetch(
    core: &Core,
    dir: &Path,
    slot: Slot,
    project: &Value,
    file: &Value,
    busy: &mut Busy,
) -> R<String> {
    let name = file["fileName"].as_str().ok_or("Missing file name")?;
    valid_file_name(name)?;
    if !name.to_lowercase().ends_with(slot.extension()) {
        return Err(format!("{name} is not a {} file", slot.extension()));
    }
    // authors can forbid third party downloads, in which case no link is given
    let Some(url) = file["downloadUrl"].as_str() else {
        return Err(format!(
            "The author of {} only allows downloads from CurseForge itself. Get it from {} and use Add file.",
            text(&project["name"]),
            page(project)
        ));
    };
    let label = format!("Downloading {name}");
    download::file(&core.http, url, &dir.join(name), checksum(file)?, |d, t| {
        busy.progress(&label, d, t)
    })
    .await?;
    Ok(name.to_string())
}

async fn one(core: &Core, project: u64) -> R<Value> {
    Ok(get(core, &format!("/v1/mods/{project}"), &[]).await?["data"].clone())
}

/// Installs a project and everything it requires. `present` are the files already in `dir`.
pub async fn install(
    core: &Core,
    server: &Server,
    slot: Slot,
    dir: &Path,
    present: Vec<String>,
    project: &str,
    busy: &mut Busy,
) -> R<Vec<String>> {
    let mut have: HashSet<u64> = identify(core, dir, present)
        .await?
        .values()
        .map(|(p, _)| *p)
        .collect();
    let mut queue = vec![number(project)?];
    let mut added = Vec::new();
    while let Some(id) = queue.pop() {
        if !have.insert(id) {
            continue;
        }
        let result = async {
            let info = one(core, id).await?;
            let file = best_file(core, server, slot, id).await?.ok_or_else(|| {
                format!(
                    "No version of {} supports {}",
                    text(&info["name"]),
                    server.mc_version
                )
            })?;
            let name = fetch(core, dir, slot, &info, &file, busy).await?;
            Ok::<_, String>((name, file))
        }
        .await;
        match result {
            Ok((name, file)) => {
                added.push(name);
                for dep in file["dependencies"].as_array().into_iter().flatten() {
                    // 3 marks a required dependency
                    if dep["relationType"] == 3 && added.len() <= 30 {
                        queue.extend(dep["modId"].as_u64());
                    }
                }
            }
            Err(e) if added.is_empty() => return Err(e),
            Err(e) => {
                return Err(format!(
                    "Installed {}, but a dependency is missing. {e}",
                    added.join(", ")
                ))
            }
        }
    }
    Ok(added)
}

/// What an install would add, so it can be shown first.
pub async fn plan(
    core: &Core,
    server: &Server,
    slot: Slot,
    dir: &Path,
    present: Vec<String>,
    project: &str,
) -> R<Plan> {
    let have: HashSet<u64> = identify(core, dir, present)
        .await?
        .values()
        .map(|(p, _)| *p)
        .collect();
    let top = number(project)?;
    let (mut required, mut optional, mut clashes) = (Vec::new(), Vec::new(), Vec::new());
    let mut queue = vec![top];
    while let Some(id) = queue.pop() {
        // a dependency with no build is reported properly by the install itself
        let Some(file) = best_file(core, server, slot, id).await? else {
            continue;
        };
        for dep in file["dependencies"].as_array().into_iter().flatten() {
            let Some(other) = dep["modId"].as_u64() else {
                continue;
            };
            // 2 is optional, 3 required and 5 incompatible
            match dep["relationType"].as_u64() {
                Some(3) if !have.contains(&other) && !required.contains(&other) => {
                    if required.len() < 30 {
                        required.push(other);
                        queue.push(other);
                    }
                }
                Some(2) if id == top && !have.contains(&other) => optional.push(other),
                Some(5) if have.contains(&other) => clashes.push(other),
                _ => {}
            }
        }
    }
    optional.retain(|p| !required.contains(p));
    let all: Vec<u64> = required
        .iter()
        .chain(&optional)
        .chain(&clashes)
        .copied()
        .collect();
    let known = projects(core, &all).await?;
    let title = |id: u64| {
        known
            .iter()
            .find(|p| p["id"] == id)
            .map(|p| text(&p["name"]))
    };
    let named = |ids: Vec<u64>| {
        ids.into_iter()
            .filter_map(|id| {
                Some(Needed {
                    project_id: id.to_string(),
                    title: title(id)?,
                })
            })
            .collect()
    };
    let clashes = clashes.into_iter().filter_map(title).collect();
    Ok(Plan {
        required: named(required),
        optional: named(optional),
        clashes,
    })
}

/// Downloads a specific file, used for updates.
pub async fn download_file(
    core: &Core,
    dir: &Path,
    slot: Slot,
    project: &str,
    file: &str,
    busy: &mut Busy,
) -> R<String> {
    let (project, file) = (number(project)?, number(file)?);
    let info = one(core, project).await?;
    let data = get(core, &format!("/v1/mods/{project}/files/{file}"), &[]).await?;
    fetch(core, dir, slot, &info, &data["data"], busy).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn murmur2_matches_the_reference_algorithm() {
        // values from Austin Appleby's MurmurHash2 with seed 0 and 1
        assert_eq!(murmur2(b"", 0), 0);
        assert_eq!(murmur2(b"", 1), 0x5bd1_5e36);
    }

    #[test]
    fn fingerprint_ignores_whitespace() {
        assert_eq!(fingerprint(b"ab c\r\n\td e"), fingerprint(b"abcde"));
        assert_ne!(fingerprint(b"abcde"), fingerprint(b"abcdf"));
    }

    #[test]
    fn picks_the_newest_release_for_the_version() {
        let f = |id: u32, release: u32, date: &str, mc: &str| json!({ "id": id, "releaseType": release, "fileDate": date, "gameVersions": [mc, "Fabric"], "fileName": "a.jar" });
        let files = vec![
            f(1, 1, "2026-01-01", "1.21.1"),
            f(2, 2, "2026-03-01", "1.21.1"),
            f(3, 1, "2026-02-01", "1.21.1"),
            f(4, 1, "2026-04-01", "1.20.1"),
        ];
        assert_eq!(pick(&files, "1.21.1", ".jar").unwrap()["id"], 3);
        assert_eq!(pick(&files[1..2], "1.21.1", ".jar").unwrap()["id"], 2);
        assert!(pick(&files, "1.19", ".jar").is_none());
    }

    #[test]
    fn only_links_to_curseforge() {
        let m = json!({ "links": { "websiteUrl": "https://evil.example/" } });
        assert_eq!(page(&m), "");
    }
}
