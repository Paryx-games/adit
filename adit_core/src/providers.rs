//! Version lists and server jar locations for each supported software.

use crate::config::Kind;
use crate::download::{self, Checksum};
use crate::util::R;
use serde::Serialize;
use serde_json::Value;

const MOJANG: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const FILL: &str = "https://fill.papermc.io/v3/projects/paper";
const PURPUR: &str = "https://api.purpurmc.org/v2/purpur";
const FABRIC: &str = "https://meta.fabricmc.net/v2/versions";
const QUILT: &str = "https://meta.quiltmc.org/v3/versions";
const FORGE_PROMOS: &str =
    "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEOFORGE_LIST: &str =
    "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";

#[derive(Serialize)]
pub struct Version {
    pub id: String,
    pub stable: bool,
}

pub struct Jar {
    pub url: String,
    pub sum: Checksum,
    pub build: String,
    pub java_major: u32,
    /// Set when the download is an installer to run in the server folder, with these arguments.
    pub installer: Option<Vec<String>>,
}

/// The Minecraft version a NeoForge version is made for: 21.1.x is 1.21.1, 26.2.0.x is 26.2.
pub fn neoforge_mc(version: &str) -> Option<String> {
    if version.contains('+') {
        return None;
    }
    let numbers = version.split('-').next()?;
    let p: Vec<u32> = numbers
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    match p[..] {
        [major @ 20..=25, minor, _] => Some(if minor == 0 {
            format!("1.{major}")
        } else {
            format!("1.{major}.{minor}")
        }),
        [year, drop, hotfix, _] if year >= 26 => Some(if hotfix == 0 {
            format!("{year}.{drop}")
        } else {
            format!("{year}.{drop}.{hotfix}")
        }),
        _ => None,
    }
}

async fn neoforge_builds(http: &reqwest::Client) -> R<Vec<String>> {
    let m: Value = download::json(http.get(NEOFORGE_LIST)).await?;
    Ok(list(&m["versions"])?
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect())
}

async fn forge_promos(http: &reqwest::Client) -> R<serde_json::Map<String, Value>> {
    let m: Value = download::json(http.get(FORGE_PROMOS)).await?;
    m["promos"]
        .as_object()
        .cloned()
        .ok_or_else(|| "Unexpected response from Forge".into())
}

async fn sha1_beside(http: &reqwest::Client, url: &str) -> R<Checksum> {
    let text = http
        .get(format!("{url}.sha1"))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Could not fetch the checksum: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Could not fetch the checksum: {e}"))?;
    Ok(Checksum::Sha1(text.trim().to_string()))
}

fn newest_first(ids: impl IntoIterator<Item = (String, bool)>) -> Vec<Version> {
    let mut out: Vec<Version> = ids
        .into_iter()
        .map(|(id, stable)| Version { id, stable })
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse((version_key(&v.id), v.stable)));
    out
}

fn text(v: &Value) -> R<String> {
    v.as_str()
        .map(str::to_string)
        .ok_or_else(|| "Unexpected response from the version service".into())
}

fn list(v: &Value) -> R<&Vec<Value>> {
    v.as_array()
        .ok_or_else(|| "Unexpected response from the version service".into())
}

/// Compares dotted versions numerically so 1.21.10 sorts after 1.21.9.
pub fn version_key(v: &str) -> Vec<u32> {
    v.split(['.', '-'])
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// Whether a loader or server build is later than another. A stable release beats its own betas.
pub fn build_newer(build: &str, than: &str) -> bool {
    fn key(v: &str) -> (Vec<u32>, bool, Vec<u32>) {
        match v.split_once('-') {
            Some((base, tag)) => (version_key(base), false, version_key(tag)),
            None => (version_key(v), true, Vec::new()),
        }
    }
    key(build) > key(than)
}

pub async fn versions(http: &reqwest::Client, kind: Kind) -> R<Vec<Version>> {
    match kind {
        Kind::Vanilla => {
            let m: Value = download::json(http.get(MOJANG)).await?;
            Ok(list(&m["versions"])?
                .iter()
                // releases before 1.2.5 have no server download
                .filter(|v| v["type"] == "release" || v["type"] == "snapshot")
                .filter(|v| v["releaseTime"].as_str().is_some_and(|t| t >= "2012-03-29"))
                .filter_map(|v| {
                    Some(Version {
                        id: v["id"].as_str()?.into(),
                        stable: v["type"] == "release",
                    })
                })
                .collect())
        }
        Kind::Paper => {
            let m: Value = download::json(http.get(FILL)).await?;
            let groups = m["versions"]
                .as_object()
                .ok_or("Unexpected response from PaperMC")?;
            let mut out: Vec<Version> = groups
                .values()
                .filter_map(Value::as_array)
                .flatten()
                .filter_map(Value::as_str)
                .map(|id| Version {
                    id: id.into(),
                    stable: !id.contains('-'),
                })
                .collect();
            out.sort_by_key(|v| std::cmp::Reverse((version_key(&v.id), v.stable)));
            Ok(out)
        }
        Kind::Purpur => {
            let m: Value = download::json(http.get(PURPUR)).await?;
            let mut out: Vec<Version> = list(&m["versions"])?
                .iter()
                .filter_map(Value::as_str)
                .map(|id| Version {
                    id: id.into(),
                    stable: true,
                })
                .collect();
            out.sort_by_key(|v| std::cmp::Reverse(version_key(&v.id)));
            Ok(out)
        }
        Kind::Fabric => {
            let m: Value = download::json(http.get(format!("{FABRIC}/game"))).await?;
            Ok(list(&m)?
                .iter()
                .filter_map(|v| {
                    Some(Version {
                        id: v["version"].as_str()?.into(),
                        stable: v["stable"].as_bool()?,
                    })
                })
                .collect())
        }
        Kind::Quilt => {
            let m: Value = download::json(http.get(format!("{QUILT}/game"))).await?;
            Ok(list(&m)?
                .iter()
                .filter_map(|v| {
                    Some(Version {
                        id: v["version"].as_str()?.into(),
                        stable: v["stable"].as_bool()?,
                    })
                })
                .collect())
        }
        Kind::Forge => {
            let promos = forge_promos(http).await?;
            let ids: std::collections::BTreeSet<&str> = promos
                .keys()
                .filter_map(|k| k.rsplit_once('-').map(|(mc, _)| mc))
                // the installers for older releases work differently
                .filter(|mc| !mc.contains('_') && version_key(mc) >= vec![1, 10])
                .collect();
            Ok(newest_first(
                ids.into_iter().map(|id| (id.to_string(), true)),
            ))
        }
        Kind::NeoForge => {
            let mut found = std::collections::BTreeMap::new();
            for build in neoforge_builds(http).await? {
                if let Some(mc) = neoforge_mc(&build) {
                    *found.entry(mc).or_insert(false) |= !build.contains('-');
                }
            }
            Ok(newest_first(found))
        }
        Kind::Custom => Ok(vec![]),
    }
}

async fn mojang_version(http: &reqwest::Client, id: &str) -> R<Value> {
    let m: Value = download::json(http.get(MOJANG)).await?;
    let url = list(&m["versions"])?
        .iter()
        .find(|v| v["id"] == id)
        .and_then(|v| v["url"].as_str())
        .ok_or_else(|| format!("Mojang has no version {id}"))?
        .to_string();
    download::json(http.get(url)).await
}

fn java_of(version: &Value) -> u32 {
    version["javaVersion"]["majorVersion"].as_u64().unwrap_or(8) as u32
}

/// `pinned` is a loader version to use instead of the newest, as a modpack asks for.
pub async fn jar(
    http: &reqwest::Client,
    kind: Kind,
    version: &str,
    pinned: Option<&str>,
) -> R<Jar> {
    if version.is_empty()
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c))
    {
        return Err("Invalid version".into());
    }
    // Paper pre-releases are not Mojang ids in every case, fall back to the release they lead to
    let mojang = match mojang_version(http, version).await {
        Ok(v) => v,
        Err(e) => match version.split_once('-') {
            Some((base, _)) => mojang_version(http, base).await?,
            None => return Err(e),
        },
    };
    let java_major = java_of(&mojang);
    match kind {
        Kind::Vanilla => {
            let s = &mojang["downloads"]["server"];
            if s.is_null() {
                return Err(format!("{version} has no server download"));
            }
            Ok(Jar {
                url: text(&s["url"])?,
                sum: Checksum::Sha1(text(&s["sha1"])?),
                build: String::new(),
                java_major,
                installer: None,
            })
        }
        Kind::Paper => {
            let builds: Value =
                download::json(http.get(format!("{FILL}/versions/{version}/builds"))).await?;
            let builds = list(&builds)?;
            // newest first, prefer a stable build
            let b = builds
                .iter()
                .find(|b| b["channel"] == "STABLE")
                .or_else(|| builds.first())
                .ok_or_else(|| format!("Paper has no build for {version} yet"))?;
            let d = &b["downloads"]["server:default"];
            Ok(Jar {
                url: text(&d["url"])?,
                sum: Checksum::Sha256(text(&d["checksums"]["sha256"])?),
                build: b["id"].to_string(),
                java_major,
                installer: None,
            })
        }
        Kind::Purpur => {
            let b: Value = download::json(http.get(format!("{PURPUR}/{version}/latest"))).await?;
            let build = text(&b["build"])?;
            Ok(Jar {
                url: format!("{PURPUR}/{version}/{build}/download"),
                sum: Checksum::Md5(text(&b["md5"])?),
                build,
                java_major,
                installer: None,
            })
        }
        Kind::Fabric => {
            let loaders: Value =
                download::json(http.get(format!("{FABRIC}/loader/{version}"))).await?;
            let loaders = list(&loaders)?;
            let loader = loaders
                .iter()
                .find(|l| l["loader"]["stable"] == true)
                .or_else(|| loaders.first())
                .ok_or_else(|| format!("Fabric does not support {version}"))?;
            let loader = match pinned {
                Some(p) => p.to_string(),
                None => text(&loader["loader"]["version"])?,
            };
            let installers: Value = download::json(http.get(format!("{FABRIC}/installer"))).await?;
            let installer = list(&installers)?
                .iter()
                .find(|i| i["stable"] == true)
                .ok_or("Fabric has no stable installer")?;
            let installer = text(&installer["version"])?;
            Ok(Jar {
                url: format!("{FABRIC}/loader/{version}/{loader}/{installer}/server/jar"),
                sum: Checksum::None,
                build: loader,
                java_major,
                installer: None,
            })
        }
        Kind::Quilt => {
            let supported: Value =
                download::json(http.get(format!("{QUILT}/loader/{version}"))).await?;
            if list(&supported)?.is_empty() {
                return Err(format!("Quilt does not support {version}"));
            }
            let loaders: Value = download::json(http.get(format!("{QUILT}/loader"))).await?;
            let newest = list(&loaders)?
                .iter()
                .filter_map(|l| l["version"].as_str())
                .filter(|v| !v.contains('-'))
                .max_by_key(|v| version_key(v));
            let loader = pinned
                .or(newest)
                .ok_or("Quilt has no stable loader")?
                .to_string();
            let installers: Value = download::json(http.get(format!("{QUILT}/installer"))).await?;
            let installer = list(&installers)?.first().ok_or("Quilt has no installer")?;
            Ok(Jar {
                url: text(&installer["url"])?,
                sum: Checksum::Sha256(text(&installer["hashes"]["sha256"])?),
                java_major,
                installer: Some(vec![
                    "install".into(),
                    "server".into(),
                    version.into(),
                    loader.clone(),
                    "--download-server".into(),
                    "--install-dir=.".into(),
                ]),
                build: loader,
            })
        }
        Kind::Forge => {
            let build = match pinned {
                Some(p) => p.to_string(),
                None => {
                    let promos = forge_promos(http).await?;
                    ["recommended", "latest"]
                        .iter()
                        .find_map(|c| promos.get(&format!("{version}-{c}")))
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("Forge has no build for {version}"))?
                        .to_string()
                }
            };
            // 1.10 repeats the game version in its file names
            let full = if version_key(version) < vec![1, 11] {
                format!("{version}-{build}-{version}")
            } else {
                format!("{version}-{build}")
            };
            let url = format!("{FORGE_MAVEN}/{full}/forge-{full}-installer.jar");
            Ok(Jar {
                sum: sha1_beside(http, &url).await?,
                url,
                build,
                java_major,
                installer: Some(vec!["--installServer".into()]),
            })
        }
        Kind::NeoForge => {
            let build = match pinned {
                Some(p) => p.to_string(),
                None => {
                    let builds = neoforge_builds(http).await?;
                    let matching = || {
                        builds
                            .iter()
                            .filter(|b| neoforge_mc(b).as_deref() == Some(version))
                    };
                    matching()
                        .filter(|b| !b.contains('-'))
                        .max_by_key(|b| version_key(b))
                        .or_else(|| matching().next_back())
                        .ok_or_else(|| format!("NeoForge has no build for {version}"))?
                        .clone()
                }
            };
            let url = format!("{NEOFORGE_MAVEN}/{build}/neoforge-{build}-installer.jar");
            Ok(Jar {
                sum: sha1_beside(http, &url).await?,
                url,
                build,
                java_major,
                installer: Some(vec!["--installServer".into()]),
            })
        }
        Kind::Custom => Err("Custom servers are updated by hand".into()),
    }
}

/// The official client download for a version, with its checksum.
pub async fn client_jar(http: &reqwest::Client, version: &str) -> R<(String, String)> {
    let v = mojang_version(http, version).await?;
    let c = &v["downloads"]["client"];
    Ok((text(&c["url"])?, text(&c["sha1"])?))
}

pub async fn latest_release(http: &reqwest::Client) -> R<String> {
    let m: Value = download::json(http.get(MOJANG)).await?;
    text(&m["latest"]["release"])
}

pub async fn java_for(http: &reqwest::Client, version: &str) -> R<u32> {
    Ok(java_of(&mojang_version(http, version).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_later_builds_are_newer() {
        assert!(build_newer("130", "99"));
        assert!(build_newer("0.17.10", "0.17.9"));
        assert!(build_newer("21.1.5", "21.1.5-beta"));
        assert!(build_newer("21.1.5-beta.2", "21.1.5-beta.1"));
        assert!(!build_newer("99", "99"));
        assert!(!build_newer("47.2.0", "47.3.1"));
        assert!(!build_newer("21.1.5-beta", "21.1.5"));
    }

    #[test]
    fn versions_sort_numerically() {
        assert!(version_key("1.21.10") > version_key("1.21.9"));
        assert!(version_key("26.1") > version_key("1.21.11"));
    }

    #[test]
    fn neoforge_versions_name_their_game_version() {
        for (build, mc) in [
            ("21.1.200", "1.21.1"),
            ("21.0.167", "1.21"),
            ("20.4.80-beta", "1.20.4"),
            ("26.2.0.14-beta", "26.2"),
            ("26.1.2.3", "26.1.2"),
        ] {
            assert_eq!(neoforge_mc(build).as_deref(), Some(mc), "{build}");
        }
        assert_eq!(neoforge_mc("0.25w14craftmine.3-beta"), None);
        assert_eq!(neoforge_mc("26.1.0.0-alpha.1+snapshot-1"), None);
    }
}
