//! Adit's own copy of each console, with a size cap, and cleanup of a server's `logs` folder.

use crate::config::Settings;
use crate::core::Line;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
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
}
