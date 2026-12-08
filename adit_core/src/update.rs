//! Checking for a newer release and installing it.
//!
//! Releases are fetched from GitHub over HTTPS, the installer must match the SHA256 listed in the
//! release's `SHA256SUMS.txt`, and it only ever runs from a file this module staged itself.

use crate::util::R;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const REPOSITORY: &str = "Paryx-games/adit";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const CHECKSUM_ASSET: &str = "SHA256SUMS.txt";
const MAX_RELEASE_METADATA_BYTES: usize = 1024 * 1024;
const MAX_CHECKSUM_BYTES: usize = 64 * 1024;
const MAX_INSTALLER_BYTES: usize = 256 * 1024 * 1024;
const LATEST_PAGE: &str = "https://github.com/Paryx-games/adit/releases/latest";
const STAGE_PREFIX: &str = "adit-update-";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    draft: bool,
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub url: String,
    pub notes: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Staged {
    pub path: String,
    pub sha256: String,
    pub version: String,
}

/// True when `remote` is a stable release newer than `local`.
pub fn is_newer_stable_release(remote: &str, local: &str) -> bool {
    fn parse(version: &str) -> Option<[u64; 3]> {
        let mut values = version.trim_start_matches('v').split('.');
        let version = [
            values.next()?.parse().ok()?,
            values.next()?.parse().ok()?,
            values.next()?.parse().ok()?,
        ];
        values.next().is_none().then_some(version)
    }
    let (local_version, is_prerelease) = match local.split_once('-') {
        Some((version, suffix)) if !suffix.is_empty() => (version, true),
        Some(_) => return false,
        None => (local, false),
    };
    matches!((parse(remote), parse(local_version)), (Some(remote), Some(local)) if remote > local || (remote == local && is_prerelease))
}

/// Tells apart two builds of one version. Releases are told apart by their version alone.
pub fn build_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        if !cfg!(debug_assertions) {
            return String::new();
        }
        std::env::current_exe()
            .and_then(std::fs::metadata)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis().to_string())
            .unwrap_or_default()
    })
}

/// Whether a running service comes from an earlier build than this one. A newer one is left alone.
pub fn is_outdated(version: &str, build: &str) -> bool {
    outdated((CURRENT, build_id()), (version, build))
}

fn outdated(mine: (&str, &str), theirs: (&str, &str)) -> bool {
    is_newer_stable_release(mine.0, theirs.0)
        || (mine.0 == theirs.0 && !mine.1.is_empty() && mine.1 != theirs.1)
}

fn release_tag(version: &str) -> Option<String> {
    let version = version.strip_prefix('v').unwrap_or(version);
    let parts = version.split('.').collect::<Vec<_>>();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    Some(format!("v{version}"))
}

fn checksum_for_asset(manifest: &str, filename: &str) -> Option<String> {
    let mut matching = manifest.lines().filter_map(|line| {
        let mut fields = line.split_whitespace();
        let digest = fields.next()?;
        let name = fields.next()?.trim_start_matches('*');
        (name == filename
            && digest.len() == 64
            && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| digest.to_ascii_lowercase())
    });
    let checksum = matching.next()?;
    matching.next().is_none().then_some(checksum)
}

fn client() -> R<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(concat!("AditUpdater/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            let allowed = url.scheme() == "https"
                && matches!(
                    url.host_str(),
                    Some("api.github.com")
                        | Some("github.com")
                        | Some("release-assets.githubusercontent.com")
                        | Some("objects.githubusercontent.com")
                );
            if allowed && attempt.previous().len() < 5 {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| "Could not set up the update check".to_string())
}

async fn bounded(mut response: reqwest::Response, max: usize) -> R<Vec<u8>> {
    if response.content_length().is_some_and(|n| n > max as u64) {
        return Err("The download is larger than expected".into());
    }
    let mut out = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "The download was interrupted".to_string())?
    {
        if out.len().saturating_add(chunk.len()) > max {
            return Err("The download is larger than expected".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

async fn get(client: &reqwest::Client, url: &str, max: usize) -> R<Vec<u8>> {
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "Could not reach GitHub".to_string())?
        .error_for_status()
        .map_err(|e| format!("GitHub answered {}", e.status().map_or(0, |s| s.as_u16())))?;
    bounded(response, max).await
}

/// The changelog part of a release's description, without the downloads, checksums and scan
/// results that the release workflow adds around it.
fn changelog(body: &str, tag: &str) -> String {
    let mut lines: Vec<&str> = body.lines().collect();
    let heading = format!("## {tag}");
    let start = lines.iter().position(|l| l.trim_end() == heading);
    if let Some(start) = start {
        lines.drain(..=start);
    }
    // a description written by hand may have headings of its own, so only the known extras end it
    let end = lines.iter().position(|l| {
        l.starts_with("<details")
            || l.starts_with("## SHA256")
            || (start.is_some() && l.starts_with("## "))
    });
    lines.truncate(end.unwrap_or(lines.len()));
    lines.join("\n").trim().chars().take(20_000).collect()
}

/// Asks GitHub for the newest stable release.
pub async fn check() -> R<Available> {
    let client = client()?;
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let bytes = get(&client, &url, MAX_RELEASE_METADATA_BYTES).await?;
    let release: Release = serde_json::from_slice(&bytes)
        .map_err(|_| "GitHub sent something unexpected".to_string())?;
    if release.draft || release.prerelease {
        return Err("The newest release is not a stable one".into());
    }
    let notes = changelog(&release.body.unwrap_or_default(), &release.tag_name);
    Ok(Available {
        current: CURRENT.to_string(),
        newer: is_newer_stable_release(&release.tag_name, CURRENT),
        latest: release.tag_name.trim_start_matches('v').to_string(),
        url: release.html_url,
        notes,
    })
}

/// Downloads the installer for `version`, verifies it and writes it to the temporary folder.
pub async fn stage(version: &str) -> R<Staged> {
    let tag = release_tag(version).ok_or("That is not a release version")?;
    if !is_newer_stable_release(&tag, CURRENT) {
        return Err("That version is not newer than the one installed".into());
    }
    let client = client()?;
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/tags/{tag}");
    let bytes = get(&client, &url, MAX_RELEASE_METADATA_BYTES).await?;
    let release: Release = serde_json::from_slice(&bytes)
        .map_err(|_| "GitHub sent something unexpected".to_string())?;
    if release.tag_name != tag || release.draft || release.prerelease {
        return Err("That release is not available".into());
    }
    let filename = format!("adit-{tag}-windows-x64-setup.exe");
    let base = format!("https://github.com/{REPOSITORY}/releases/download/{tag}");
    let find = |name: &str| {
        let expected = format!("{base}/{name}");
        release
            .assets
            .iter()
            .find(|a| a.name == name && a.browser_download_url == expected)
            .map(|a| a.browser_download_url.clone())
            .ok_or_else(|| {
                "The release does not contain the installer and its checksum".to_string()
            })
    };
    let installer_url = find(&filename)?;
    let checksum_url = find(CHECKSUM_ASSET)?;

    let manifest = get(&client, &checksum_url, MAX_CHECKSUM_BYTES).await?;
    let manifest =
        std::str::from_utf8(&manifest).map_err(|_| "The checksum file is damaged".to_string())?;
    let expected = checksum_for_asset(manifest, &filename)
        .ok_or("The checksum file does not list the installer exactly once")?;

    let installer = get(&client, &installer_url, MAX_INSTALLER_BYTES).await?;
    let actual = hex(&Sha256::digest(&installer));
    if installer.is_empty() || actual != expected {
        return Err(
            "The installer did not match its published checksum, so it was thrown away".into(),
        );
    }

    let path =
        std::env::temp_dir().join(format!("{STAGE_PREFIX}{:032x}.exe", rand::random::<u128>()));
    let write_to = path.clone();
    tokio::task::spawn_blocking(move || -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&write_to)?;
        let result = file.write_all(&installer).and_then(|()| file.sync_all());
        drop(file);
        if result.is_err() {
            let _ = fs::remove_file(&write_to);
        }
        result
    })
    .await
    .map_err(|_| "Could not save the installer".to_string())?
    .map_err(|e| format!("Could not save the installer: {e}"))?;
    Ok(Staged {
        path: path.to_string_lossy().into_owned(),
        sha256: actual,
        version: tag.trim_start_matches('v').to_string(),
    })
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

pub fn verify_sha256_file(path: &Path, expected: &str) -> io::Result<bool> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(&hasher.finalize()) == expected)
}

/// Whether `path` is an installer this module staged: right name, directly in the temp folder.
pub fn is_staged_installer(path: &Path) -> bool {
    let Some(id) = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix(STAGE_PREFIX))
        .and_then(|n| n.strip_suffix(".exe"))
    else {
        return false;
    };
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return false;
    }
    let Some(parent) = path.parent().and_then(|p| p.canonicalize().ok()) else {
        return false;
    };
    std::env::temp_dir()
        .canonicalize()
        .is_ok_and(|t| parent == t)
        && path.is_file()
}

pub fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

const WORKER: &str = r#"
$ErrorActionPreference = 'Stop'
$appPath = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('@@APP_PATH@@'))
$installer = [Text.Encoding]::Unicode.GetString([Convert]::FromBase64String('@@INSTALLER_PATH@@'))
$checksum = '@@CHECKSUM@@'
try {
    $deadline = [DateTime]::UtcNow.AddSeconds(120)
    do {
        $running = Get-Process -Name 'adit' -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -and $_.Path -ieq $appPath }
        if (-not $running) { break }
        if ([DateTime]::UtcNow -ge $deadline) { throw 'Adit is still running.' }
        Start-Sleep -Milliseconds 300
    } while ($true)

    $actualChecksum = (Get-FileHash -LiteralPath $installer -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualChecksum -ne $checksum) { throw 'The staged installer failed verification.' }
    $process = Start-Process -FilePath $installer -ArgumentList @('/S', '/UPDATE', '/R') -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw 'The installer returned an error.' }
} catch {
    try { Start-Process -FilePath 'explorer.exe' -ArgumentList '@@LATEST_RELEASE_URL@@' } catch {}
    try {
        Add-Type -AssemblyName System.Windows.Forms
        [System.Windows.Forms.MessageBox]::Show('Adit could not finish installing the update. The GitHub release page is open so you can install it by hand.', 'Adit update') | Out-Null
    } catch {}
} finally {
    Remove-Item -LiteralPath $installer -Force -ErrorAction SilentlyContinue
}
"#;

fn utf16_base64(bytes: impl Iterator<Item = u16>) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    STANDARD.encode(bytes.flat_map(u16::to_le_bytes).collect::<Vec<_>>())
}

fn encode_path(path: &Path) -> String {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        utf16_base64(path.as_os_str().encode_wide())
    }
    #[cfg(not(windows))]
    {
        utf16_base64(path.to_string_lossy().encode_utf16())
    }
}

pub fn worker_script(executable: &Path, installer: &Path, checksum: &str) -> String {
    WORKER
        .replace("@@APP_PATH@@", &encode_path(executable))
        .replace("@@INSTALLER_PATH@@", &encode_path(installer))
        .replace("@@CHECKSUM@@", &checksum.to_ascii_lowercase())
        .replace("@@LATEST_RELEASE_URL@@", LATEST_PAGE)
}

/// Starts a hidden helper that waits for Adit to exit, checks the installer again and runs it.
pub fn spawn_worker(executable: &Path, installer: &Path, checksum: &str) -> R<()> {
    if !is_staged_installer(installer) || !valid_sha256(checksum) {
        return Err("That is not an installer Adit downloaded".into());
    }
    let script = worker_script(executable, installer, checksum);
    let encoded = utf16_base64(script.encode_utf16());
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-WindowStyle",
        "Hidden",
        "-EncodedCommand",
        &encoded,
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    crate::util::no_window(&mut cmd);
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not start the installer helper: {e}"))
}

/// Removes an installer that was staged but never used.
pub fn discard(path: &Path) -> PathBuf {
    if is_staged_installer(path) {
        let _ = fs::remove_file(path);
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_changelog_of_a_release_is_shown() {
        let body = "## v1.2.0\r\n\r\n### Servers\r\n\r\n- One.\r\n\r\n<details>\r\nx\r\n</details>\r\n\r\n## SHA256";
        assert_eq!(changelog(body, "v1.2.0"), "### Servers\n\n- One.");
        assert_eq!(
            changelog("## v1.2.0\n- One.\n\n## Security", "v1.2.0"),
            "- One."
        );
        assert_eq!(
            changelog("## New\n- Two.\n\n## SHA256\n- abc", "v1.2.0"),
            "## New\n- Two."
        );
    }

    #[test]
    fn only_an_earlier_service_is_outdated() {
        assert!(outdated(("0.3.0", ""), ("0.2.0", "")));
        assert!(!outdated(("0.2.0", ""), ("0.3.0", "")));
        assert!(!outdated(("0.3.0", ""), ("0.3.0", "")));
        // a rebuilt development copy, including one whose service predates build ids
        assert!(outdated(("0.3.0", "2"), ("0.3.0", "1")));
        assert!(outdated(("0.3.0", "2"), ("0.3.0", "")));
        assert!(!outdated(("0.3.0", "2"), ("0.3.0", "2")));
    }

    #[test]
    fn only_stable_newer_versions_are_offered() {
        assert!(is_newer_stable_release("v1.10.0", "1.9.0"));
        assert!(!is_newer_stable_release("1.9.0", "1.10.0"));
        assert!(!is_newer_stable_release("1.0.0", "1.0.0"));
        assert!(is_newer_stable_release("1.0.0", "1.0.0-beta.1"));
        for bad in ["", "1.0", "1.0.0.1", "1.0.0-rc.1", "1.0.x", "1.0.0+build"] {
            assert!(!is_newer_stable_release(bad, "0.1.0"), "{bad}");
        }
        assert!(!is_newer_stable_release("1.0.0", "0.1.0-"));
    }

    #[test]
    fn release_tags_accept_only_plain_versions() {
        assert_eq!(release_tag("1.2.3").as_deref(), Some("v1.2.3"));
        assert_eq!(release_tag("v1.2.3").as_deref(), Some("v1.2.3"));
        for bad in ["", "1.2", "1.2.3/x", "1.2.3-rc.1", "1.2.3.4", "..", "v"] {
            assert!(release_tag(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn checksums_need_exactly_one_valid_line() {
        let sum = "a".repeat(64);
        let manifest = format!("{sum}  setup.exe\n");
        assert_eq!(
            checksum_for_asset(&manifest, "setup.exe").as_deref(),
            Some(sum.as_str())
        );
        assert!(checksum_for_asset(&manifest, "other.exe").is_none());
        assert!(checksum_for_asset(&format!("{manifest}{manifest}"), "setup.exe").is_none());
        assert!(checksum_for_asset("short  setup.exe\n", "setup.exe").is_none());
    }

    #[test]
    fn a_staged_file_is_recognised_only_by_name_and_place() {
        let good =
            std::env::temp_dir().join(format!("{STAGE_PREFIX}{:032x}.exe", rand::random::<u128>()));
        fs::write(&good, b"synthetic").unwrap();
        assert!(is_staged_installer(&good));
        let wrong_name = std::env::temp_dir().join("adit-setup.exe");
        fs::write(&wrong_name, b"x").unwrap();
        assert!(!is_staged_installer(&wrong_name));
        let elsewhere = tempfile::tempdir().unwrap();
        let moved = elsewhere.path().join(good.file_name().unwrap());
        fs::write(&moved, b"x").unwrap();
        // tempdir lives under the temp folder, but one level down
        assert!(!is_staged_installer(&moved));
        fs::remove_file(good).unwrap();
        fs::remove_file(wrong_name).unwrap();
    }

    #[test]
    fn file_hashing_notices_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        fs::write(&path, b"synthetic installer").unwrap();
        let sum = hex(&Sha256::digest(b"synthetic installer"));
        assert!(verify_sha256_file(&path, &sum).unwrap());
        assert!(!verify_sha256_file(&path, &"0".repeat(64)).unwrap());
    }

    #[test]
    fn the_helper_script_carries_paths_encoded_and_waits_for_adit() {
        let script = worker_script(
            Path::new(r"C:\Users\O'Connor\Adit\adit.exe"),
            Path::new(r"C:\Temp\adit-update-x.exe"),
            &"AB".repeat(32),
        );
        assert!(!script.contains("O'Connor"));
        assert!(script.contains("Get-Process -Name 'adit'"));
        assert!(script.contains(&"ab".repeat(32)));
        assert!(script.contains("Get-FileHash"));
        assert!(!script.contains("@@"));
    }

    #[test]
    fn the_helper_refuses_unstaged_installers() {
        let err = spawn_worker(
            Path::new("adit.exe"),
            Path::new("C:/Windows/notepad.exe"),
            &"a".repeat(64),
        );
        assert!(err.is_err());
        let path =
            std::env::temp_dir().join(format!("{STAGE_PREFIX}{:032x}.exe", rand::random::<u128>()));
        fs::write(&path, b"x").unwrap();
        assert!(spawn_worker(Path::new("adit.exe"), &path, "not-a-hash").is_err());
        fs::remove_file(path).unwrap();
    }
}
