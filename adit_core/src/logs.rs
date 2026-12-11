//! Adit's own copy of each console, with a size cap, and cleanup of a server's `logs` folder.

use crate::config::Settings;
use crate::core::Line;
use crate::util::{Ctx, R};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const CURRENT: &str = "console.log";

struct Sink {
    file: File,
    size: u64,
}

#[derive(Clone, Copy)]
struct Limits {
    max_bytes: u64,
    keep: usize,
}

pub struct Logs {
    dir: PathBuf,
    limits: Mutex<Limits>,
    sinks: Mutex<HashMap<String, Sink>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

impl Logs {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            limits: Mutex::new(Limits {
                max_bytes: 10 << 20,
                keep: 5,
            }),
            sinks: Mutex::new(HashMap::new()),
        }
    }

    pub fn configure(&self, settings: &Settings) {
        *lock(&self.limits) = Limits {
            max_bytes: u64::from(settings.log_file_mb) << 20,
            keep: settings.log_files.max(1) as usize,
        };
    }

    pub fn dir_for(&self, id: &str) -> PathBuf {
        self.dir.join(id)
    }

    /// Adds a line. A failing disk must never take the console down, so errors are dropped.
    pub fn append(&self, id: &str, line: &Line) {
        if !safe_id(id) {
            return;
        }
        let limits = *lock(&self.limits);
        let when = chrono::DateTime::from_timestamp_millis(line.t)
            .unwrap_or_default()
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S");
        let text = line.text.replace(['\r', '\n'], " ");
        let entry = format!("{when} [{}] {text}\n", line.level);
        let mut sinks = lock(&self.sinks);
        if !sinks.contains_key(id) {
            match self.open(id) {
                Some(sink) => {
                    sinks.insert(id.to_string(), sink);
                }
                None => return,
            }
        }
        let rotate = sinks.get(id).is_some_and(|s| {
            limits.max_bytes > 0 && s.size > 0 && s.size + entry.len() as u64 > limits.max_bytes
        });
        if rotate {
            // the handle has to be closed before Windows lets the file be renamed
            sinks.remove(id);
            rotate_in(&self.dir.join(id), limits.keep);
            match self.open(id) {
                Some(sink) => {
                    sinks.insert(id.to_string(), sink);
                }
                None => return,
            }
        }
        if let Some(sink) = sinks.get_mut(id) {
            if sink.file.write_all(entry.as_bytes()).is_ok() {
                sink.size += entry.len() as u64;
            }
        }
    }

    fn open(&self, id: &str) -> Option<Sink> {
        let dir = self.dir.join(id);
        fs::create_dir_all(&dir).ok()?;
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(CURRENT))
            .ok()?;
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        Some(Sink { file, size })
    }

    /// Releases the file so the folder can be deleted.
    pub fn close(&self, id: &str) {
        lock(&self.sinks).remove(id);
    }
}

/// Moves the current file aside and keeps only the newest `keep` files including the new current.
fn rotate_in(dir: &Path, keep: usize) {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let mut target = dir.join(format!("console-{stamp}.log"));
    let mut n = 1;
    while target.exists() {
        target = dir.join(format!("console-{stamp}-{n}.log"));
        n += 1;
    }
    if fs::rename(dir.join(CURRENT), &target).is_err() {
        return;
    }
    let mut old: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("console-") && n.ends_with(".log"))
        .collect();
    // the stamp sorts oldest first
    old.sort();
    let surplus = old.len().saturating_sub(keep.saturating_sub(1));
    for name in old.into_iter().take(surplus) {
        let _ = fs::remove_file(dir.join(name));
    }
}

/// Deletes the oldest files in a server's `logs` folder until it fits in `max_bytes`.
/// `latest.log` is never touched because the running server holds it. Returns files removed
/// and bytes freed. A limit of 0 turns cleanup off.
pub fn prune_server_logs(server_dir: &Path, max_bytes: u64) -> (usize, u64) {
    if max_bytes == 0 {
        return (0, 0);
    }
    let dir = server_dir.join("logs");
    let mut files: Vec<(SystemTime, u64, PathBuf, bool)> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            meta.is_file().then(|| {
                let keep = e
                    .file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case("latest.log");
                (
                    meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    meta.len(),
                    e.path(),
                    keep,
                )
            })
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    let (mut removed, mut freed) = (0, 0);
    for (_, size, path, keep) in files {
        if total <= max_bytes {
            break;
        }
        if keep || fs::remove_file(&path).is_err() {
            continue;
        }
        total -= size;
        freed += size;
        removed += 1;
    }
    (removed, freed)
}

/// The most of an older log that is read, after unpacking, and the most lines sent back.
const READ_LIMIT: u64 = 32 << 20;
const LINE_LIMIT: usize = 20_000;

/// An earlier log, from the server's own `logs` folder or from Adit's copy of the console.
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogFile {
    pub name: String,
    /// "server" or "adit".
    pub from: &'static str,
    pub size: u64,
    pub modified: i64,
}

#[derive(Debug, Serialize, PartialEq)]
pub struct OldLine {
    pub level: &'static str,
    pub text: String,
}

fn is_log(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".log") || lower.ends_with(".log.gz") || lower.ends_with(".txt")
}

fn files_in(dir: &Path, from: &'static str) -> Vec<LogFile> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            let name = e.file_name().to_str()?.to_string();
            is_log(&name).then(|| LogFile {
                name,
                from,
                size: meta.len(),
                modified: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_millis() as i64),
            })
        })
        .collect()
}

/// Every log that can be opened, newest first.
pub fn list_files(server_dir: &Path, adit_dir: &Path) -> Vec<LogFile> {
    let mut all = files_in(&server_dir.join("logs"), "server");
    all.extend(files_in(adit_dir, "adit"));
    all.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| a.name.cmp(&b.name))
    });
    all
}

/// Reads one log, unpacking it if it is compressed. Only a plain file name in its own folder is read.
pub fn read_file(dir: &Path, name: &str, from: &str) -> R<Vec<OldLine>> {
    if name.contains(['/', '\\']) || name.starts_with('.') || !is_log(name) {
        return Err("That is not a log file".into());
    }
    let file = File::open(dir.join(name)).ctx("Could not open the log")?;
    let mut bytes = Vec::new();
    if name.to_ascii_lowercase().ends_with(".gz") {
        flate2::read::GzDecoder::new(file)
            .take(READ_LIMIT)
            .read_to_end(&mut bytes)
            .ctx("The log could not be unpacked")?;
    } else {
        file.take(READ_LIMIT)
            .read_to_end(&mut bytes)
            .ctx("Could not read the log")?;
    }
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let skip = lines.len().saturating_sub(LINE_LIMIT);
    Ok(lines[skip..]
        .iter()
        .map(|line| {
            let line = crate::parse::clean(line);
            match from {
                "adit" => adit_line(&line),
                _ => OldLine {
                    level: crate::parse::level(&line, false),
                    text: line,
                },
            }
        })
        .collect())
}

/// Adit writes "2024-01-02 03:04:05 [warn] text"; the level is its own, the text the server's.
fn adit_line(line: &str) -> OldLine {
    let Some((when, rest)) = line.split_once(" [").filter(|(when, _)| when.len() == 19) else {
        return OldLine {
            level: crate::parse::level(line, false),
            text: line.to_string(),
        };
    };
    let (level, text) = rest
        .split_once("] ")
        .unwrap_or((rest.trim_end_matches(']'), ""));
    let level = match level {
        "err" => "err",
        "warn" => "warn",
        "you" => "you",
        _ => "",
    };
    // the time is kept, so a line can be found again by when it happened
    OldLine {
        level,
        text: format!("[{}] {text}", &when[11..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Line {
        Line {
            seq: 1,
            t: 1_700_000_000_000,
            level: "info",
            text: text.into(),
        }
    }

    #[test]
    fn console_files_rotate_at_the_size_cap_and_old_ones_are_pruned() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logs::new(dir.path().to_path_buf());
        logs.configure(&Settings {
            log_file_mb: 1,
            log_files: 3,
            ..Settings::default()
        });
        // shrink the cap below one megabyte for the test
        lock(&logs.limits).max_bytes = 400;
        let text = "x".repeat(80);
        for _ in 0..60 {
            logs.append("abc", &line(&text));
            // rotated files are stamped to the millisecond, give each one its own
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let names: Vec<String> = fs::read_dir(dir.path().join("abc"))
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&CURRENT.to_string()));
        assert!(names.len() <= 3, "kept too many files: {names:?}");
        assert!(names.len() >= 2, "never rotated: {names:?}");
        let size = fs::metadata(dir.path().join("abc").join(CURRENT))
            .unwrap()
            .len();
        assert!(size <= 400);
    }

    #[test]
    fn a_zero_cap_never_rotates() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logs::new(dir.path().to_path_buf());
        lock(&logs.limits).max_bytes = 0;
        for _ in 0..50 {
            logs.append("abc", &line(&"y".repeat(100)));
        }
        assert_eq!(fs::read_dir(dir.path().join("abc")).unwrap().count(), 1);
    }

    #[test]
    fn unsafe_server_ids_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let logs = Logs::new(dir.path().join("logs"));
        logs.append("../escape", &line("no"));
        logs.append("", &line("no"));
        assert!(!dir.path().join("logs").exists());
        assert!(!dir.path().join("escape").exists());
    }

    #[test]
    fn server_logs_shrink_to_the_cap_and_latest_log_survives() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        fs::create_dir_all(&logs).unwrap();
        fs::write(logs.join("latest.log"), vec![b'a'; 500]).unwrap();
        for (i, name) in ["old.log.gz", "mid.log.gz", "new.log.gz"]
            .iter()
            .enumerate()
        {
            fs::write(logs.join(name), vec![b'b'; 400]).unwrap();
            let when =
                SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 + i as u64);
            File::options()
                .write(true)
                .open(logs.join(name))
                .unwrap()
                .set_modified(when)
                .unwrap();
        }
        let (removed, freed) = prune_server_logs(dir.path(), 1000);
        assert_eq!((removed, freed), (2, 800));
        assert!(logs.join("latest.log").exists());
        assert!(logs.join("new.log.gz").exists());
        assert!(!logs.join("old.log.gz").exists());
        assert_eq!(prune_server_logs(dir.path(), 0), (0, 0));
    }

    #[test]
    fn an_oversized_latest_log_alone_is_left_in_place() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("logs")).unwrap();
        fs::write(dir.path().join("logs/latest.log"), vec![b'a'; 5000]).unwrap();
        assert_eq!(prune_server_logs(dir.path(), 100), (0, 0));
        assert!(dir.path().join("logs/latest.log").exists());
    }

    #[test]
    fn earlier_logs_are_listed_and_read_including_compressed_ones() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("logs");
        fs::create_dir_all(&logs).unwrap();
        fs::write(
            logs.join("latest.log"),
            "[10:00:00] [Server thread/INFO]: Starting\n[10:00:01] [Server thread/WARN]: Careful\n",
        )
        .unwrap();
        let mut gz = flate2::write::GzEncoder::new(
            File::create(logs.join("2024-01-01-1.log.gz")).unwrap(),
            flate2::Compression::default(),
        );
        gz.write_all(b"[09:00:00] [Server thread/ERROR]: Broke\n")
            .unwrap();
        gz.finish().unwrap();
        fs::write(logs.join("notes.png"), "not a log").unwrap();
        let adit = dir.path().join("adit");
        fs::create_dir_all(&adit).unwrap();
        fs::write(
            adit.join("console.log"),
            "2024-01-02 03:04:05 [warn] Low memory\n",
        )
        .unwrap();

        let found = list_files(dir.path(), &adit);
        let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(found.len(), 3, "{names:?}");
        assert!(!names.contains(&"notes.png"));

        let latest = read_file(&logs, "latest.log", "server").unwrap();
        assert_eq!(latest.len(), 2);
        assert_eq!(latest[1].level, "warn");
        let old = read_file(&logs, "2024-01-01-1.log.gz", "server").unwrap();
        assert_eq!(old[0].level, "err");
        assert!(old[0].text.contains("Broke"));
        let copy = read_file(&adit, "console.log", "adit").unwrap();
        assert_eq!(
            copy[0],
            OldLine {
                level: "warn",
                text: "[03:04:05] Low memory".into()
            }
        );

        for bad in [
            "../escape.log",
            "..\\escape.log",
            "notes.png",
            ".hidden.log",
        ] {
            assert!(read_file(&logs, bad, "server").is_err(), "{bad}");
        }
    }
}
