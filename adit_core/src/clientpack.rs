//! The mods players need to join, packed up to be shared: a Modrinth `.mrpack` or a plain zip.

use crate::config::{Kind, Server};
use crate::content::{self, Item, Slot};
use crate::core::Core;
use crate::download::{self, Checksum};
use crate::util::{new_id, valid_file_name, Ctx, R};
use crate::{modpack, providers};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub mc_version: String,
    pub loader: &'static str,
    pub mods: Vec<Mod>,
    /// Installed mods that only a server uses.
    pub server_only: Vec<String>,
    /// Things a mod needs that have no build to include.
    pub unavailable: Vec<String>,
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Mod {
    pub title: String,
    pub version: String,
    pub icon: String,
    /// Needed by another mod and not installed on the server.
    pub extra: bool,
    #[serde(skip)]
    source: Source,
}

#[derive(Default, Clone)]
enum Source {
    /// A file in the server's mods folder, with what Modrinth knows about it.
    Installed {
        file: String,
        version_id: String,
        server_side: String,
    },
    /// A build to fetch from Modrinth.
    Remote(Download),
    #[default]
    Nothing,
}

#[derive(Clone, Default)]
struct Download {
    file: String,
    url: String,
    sha1: String,
    sha512: String,
    size: u64,
    server_side: String,
}

/// The installed mods a player runs too, and the ones only the server does.
fn split(items: &[Item]) -> (Vec<&Item>, Vec<&Item>) {
    items
        .iter()
        .filter(|i| i.enabled)
        .partition(|i| i.client_side != "unsupported")
}

/// The file of a Modrinth version that matches `sha1`, or its main file.
fn file_of(version: &Value, sha1: Option<&str>, server_side: &str) -> Option<Download> {
    let files = version["files"].as_array()?;
    let file = match sha1 {
        Some(sum) => files.iter().find(|f| f["hashes"]["sha1"] == sum)?,
        None => files
            .iter()
            .find(|f| f["primary"] == true)
            .or_else(|| files.first())?,
    };
    let text = |v: &Value| v.as_str().map(str::to_string);
    let name = text(&file["filename"])?;
    if valid_file_name(&name).is_err() || !name.to_ascii_lowercase().ends_with(".jar") {
        return None;
    }
    Some(Download {
        file: name,
        url: text(&file["url"])?,
        sha1: text(&file["hashes"]["sha1"])?,
        sha512: text(&file["hashes"]["sha512"])?,
        size: file["size"].as_u64()?,
        server_side: server_side.to_string(),
    })
}

fn loader_name(kind: Kind) -> R<(&'static str, &'static str)> {
    match kind {
        Kind::Fabric => Ok(("Fabric", "fabric-loader")),
        Kind::Quilt => Ok(("Quilt", "quilt-loader")),
        Kind::Forge => Ok(("Forge", "forge")),
        Kind::NeoForge => Ok(("NeoForge", "neoforge")),
        _ => Err("Only a modded server has mods to share".into()),
    }
}

fn server_for(core: &Core, id: &str) -> R<Server> {
    let server = core.server(id)?;
    loader_name(server.kind)?;
    if server.unmanaged() {
        return Err("Adit does not look after this server's mods".into());
    }
    Ok(server)
}

pub async fn plan(core: &Core, id: &str) -> R<Plan> {
    let server = server_for(core, id)?;
    let listing = content::list(core, id, false).await?;
    if !listing.online && !listing.items.is_empty() {
        // without it there is no telling which mods only a server uses
        return Err("Modrinth is unreachable. Try again in a moment.".into());
    }
    let (wanted, server_only) = split(&listing.items);
    let mut mods: Vec<Mod> = wanted
        .iter()
        .map(|i| Mod {
            title: i.title.clone(),
            version: i.version.clone(),
            icon: i.icon.clone(),
            extra: false,
            source: Source::Installed {
                file: i.file.clone(),
                version_id: i.version_id.clone(),
                server_side: i.server_side.clone(),
            },
        })
        .collect();

    // what those mods need and the server does not have
    let mut seen: Vec<String> = wanted
        .iter()
        .map(|i| i.project_id.clone())
        .filter(|p| !p.is_empty())
        .collect();
    let mut queue: Vec<String> = wanted.iter().flat_map(|i| i.requires.clone()).collect();
    let mut unavailable = Vec::new();
    while let Some(project) = queue.pop() {
        if seen.contains(&project) || seen.len() >= 500 {
            continue;
        }
        seen.push(project.clone());
        let found = content::projects(core, std::slice::from_ref(&project)).await?;
        let Some(info) = found.first() else {
            continue;
        };
        let title = info["title"].as_str().unwrap_or(&project).to_string();
        let same = |t: &str| t.eq_ignore_ascii_case(&title);
        // already there from another site, or something only a server would use
        if info["client_side"] == "unsupported" || wanted.iter().any(|i| same(&i.title)) {
            continue;
        }
        let side = info["server_side"].as_str().unwrap_or_default();
        let version = content::best_version(core, &server, Slot::Mods, &project)
            .await
            .ok();
        let build = version
            .as_ref()
            .and_then(|v| Some((v, file_of(v, None, side)?)));
        let Some((version, download)) = build else {
            unavailable.push(title);
            continue;
        };
        queue.extend(content::related(version, "required"));
        mods.push(Mod {
            title,
            version: version["version_number"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            icon: info["icon_url"].as_str().unwrap_or_default().to_string(),
            extra: true,
            source: Source::Remote(download),
        });
    }
    mods.sort_by_key(|m| m.title.to_lowercase());
    Ok(Plan {
        mc_version: server.mc_version.clone(),
        loader: loader_name(server.kind)?.0,
        mods,
        server_only: server_only.iter().map(|i| i.title.clone()).collect(),
        unavailable,
    })
}

/// What goes into the zip: either bytes of a file here, or a line in the pack's download list.
struct Packed {
    local: Vec<(String, PathBuf)>,
    listed: Vec<Download>,
}

fn env(server_side: &str) -> Value {
    let server = match server_side {
        "required" | "optional" | "unsupported" => server_side,
        _ => "optional",
    };
    json!({ "client": "required", "server": server })
}

fn index(name: &str, mc: &str, loader: (&str, &str), listed: &[Download]) -> Value {
    json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0.0",
        "name": name,
        "files": listed.iter().map(|d| json!({
            "path": format!("mods/{}", d.file),
            "hashes": { "sha1": d.sha1, "sha512": d.sha512 },
            "env": env(&d.server_side),
            "downloads": [d.url],
            "fileSize": d.size,
        })).collect::<Vec<_>>(),
        "dependencies": { "minecraft": mc, loader.1: loader.0 },
    })
}

/// Writes the archive beside `out` and moves it into place once it is complete.
fn write(out: &Path, index: Option<&Value>, folder: &str, local: &[(String, PathBuf)]) -> R<()> {
    let part = out.with_extension("adit-part");
    let result = (|| {
        let file = std::fs::File::create(&part).ctx("Could not create the file")?;
        let mut zip = zip::ZipWriter::new(file);
        // jars are zips already, so squeezing them again only costs time
        let stored =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        if let Some(index) = index {
            zip.start_file("modrinth.index.json", SimpleFileOptions::default())
                .ctx("Could not write the file")?;
            zip.write_all(index.to_string().as_bytes())
                .ctx("Could not write the file")?;
        }
        for (name, path) in local {
            zip.start_file(format!("{folder}{name}"), stored)
                .ctx("Could not write the file")?;
            let mut from = std::fs::File::open(path).ctx(&format!("Could not read {name}"))?;
            std::io::copy(&mut from, &mut zip).ctx(&format!("Could not add {name}"))?;
        }
        zip.finish().ctx("Could not finish the file")?;
        std::fs::rename(&part, out).ctx("Could not save the file")
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Saves the pack to `to`, a path the person picked. Gives the number of mods in it.
pub async fn export(core: &Core, id: &str, format: &str, to: &str) -> R<usize> {
    let mrpack = match format {
        "mrpack" => true,
        "zip" => false,
        _ => return Err("Pick .mrpack or .zip".into()),
    };
    let out = PathBuf::from(to);
    let fits = out
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(format));
    if !out.is_absolute() || !fits {
        return Err(format!("Save it as a .{format} file"));
    }
    let server = server_for(core, id)?;
    let plan = plan(core, id).await?;
    if plan.mods.is_empty() {
        return Err("There are no mods for players to install".into());
    }
    let mods_dir = Slot::Mods.dir(&server)?;
    let count = plan.mods.len();

    // the versions behind the installed files, for their download addresses
    let ids: Vec<String> = plan
        .mods
        .iter()
        .filter_map(|m| match &m.source {
            Source::Installed { version_id, .. } if mrpack && !version_id.is_empty() => {
                Some(version_id.clone())
            }
            _ => None,
        })
        .collect();
    let versions = content::versions(core, &ids).await?;

    let temp = core.root.join("tmp").join(new_id());
    let result = async {
        let mut packed = Packed {
            local: Vec::new(),
            listed: Vec::new(),
        };
        for m in &plan.mods {
            match &m.source {
                Source::Installed {
                    file,
                    version_id,
                    server_side,
                } => {
                    let path = mods_dir.join(file);
                    let known = versions.iter().find(|v| v["id"] == version_id.as_str());
                    let listed = match known {
                        Some(v) => {
                            let sum = download::sha1_file(&path)
                                .ctx(&format!("Could not read {file}"))?
                                .0;
                            file_of(v, Some(&sum), server_side)
                        }
                        None => None,
                    };
                    match listed.filter(|d| modpack::allowed(&d.url)) {
                        Some(d) => packed.listed.push(d),
                        None => packed.local.push((file.clone(), path)),
                    }
                }
                Source::Remote(d) if mrpack && modpack::allowed(&d.url) => {
                    packed.listed.push(d.clone())
                }
                Source::Remote(d) => {
                    let path = temp.join(&d.file);
                    download::file(
                        &core.http,
                        &d.url,
                        &path,
                        Checksum::Sha512(d.sha512.clone()),
                        |_, _| {},
                    )
                    .await?;
                    packed.local.push((d.file.clone(), path));
                }
                Source::Nothing => {}
            }
        }
        let index = if mrpack {
            let (_, key) = loader_name(server.kind)?;
            let build = match server.build.as_str() {
                // an imported server does not say which loader it has, so the usual one is named
                "" => {
                    providers::jar(&core.http, server.kind, &server.mc_version, None)
                        .await?
                        .build
                }
                b => b.to_string(),
            };
            Some(index(
                &server.name,
                &server.mc_version,
                (&build, key),
                &packed.listed,
            ))
        } else {
            None
        };
        let folder = if mrpack { "overrides/mods/" } else { "mods/" };
        let (out, local) = (out.clone(), packed.local);
        tokio::task::spawn_blocking(move || write(&out, index.as_ref(), folder, &local))
            .await
            .ctx("The export failed")?
    }
    .await;
    let _ = std::fs::remove_dir_all(&temp);
    result.map(|()| count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, client_side: &str, enabled: bool) -> Item {
        Item {
            title: title.into(),
            client_side: client_side.into(),
            enabled,
            ..Default::default()
        }
    }

    #[test]
    fn players_get_the_enabled_mods_that_run_on_their_side() {
        let items = [
            item("Both", "required", true),
            item("Unknown jar", "", true),
            item("Server tool", "unsupported", true),
            item("Turned off", "required", false),
        ];
        let (wanted, server_only) = split(&items);
        let names = |l: Vec<&Item>| l.iter().map(|i| i.title.clone()).collect::<Vec<_>>();
        assert_eq!(names(wanted), ["Both", "Unknown jar"]);
        assert_eq!(names(server_only), ["Server tool"]);
    }

    #[test]
    fn the_pack_written_is_one_adit_can_read_back() {
        let tmp = tempfile::tempdir().unwrap();
        let jar = tmp.path().join("own.jar");
        std::fs::write(&jar, "made up").unwrap();
        let version = json!({ "files": [{
            "primary": true,
            "filename": "sodium.jar",
            "url": "https://cdn.modrinth.com/data/x/sodium.jar",
            "size": 12,
            "hashes": { "sha1": "aa", "sha512": "bb" },
        }]});
        let listed = [file_of(&version, None, "unknown").unwrap()];
        let index = index("Friends", "1.21.1", ("0.16.9", "fabric-loader"), &listed);
        assert_eq!(index["files"][0]["env"]["server"], "optional");

        let out = tmp.path().join("pack.mrpack");
        write(
            &out,
            Some(&index),
            "overrides/mods/",
            &[("own.jar".into(), jar)],
        )
        .unwrap();
        let (kind, mc, loader) = modpack::describe(&out).unwrap();
        assert_eq!(
            (kind, mc.as_str(), loader.as_deref()),
            (Kind::Fabric, "1.21.1", Some("0.16.9"))
        );
        let mut zip = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        assert!(zip.by_name("overrides/mods/own.jar").is_ok());
    }

    #[test]
    fn a_file_name_that_would_leave_the_mods_folder_is_refused() {
        let version = json!({ "files": [{
            "filename": "../evil.jar",
            "url": "https://cdn.modrinth.com/x",
            "size": 1,
            "hashes": { "sha1": "aa", "sha512": "bb" },
        }]});
        assert!(file_of(&version, None, "").is_none());
    }
}
