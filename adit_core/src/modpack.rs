//! Servers made from a Modrinth modpack (`.mrpack`), from the site or from a file.

use crate::config::{Kind, Server};
use crate::core::{Busy, Core};
use crate::download::{self, Checksum};
use crate::manage::{self, NewServer};
use crate::util::{new_id, safe_join, Ctx, R};
use crate::{api, props};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The pack waiting in a server folder until its install has finished.
pub const PACK: &str = "adit-pack.mrpack";
const INDEX: &str = "modrinth.index.json";
const API: &str = "https://api.modrinth.com/v2";
/// The only places the format lets a pack download from.
const HOSTS: [&str; 4] = [
    "cdn.modrinth.com",
    "github.com",
    "raw.githubusercontent.com",
    "gitlab.com",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    format_version: u32,
    game: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    files: Vec<PackFile>,
    dependencies: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct PackFile {
    path: String,
    hashes: BTreeMap<String, String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    downloads: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub name: String,
    pub memory_mb: u32,
    pub accept_eula: bool,
    /// A Modrinth modpack, or empty when `path` names a file.
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub path: String,
}

fn open(path: &Path) -> R<zip::ZipArchive<std::io::BufReader<std::fs::File>>> {
    let file = std::fs::File::open(path).ctx("Could not open the modpack")?;
    zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|_| "That file is not a modpack".to_string())
}

fn read(path: &Path) -> R<Index> {
    let mut text = String::new();
    open(path)?
        .by_name(INDEX)
        .map_err(|_| "That file is not a Modrinth modpack".to_string())?
        .take(16 << 20)
        .read_to_string(&mut text)
        .ctx("Could not read the modpack")?;
    let index: Index = serde_json::from_str(&text).ctx("The modpack list is damaged")?;
    if index.format_version != 1 || index.game != "minecraft" {
        return Err("That modpack uses a format Adit does not know".into());
    }
    Ok(index)
}

/// The server software a pack is built for, and the exact loader version it names.
fn software(index: &Index) -> R<(Kind, String, Option<String>)> {
    let mc = index
        .dependencies
        .get("minecraft")
        .ok_or("The modpack does not say which Minecraft version it is for")?;
    for (key, kind) in [
        ("fabric-loader", Kind::Fabric),
        ("quilt-loader", Kind::Quilt),
        ("neoforge", Kind::NeoForge),
        ("forge", Kind::Forge),
    ] {
        if let Some(loader) = index.dependencies.get(key) {
            return Ok((kind, mc.clone(), Some(loader.clone())));
        }
    }
    Ok((Kind::Vanilla, mc.clone(), None))
}

/// The loader version the waiting pack asks for, if a pack is waiting.
pub fn loader(dir: &Path) -> Option<String> {
    let path = dir.join(PACK);
    if !path.is_file() {
        return None;
    }
    let loader = software(&read(&path).ok()?).ok()?.2?;
    // it becomes part of a download address
    loader
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "._+-".contains(c))
        .then_some(loader)
}

/// The software a pack file on disk is for.
#[cfg(test)]
pub fn describe(path: &Path) -> R<(Kind, String, Option<String>)> {
    software(&read(path)?)
}

pub fn allowed(url: &str) -> bool {
    url.strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .is_some_and(|host| HOSTS.contains(&host))
}

/// More than any real pack brings in its own files, so a pack built to fill the disk stops here.
const MAX_OVERRIDES: u64 = 8 << 30;

/// Copies the pack's own files into the server, with the server only ones last so they win.
fn extract(pack: &Path, dir: &Path) -> R<()> {
    extract_within(pack, dir, MAX_OVERRIDES)
}

fn extract_within(pack: &Path, dir: &Path, limit: u64) -> R<()> {
    let mut zip = open(pack)?;
    let mut left = limit;
    for folder in ["overrides/", "server-overrides/"] {
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).ctx("Could not read the modpack")?;
            let name = entry.name().ctx("Could not read the modpack")?.into_owned();
            let Some(rest) = name.strip_prefix(folder) else {
                continue;
            };
            if rest.is_empty() || entry.is_dir() {
                continue;
            }
            let target = safe_join(dir, rest)?;
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).ctx("Could not create a folder")?;
            }
            let mut out = std::fs::File::create(&target).ctx("Could not write a file")?;
            // sizes in the archive can lie, so what actually comes out is counted
            let written = std::io::copy(&mut (&mut entry).take(left + 1), &mut out)
                .ctx("Could not write a file")?;
            if written > left {
                drop(out);
                let _ = std::fs::remove_file(&target);
                return Err("The modpack unpacks to more than Adit allows".into());
            }
            left -= written;
        }
    }
    Ok(())
}

/// Fills a new server with the pack waiting in its folder.
pub async fn apply(core: &Arc<Core>, server: &Server, busy: &mut Busy) -> R<()> {
    let pack = server.dir.join(PACK);
    let index = read(&pack)?;
    let wanted: Vec<&PackFile> = index
        .files
        .iter()
        .filter(|f| f.env.get("server").is_none_or(|s| s != "unsupported"))
        .collect();
    core.log(
        &server.id,
        "you",
        format!("Adding {} ({} files)", index.name, wanted.len()),
    );
    for (n, file) in wanted.iter().enumerate() {
        let target = safe_join(&server.dir, &file.path)?;
        let url = file
            .downloads
            .iter()
            .find(|u| allowed(u))
            .ok_or_else(|| format!("{} has no download Adit trusts", file.path))?;
        let sum = file
            .hashes
            .get("sha512")
            .ok_or_else(|| format!("{} has no checksum", file.path))?;
        let label = format!("Downloading modpack file {} of {}", n + 1, wanted.len());
        busy.step(&label);
        download::file(
            &core.http,
            url,
            &target,
            Checksum::Sha512(sum.clone()),
            |done, total| busy.progress(&label, done, total),
        )
        .await?;
    }
    busy.step("Adding the modpack's settings");
    // the pack may bring its own properties, but the port and EULA stay as chosen here
    let ours = props::read(&server.dir);
    let (from, to) = (pack.clone(), server.dir.clone());
    tokio::task::spawn_blocking(move || extract(&from, &to))
        .await
        .ctx("Could not unpack the modpack")??;
    let keep: BTreeMap<String, String> = ours
        .into_iter()
        .filter(|(k, _)| k == "server-port" || k == "query.port")
        .collect();
    props::update(&server.dir, &keep)?;
    props::write_eula(&server.dir)?;
    std::fs::remove_file(&pack).ctx("Could not tidy up the modpack")?;
    Ok(())
}

pub async fn search(core: &Core, query: &str, offset: u32) -> R<Value> {
    let facets = json!([["project_type:modpack"], ["server_side!=unsupported"]]);
    download::json(core.http.get(format!("{API}/search")).query(&[
        ("query", query.to_string()),
        ("facets", facets.to_string()),
        ("index", "relevance".to_string()),
        ("offset", offset.to_string()),
        ("limit", "20".to_string()),
    ]))
    .await
}

/// Gets the newest release of a modpack project into `to`.
async fn fetch(core: &Core, project: &str, to: &Path) -> R<()> {
    if project.is_empty() || !project.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("Invalid Modrinth id".into());
    }
    let versions: Vec<Value> =
        download::json(core.http.get(format!("{API}/project/{project}/version"))).await?;
    let version = versions
        .iter()
        .find(|v| v["version_type"] == "release")
        .or_else(|| versions.first())
        .ok_or("That modpack has no versions")?;
    let file = version["files"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| {
            f["filename"]
                .as_str()
                .is_some_and(|n| n.ends_with(".mrpack"))
        })
        .ok_or("That version has no modpack file")?;
    let url = file["url"].as_str().ok_or("Missing download link")?;
    let sum = file["hashes"]["sha512"]
        .as_str()
        .ok_or("Missing checksum")?;
    download::file(&core.http, url, to, Checksum::Sha512(sum.into()), |_, _| {}).await
}

pub async fn create(core: &Arc<Core>, request: Request) -> R<String> {
    let downloaded =
        (!request.project.is_empty()).then(|| core.root.join(format!("pack-{}.mrpack", new_id())));
    if let Some(to) = &downloaded {
        fetch(core, &request.project, to).await?;
    }
    let pack = downloaded
        .clone()
        .unwrap_or_else(|| PathBuf::from(&request.path));
    let result = from_file(core, &request, &pack).await;
    if let Some(temporary) = downloaded {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

async fn from_file(core: &Arc<Core>, request: &Request, pack: &Path) -> R<String> {
    let (kind, mc_version, _) = software(&read(pack)?)?;
    let new = NewServer {
        name: request.name.clone(),
        kind,
        mc_version,
        memory_mb: request.memory_mb,
        port: api::suggest_port(core)?,
        icon: "stone".into(),
        motd: String::new(),
        max_players: 20,
        online_mode: true,
        gamemode: String::new(),
        difficulty: String::new(),
        seed: String::new(),
        level_type: String::new(),
        accept_eula: request.accept_eula,
        // modded servers kick players for flying with mod items otherwise
        properties: BTreeMap::from([("allow-flight".to_string(), "true".to_string())]),
        jvm_args: String::new(),
        folder: String::new(),
    };
    manage::create_with(core, new, Some(pack)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pack(path: &Path, entries: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for (name, text) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    const LIST: &str = r#"{"formatVersion":1,"game":"minecraft","name":"P","files":[],
        "dependencies":{"minecraft":"1.21.1","fabric-loader":"0.16.0"}}"#;

    #[test]
    fn software_and_overrides() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("p.mrpack");
        pack(
            &file,
            &[
                (INDEX, LIST),
                ("server-overrides/config/a.txt", "server"),
                ("overrides/config/a.txt", "both"),
                ("client-overrides/options.txt", "client"),
            ],
        );
        let (kind, mc, loader) = software(&read(&file).unwrap()).unwrap();
        assert_eq!(
            (kind, mc.as_str(), loader.as_deref()),
            (Kind::Fabric, "1.21.1", Some("0.16.0"))
        );
        let out = tmp.path().join("out");
        std::fs::create_dir(&out).unwrap();
        extract(&file, &out).unwrap();
        assert_eq!(
            std::fs::read_to_string(out.join("config/a.txt")).unwrap(),
            "server"
        );
        assert!(!out.join("options.txt").exists());
    }

    #[test]
    fn a_pack_that_unpacks_too_large_is_stopped() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("p.mrpack");
        let big = "x".repeat(4096);
        pack(&file, &[(INDEX, LIST), ("overrides/big.txt", big.as_str())]);
        let out = tmp.path().join("out");
        std::fs::create_dir(&out).unwrap();
        assert!(extract_within(&file, &out, 1024).is_err());
        assert!(!out.join("big.txt").exists());
        extract_within(&file, &out, 4096).unwrap();
        assert_eq!(std::fs::read(out.join("big.txt")).unwrap().len(), 4096);
    }

    #[test]
    fn nothing_escapes_the_folder_or_comes_from_elsewhere() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("p.mrpack");
        pack(&file, &[(INDEX, LIST), ("overrides/../outside.txt", "x")]);
        let out = tmp.path().join("out");
        std::fs::create_dir(&out).unwrap();
        assert!(extract(&file, &out).is_err());
        assert!(!tmp.path().join("outside.txt").exists());

        assert!(allowed("https://cdn.modrinth.com/data/x.jar"));
        assert!(!allowed("https://cdn.modrinth.com.evil.example/x.jar"));
        assert!(!allowed("http://github.com/x.jar"));
    }
}
