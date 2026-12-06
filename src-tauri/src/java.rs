//! Finding installed Java runtimes and downloading Temurin when none fits.

use crate::download::{self, Checksum};
use crate::util::{no_window, Ctx, R};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Serialize)]
pub struct Runtime {
    pub path: String,
    pub major: u32,
    pub version: String,
    /// Downloaded by the panel.
    pub managed: bool,
}

const EXE: &str = if cfg!(windows) { "java.exe" } else { "java" };

pub fn parse_version(output: &str) -> Option<(u32, String)> {
    let v = output.split('"').nth(1)?;
    let mut parts = v.split(['.', '_', '+', '-']);
    let first: u32 = parts.next()?.parse().ok()?;
    // Java 8 and older report themselves as 1.x
    let major = if first == 1 {
        parts.next()?.parse().ok()?
    } else {
        first
    };
    Some((major, v.to_string()))
}

pub fn probe(path: &Path) -> Option<(u32, String)> {
    let out = no_window(Command::new(path).arg("-version"))
        .output()
        .ok()?;
    parse_version(&String::from_utf8_lossy(&out.stderr))
}

fn candidates(managed: &Path) -> BTreeSet<PathBuf> {
    let mut homes = Vec::new();
    if let Some(h) = std::env::var_os("JAVA_HOME") {
        homes.push(PathBuf::from(h));
    }
    let mut roots: Vec<PathBuf> = vec![managed.to_path_buf()];
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = std::env::var_os(var) {
            for vendor in [
                "Eclipse Adoptium",
                "Java",
                "Microsoft",
                "Zulu",
                "Amazon Corretto",
                "BellSoft",
                "Semeru",
            ] {
                roots.push(Path::new(&pf).join(vendor));
            }
        }
    }
    roots.push("/usr/lib/jvm".into());
    for root in roots {
        if let Ok(entries) = std::fs::read_dir(root) {
            homes.extend(entries.flatten().map(|e| e.path()));
        }
    }
    let mut out: BTreeSet<PathBuf> = homes.into_iter().map(|h| h.join("bin").join(EXE)).collect();
    if let Some(path) = std::env::var_os("PATH") {
        out.extend(std::env::split_paths(&path).map(|p| p.join(EXE)));
    }
    out.retain(|p| p.is_file());
    out
}

pub fn detect(managed: &Path) -> Vec<Runtime> {
    let mut seen = BTreeSet::new();
    let mut out: Vec<Runtime> = candidates(managed)
        .into_iter()
        .filter(|p| seen.insert(p.canonicalize().unwrap_or_else(|_| p.clone())))
        .filter_map(|p| {
            let (major, version) = probe(&p)?;
            Some(Runtime {
                managed: p.starts_with(managed),
                path: p.to_string_lossy().into_owned(),
                major,
                version,
            })
        })
        .collect();
    out.sort_by(|a, b| b.major.cmp(&a.major).then(a.path.cmp(&b.path)));
    out
}

/// Picks the closest runtime that can run a server needing `major`.
pub fn pick(runtimes: &[Runtime], major: u32) -> Option<&Runtime> {
    runtimes.iter().find(|r| r.major == major).or_else(|| {
        // old servers break on new Java, so only modern requirements accept something newer
        if major < 17 {
            return None;
        }
        runtimes
            .iter()
            .filter(|r| r.major > major)
            .min_by_key(|r| r.major)
    })
}

/// Downloads a Temurin runtime into `managed` and returns its java executable.
pub async fn install(
    http: &reqwest::Client,
    managed: &Path,
    major: u32,
    progress: impl FnMut(u64, Option<u64>),
) -> R<PathBuf> {
    // Adoptium skips some short lived releases, 16 servers run on 17
    let major = if major == 16 { 17 } else { major };
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x64"
    };
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "mac"
    } else {
        "linux"
    };
    if os != "windows" {
        return Err(format!("Install Java {major} with your package manager"));
    }
    let mut asset = Value::Null;
    for image in ["jre", "jdk"] {
        let url = format!(
            "https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture={arch}&image_type={image}&os={os}"
        );
        let v: Value = download::json(http.get(url)).await?;
        if let Some(first) = v.as_array().and_then(|a| a.first()) {
            asset = first.clone();
            break;
        }
    }
    let pkg = &asset["binary"]["package"];
    let (Some(link), Some(sum)) = (pkg["link"].as_str(), pkg["checksum"].as_str()) else {
        return Err(format!("No Temurin download for Java {major}"));
    };
    std::fs::create_dir_all(managed).ctx("Could not create Java folder")?;
    let archive = managed.join(format!("temurin-{major}.zip"));
    download::file(http, link, &archive, Checksum::Sha256(sum.into()), progress).await?;
    let target = managed.join(format!("temurin-{major}"));
    let (a, t) = (archive.clone(), target.clone());
    tokio::task::spawn_blocking(move || -> R<()> {
        let _ = std::fs::remove_dir_all(&t);
        let file = std::fs::File::open(&a).ctx("Could not open archive")?;
        zip::ZipArchive::new(file)
            .and_then(|mut z| z.extract(&t))
            .ctx("Could not unpack Java")
    })
    .await
    .ctx("Unpacking failed")??;
    let _ = std::fs::remove_file(&archive);
    // the archive has one top folder, lift it so detection finds bin/java
    let inner = std::fs::read_dir(&target)
        .ctx("Could not read Java folder")?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.join("bin").join(EXE).is_file())
        .ok_or("The Java archive did not contain a runtime")?;
    let home = managed.join(format!("java-{major}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::rename(&inner, &home).ctx("Could not move Java into place")?;
    let _ = std::fs::remove_dir_all(&target);
    Ok(home.join("bin").join(EXE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_old_and_new() {
        assert_eq!(
            parse_version("openjdk version \"25.0.4.1\" 2026-08-18")
                .unwrap()
                .0,
            25
        );
        assert_eq!(parse_version("java version \"1.8.0_401\"").unwrap().0, 8);
        assert_eq!(
            parse_version("openjdk version \"17\" 2021-09-14")
                .unwrap()
                .0,
            17
        );
    }

    #[test]
    fn picks_closest() {
        let r = |major: u32| Runtime {
            path: major.to_string(),
            major,
            version: String::new(),
            managed: false,
        };
        let all = vec![r(25), r(21)];
        assert_eq!(pick(&all, 21).unwrap().major, 21);
        assert_eq!(pick(&all, 17).unwrap().major, 21);
        assert!(pick(&all, 8).is_none());
        assert!(pick(&all, 26).is_none());
    }
}
