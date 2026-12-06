//! Copying an imported server's files between Adit's copy and the folder it came from.
//!
//! A sync only ever adds or replaces files that are newer or a different size. It never deletes, so a
//! mistaken sync cannot remove a world from either side.

use crate::core::{Busy, Core, Status};
use crate::util::{now_ms, Ctx, R};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Top level folders that are regenerated or only noise in the other copy.
const SKIP_DIRS: [&str; 4] = [".git", "cache", "crash-reports", "logs"];
const SKIP_FILES: [&str; 1] = ["session.lock"];
/// File systems round modified times, so times this close count as equal.
const SLACK: Duration = Duration::from_secs(2);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub copied: u32,
    pub unchanged: u32,
    pub bytes: u64,
}

impl Report {
    fn describe(&self, target: &str) -> String {
        if self.copied == 0 {
            return format!("Already up to date with {target}");
        }
        let mb = self.bytes as f64 / 1_048_576.0;
        let files = if self.copied == 1 { "file" } else { "files" };
        format!("Copied {} {files} ({mb:.1} MB) to {target}", self.copied)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    /// Adit's copy to the original folder.
    Push,
    /// The original folder to Adit's copy.
    Pull,
}

struct Item {
    rel: String,
    from: PathBuf,
    to: PathBuf,
    size: u64,
    modified: SystemTime,
}

fn needs_copy(size: u64, modified: SystemTime, to: &Path) -> bool {
    match std::fs::metadata(to) {
        Ok(m) if m.is_file() => {
            m.len() != size || modified > m.modified().unwrap_or(UNIX_EPOCH) + SLACK
        }
        _ => true,
    }
}

fn plan(from: &Path, to: &Path) -> R<(Vec<Item>, u32)> {
    let mut items = Vec::new();
    let mut unchanged = 0;
    let walk = walkdir::WalkDir::new(from)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            !(e.depth() == 1
                && e.file_type().is_dir()
                && e.file_name()
                    .to_str()
                    .is_some_and(|n| SKIP_DIRS.contains(&n)))
        });
    for entry in walk {
        let entry = entry.ctx("Could not read the folder")?;
        if !entry.file_type().is_file()
            || entry
                .file_name()
                .to_str()
                .is_some_and(|n| SKIP_FILES.contains(&n))
        {
            continue;
        }
        let rel = entry.path().strip_prefix(from).ctx("Bad path")?;
        let meta = entry.metadata().ctx("Could not read a file")?;
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        let to = to.join(rel);
        if needs_copy(meta.len(), modified, &to) {
            items.push(Item {
                rel: rel.to_string_lossy().into_owned(),
                from: entry.path().to_path_buf(),
                to,
                size: meta.len(),
                modified,
            });
        } else {
            unchanged += 1;
        }
    }
    Ok((items, unchanged))
}

/// Copies what is new or changed from one folder to the other. Keeps going past a file that cannot be
/// copied, then reports them together, so a retry only has the leftovers to do.
pub fn mirror(from: &Path, to: &Path, mut progress: impl FnMut(u64, u64)) -> R<Report> {
    if !from.is_dir() {
        return Err(format!("The folder is missing: {}", from.display()));
    }
    std::fs::create_dir_all(to).ctx("Could not create the destination folder")?;
    let (items, unchanged) = plan(from, to)?;
    let total: u64 = items.iter().map(|i| i.size).sum();
    let mut report = Report {
        unchanged,
        ..Report::default()
    };
    let mut failed: Vec<String> = Vec::new();
    let mut done = 0;
    for item in &items {
        let copied = item
            .to
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::copy(&item.from, &item.to).map(|_| ()));
        match copied {
            Ok(()) => {
                // keeps both sides comparable, otherwise the copy would look newer than its source
                if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&item.to) {
                    let _ = file.set_modified(item.modified);
                }
                report.copied += 1;
                report.bytes += item.size;
            }
            Err(e) => failed.push(format!("{} ({e})", item.rel)),
        }
        done += item.size;
        progress(done, total);
    }
    match failed.first() {
        None => Ok(report),
        Some(first) => Err(format!(
            "{} files could not be copied, for example {first}",
            failed.len()
        )),
    }
}

async fn transfer(from: PathBuf, to: PathBuf, label: String, mut busy: Busy) -> R<Report> {
    tokio::task::spawn_blocking(move || {
        mirror(&from, &to, |d, t| busy.progress(&label, d, Some(t)))
    })
    .await
    .ctx("Task failed")?
}

/// The first copy of an imported folder into Adit's servers folder.
pub async fn copy_in(from: PathBuf, to: PathBuf, busy: Busy) -> R<Report> {
    transfer(from, to, "Copying server files".into(), busy).await
}

fn record(core: &Arc<Core>, id: &str, result: &R<Report>, target: &str) {
    let text = match result {
        Ok(report) => report.describe(target),
        Err(e) => format!("Sync failed: {e}"),
    };
    let _ = core.edit_server(id, |s| {
        if let Some(origin) = s.origin.as_mut() {
            origin.last_result = text;
            if result.is_ok() {
                origin.last_sync = now_ms();
            }
        }
    });
}

/// Syncs once because someone asked to. The server has to be stopped so no file changes underneath.
pub async fn run(core: &Arc<Core>, id: &str, direction: Direction) -> R<String> {
    let server = core.server(id)?;
    let origin = server
        .origin
        .clone()
        .ok_or("This server was not imported from another folder")?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    if direction == Direction::Push && !origin.path.is_dir() {
        return Err(format!(
            "The original folder is missing: {}",
            origin.path.display()
        ));
    }
    let (from, to, label, target) = match direction {
        Direction::Push => (
            server.dir.clone(),
            origin.path.clone(),
            "Copying to the original folder",
            "the original folder",
        ),
        Direction::Pull => (
            origin.path.clone(),
            server.dir.clone(),
            "Updating from the original folder",
            "Adit's copy",
        ),
    };
    let busy = Busy::begin(core, id, label)?;
    let result = transfer(from, to, label.into(), busy).await;
    record(core, id, &result, target);
    core.changed();
    let text = match &result {
        Ok(report) => report.describe(target),
        Err(e) => e.clone(),
    };
    core.log(id, if result.is_ok() { "you" } else { "err" }, text.clone());
    result.map(|_| text)
}

/// Runs while a start is being prepared. A failure is logged and the server starts with what it has.
pub async fn pull_before_start(core: &Arc<Core>, id: &str, busy: &mut Busy) {
    let Ok(server) = core.server(id) else { return };
    let Some(origin) = server.origin.filter(|o| o.sync.pull_on_start) else {
        return;
    };
    if !origin.path.is_dir() {
        core.log(
            id,
            "err",
            "The original folder is missing, so nothing was pulled",
        );
        return;
    }
    busy.step("Updating from the original folder");
    let (from, to) = (origin.path, server.dir);
    let result = tokio::task::spawn_blocking(move || mirror(&from, &to, |_, _| {}))
        .await
        .ctx("Task failed")
        .and_then(|r| r);
    record(core, id, &result, "Adit's copy");
    match result {
        Ok(report) if report.copied > 0 => {
            core.log(id, "you", report.describe("Adit's copy"));
        }
        Ok(_) => {}
        Err(e) => core.log(
            id,
            "err",
            format!("Could not update from the original folder: {e}"),
        ),
    }
}

/// Runs after a clean stop. Skipped when something else already holds the server or the folder is gone.
pub fn push_after_stop(core: &Arc<Core>, id: &str) {
    let wanted = core
        .server(id)
        .ok()
        .and_then(|s| s.origin)
        .is_some_and(|o| o.sync.push_on_stop && o.path.is_dir());
    if !wanted {
        return;
    }
    let (core, id) = (core.clone(), id.to_string());
    tokio::spawn(async move {
        if let Err(e) = run(&core, &id, Direction::Push).await {
            core.log(
                &id,
                "err",
                format!("Could not copy to the original folder: {e}"),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn copies_only_what_changed_and_never_deletes() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        write(a.path(), "server.properties", "port=1");
        write(a.path(), "world/level.dat", "one");
        write(a.path(), "logs/latest.log", "noise");
        write(a.path(), "world/session.lock", "lock");
        write(a.path(), "plugins/logs/keep.txt", "nested");
        write(b.path(), "only-here.txt", "mine");

        let first = mirror(a.path(), b.path(), |_, _| {}).unwrap();
        assert_eq!(first.copied, 3);
        assert!(!b.path().join("logs").exists());
        assert!(!b.path().join("world/session.lock").exists());
        assert!(b.path().join("plugins/logs/keep.txt").is_file());
        assert!(b.path().join("only-here.txt").is_file());

        let second = mirror(a.path(), b.path(), |_, _| {}).unwrap();
        assert_eq!((second.copied, second.unchanged), (0, 3));

        write(a.path(), "world/level.dat", "two!");
        let third = mirror(a.path(), b.path(), |_, _| {}).unwrap();
        assert_eq!(third.copied, 1);
        assert_eq!(
            std::fs::read_to_string(b.path().join("world/level.dat")).unwrap(),
            "two!"
        );
    }

    #[test]
    fn a_newer_destination_is_not_overwritten_by_an_older_source() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        write(a.path(), "ops.json", "old");
        mirror(a.path(), b.path(), |_, _| {}).unwrap();
        // same size, so only the modified time can say which is newer
        write(b.path(), "ops.json", "new");
        let report = mirror(a.path(), b.path(), |_, _| {}).unwrap();
        assert_eq!(report.copied, 0);
        assert_eq!(
            std::fs::read_to_string(b.path().join("ops.json")).unwrap(),
            "new"
        );
    }

    #[tokio::test]
    async fn an_import_is_a_copy_and_syncs_only_when_asked() {
        use crate::config::Store;
        use serde_json::json;

        let data = tempfile::tempdir().unwrap();
        let src = tempfile::tempdir().unwrap();
        write(src.path(), "paper-1.21.4-1.jar", "x");
        write(
            src.path(),
            "server.properties",
            "server-port=25570
",
        );
        write(src.path(), "world/level.dat", "one");
        write(src.path(), "logs/latest.log", "noise");
        let core = Arc::new(Core::new(data.path().to_path_buf(), Store::default()));

        let id = crate::api::call(
            &core,
            "import_server",
            json!({ "request": {
                "path": src.path(), "name": "Copy me", "jar": "paper-1.21.4-1.jar", "kind": "paper",
                "mcVersion": "", "memoryMb": 2048, "icon": "grass", "acceptEula": true,
                "sync": { "pushOnStop": true }
            } }),
        )
        .await
        .unwrap();
        let id = id.as_str().unwrap().to_string();
        for _ in 0..100 {
            if core.server(&id).unwrap().installed {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let server = core.server(&id).unwrap();
        assert!(server.installed, "the copy never finished");
        let origin = server.origin.clone().unwrap();
        assert_eq!(origin.path, src.path());
        assert!(origin.sync.push_on_stop && !origin.sync.pull_on_start);
        assert!(server.dir.starts_with(data.path()));
        assert!(server.dir.join("world/level.dat").is_file());
        assert!(!server.dir.join("logs").exists());
        assert!(crate::props::eula_accepted(&server.dir));
        assert!(
            !crate::props::eula_accepted(src.path()),
            "the original must not change"
        );

        // changes in Adit's copy stay there until a push
        write(&server.dir, "world/level.dat", "two!!");
        assert_eq!(
            std::fs::read_to_string(src.path().join("world/level.dat")).unwrap(),
            "one"
        );
        crate::api::call(&core, "sync_now", json!({ "id": id, "direction": "push" }))
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(src.path().join("world/level.dat")).unwrap(),
            "two!!"
        );
        assert!(core
            .server(&id)
            .unwrap()
            .origin
            .unwrap()
            .last_result
            .contains("Copied"));

        write(src.path(), "ops.json", "[]");
        crate::api::call(&core, "sync_now", json!({ "id": id, "direction": "pull" }))
            .await
            .unwrap();
        assert!(server.dir.join("ops.json").is_file());
    }

    #[test]
    fn a_missing_source_is_an_error() {
        let b = tempfile::tempdir().unwrap();
        assert!(mirror(&b.path().join("nope"), b.path(), |_, _| {}).is_err());
    }
}
