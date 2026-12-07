//! Working out which Minecraft version an existing server folder runs.
//!
//! Each source is tried in order, from the most exact to the most circumstantial, and the first that
//! gives an answer wins. The winning source is reported so the interface can say where it came from.

use crate::{nbt, props, providers};
use regex::Regex;
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

/// A release such as 1.21.4, or the year based versions that follow it such as 26.1.2.
static VERSION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^\d.])(1\.\d{1,2}(?:\.\d{1,2})?|2[6-9]\.\d(?:\.\d{1,2})?)(?:[^\d]|$)")
        .expect("version pattern")
});
static LOGGED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"Starting minecraft server version (\S{1,40})").expect("log pattern")
});

pub struct Detected {
    pub version: String,
    pub source: String,
}

type Source = fn(&Path, &str) -> Option<String>;

const SOURCES: [(&str, Source); 8] = [
    ("the NeoForge folder name", neoforge_folder),
    ("version_history.json", history),
    ("the jar file name", jar_name),
    ("the server jar", jar_contents),
    ("the folders the server downloaded", downloaded),
    ("logs/latest.log", log),
    ("the world's level.dat", world),
    ("the other jar files", other_jars),
];

pub fn detect(dir: &Path, jar: &str) -> Option<Detected> {
    SOURCES.iter().find_map(|(label, source)| {
        source(dir, jar)
            .filter(|v| plausible(v))
            .map(|version| Detected {
                version,
                source: (*label).to_string(),
            })
    })
}

fn plausible(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 40
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' '))
}

fn find(text: &str) -> Option<String> {
    VERSION.captures(text).map(|c| c[1].to_string())
}

/// The newest of several candidate versions, comparing the numbers rather than the text.
fn newest(versions: impl Iterator<Item = String>) -> Option<String> {
    let key = |v: &str| -> Vec<u32> { v.split('.').filter_map(|n| n.parse().ok()).collect() };
    versions.max_by_key(|v| key(v))
}

fn neoforge_folder(_: &Path, jar: &str) -> Option<String> {
    jar.strip_prefix("@libraries/net/neoforged/neoforge/")
        .and_then(|rest| rest.split('/').next())
        .and_then(providers::neoforge_mc)
}

fn history(dir: &Path, _: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("version_history.json")).ok()?;
    find(text.split("MC: ").nth(1)?)
}

fn jar_name(_: &Path, jar: &str) -> Option<String> {
    find(jar)
}

fn jar_contents(dir: &Path, jar: &str) -> Option<String> {
    // launchers such as Quilt's keep the official server next to them as server.jar
    let mut candidates = vec![jar];
    candidates.push(crate::manage::JAR);
    candidates
        .into_iter()
        .filter(|name| !name.starts_with('@'))
        .find_map(|name| version_in_jar(&dir.join(name)))
}

fn version_in_jar(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file)).ok()?;
    let read = |zip: &mut zip::ZipArchive<_>, entry: &str| -> Option<String> {
        let mut text = Vec::new();
        zip.by_name(entry)
            .ok()?
            .take(65_536)
            .read_to_end(&mut text)
            .ok()?;
        String::from_utf8(text).ok()
    };
    // official jars describe themselves
    if let Some(text) = read(&mut zip, "version.json") {
        let info: serde_json::Value = serde_json::from_str(&text).ok()?;
        if let Some(id) = info["id"].as_str() {
            return Some(id.to_string());
        }
    }
    // Paper and friends bundle the official server under a folder named after its version
    if let Some(version) = read(&mut zip, "META-INF/versions.list").and_then(|t| find(&t)) {
        return Some(version);
    }
    newest(
        zip.file_names()
            .flatten()
            .filter_map(|n| n.strip_prefix("META-INF/versions/").map(str::to_string))
            .filter_map(|rest| rest.split('/').next().map(str::to_string))
            .filter_map(|v| find(&v))
            .collect::<Vec<_>>()
            .into_iter(),
    )
}

fn names(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect()
}

fn downloaded(dir: &Path, _: &str) -> Option<String> {
    let versions = names(&dir.join("versions"));
    let libraries = names(&dir.join("libraries/net/minecraft/server"));
    // Paper keeps the official jar here as mojang_<version>.jar
    let cached = names(&dir.join("cache"))
        .into_iter()
        .filter(|n| n.starts_with("mojang_"));
    newest(
        versions
            .iter()
            .chain(&libraries)
            .map(String::as_str)
            .map(str::to_string)
            .chain(cached)
            .filter_map(|n| find(&n)),
    )
}

fn log(dir: &Path, _: &str) -> Option<String> {
    let mut text = Vec::new();
    std::fs::File::open(dir.join("logs/latest.log"))
        .ok()?
        .take(65_536)
        .read_to_end(&mut text)
        .ok()?;
    let text = String::from_utf8_lossy(&text);
    LOGGED.captures(&text).map(|c| c[1].to_string())
}

fn world(dir: &Path, _: &str) -> Option<String> {
    let level = dir.join(props::level_name(dir)).join("level.dat");
    let file = nbt::read_file(&level).ok()?;
    file["Data"]["Version"]["Name"].as_str().map(str::to_string)
}

fn other_jars(dir: &Path, jar: &str) -> Option<String> {
    newest(
        names(dir)
            .into_iter()
            .filter(|n| n.to_lowercase().ends_with(".jar") && n != jar)
            .filter_map(|n| find(&n)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, rel: &str, text: &str) {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn reads_the_version_from_the_jar_name_first() {
        let d = tempfile::tempdir().unwrap();
        touch(
            d.path(),
            "logs/latest.log",
            "Starting minecraft server version 1.8",
        );
        let found = detect(d.path(), "paper-1.21.4-232.jar").unwrap();
        assert_eq!(found.version, "1.21.4");
        assert_eq!(found.source, "the jar file name");
    }

    #[test]
    fn falls_back_to_the_log_then_the_downloaded_folders() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "server.jar", "not a zip");
        touch(
            d.path(),
            "logs/latest.log",
            "[12:00:00] [ServerMain/INFO]: Starting minecraft server version 1.20.6\n",
        );
        let found = detect(d.path(), "server.jar").unwrap();
        assert_eq!(
            (found.version.as_str(), found.source.as_str()),
            ("1.20.6", "logs/latest.log")
        );

        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "server.jar", "not a zip");
        touch(d.path(), "versions/1.19.4/paper-1.19.4.jar", "");
        touch(d.path(), "versions/1.21.1/paper-1.21.1.jar", "");
        assert_eq!(detect(d.path(), "server.jar").unwrap().version, "1.21.1");
    }

    #[test]
    fn says_nothing_when_nothing_is_known() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "server.jar", "not a zip");
        assert!(detect(d.path(), "server.jar").is_none());
    }

    #[test]
    fn newest_compares_numbers_not_text() {
        let list = ["1.9", "1.21", "1.21.4", "1.8.9"].map(String::from);
        assert_eq!(newest(list.into_iter()).as_deref(), Some("1.21.4"));
    }
}
