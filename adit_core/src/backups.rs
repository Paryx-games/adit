//! Zip backups, restore, retention and the automatic schedule.

use crate::config::Server;
use crate::core::{Busy, Core, Status};
use crate::util::{new_id, now_ms, write_atomic, Ctx, R};
use crate::{props, runtime};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{sleep, Instant};
use zip::write::SimpleFileOptions;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub id: String,
    pub file: String,
    pub name: String,
    pub created: i64,
    pub size: u64,
    /// "full" or "world"
    pub scope: String,
    /// "manual", "auto" or "safety"
    pub kind: String,
    /// The folder that was saved, where a script's server keeps its files apart from the script.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
}

/// Downloadable or throwaway content that a backup leaves out.
const SKIP: [&str; 6] = [
    "logs",
    "cache",
    "libraries",
    "versions",
    ".adit-restore",
    ".adit-old",
];

fn index(dir: &Path) -> PathBuf {
    dir.join("index.json")
}

pub fn list_in(dir: &Path) -> R<Vec<Backup>> {
    let mut list: Vec<Backup> = match std::fs::read(index(dir)) {
        Ok(b) => serde_json::from_slice(&b).ctx("The backup index is damaged")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(format!("Could not read backups: {e}")),
    };
    list.retain(|b| dir.join(&b.file).is_file());
    list.sort_by_key(|b| std::cmp::Reverse(b.created));
    Ok(list)
}

fn save(dir: &Path, list: &[Backup]) -> R<()> {
    write_atomic(
        &index(dir),
        &serde_json::to_vec_pretty(list).ctx("Could not encode the backup index")?,
    )
}

pub fn list(core: &Core, id: &str) -> R<Vec<Backup>> {
    list_in(&core.backups_dir(id))
}

fn world_dirs(dir: &Path) -> Vec<String> {
    let level = props::level_name(dir);
    [
        level.clone(),
        format!("{level}_nether"),
        format!("{level}_the_end"),
    ]
    .into_iter()
    .filter(|n| dir.join(n).is_dir())
    .collect()
}

pub fn has_content(server: &Server) -> bool {
    // a custom server need not have a world to be worth saving
    server.unmanaged() || !world_dirs(&server.game_dir()).is_empty()
}

/// Zips the server folder, or only its worlds.
pub fn pack(
    server_dir: &Path,
    out: &Path,
    scope: &str,
    mut progress: impl FnMut(u64, Option<u64>),
) -> R<u64> {
    let roots: Vec<PathBuf> = if scope == "world" {
        let worlds = world_dirs(server_dir);
        if worlds.is_empty() {
            return Err("There is no world yet. Start the server once first.".into());
        }
        worlds.iter().map(|w| server_dir.join(w)).collect()
    } else {
        std::fs::read_dir(server_dir)
            .ctx("Could not read the server folder")?
            .flatten()
            .filter(|e| !SKIP.iter().any(|s| e.file_name() == *s))
            .map(|e| e.path())
            .collect()
    };
    let mut files = Vec::new();
    let mut total = 0;
    for root in roots {
        for entry in walkdir::WalkDir::new(root) {
            let entry = entry.ctx("Could not read the server folder")?;
            let name = entry.file_name().to_string_lossy();
            // the running server keeps session.lock locked
            if name == "session.lock" || name.ends_with(".adit-part") || name.ends_with(".adit-tmp")
            {
                continue;
            }
            if entry.file_type().is_symlink() {
                continue;
            }
            let size = entry
                .metadata()
                .map_or(0, |m| if m.is_file() { m.len() } else { 0 });
            total += size;
            files.push(entry.into_path());
        }
    }
    std::fs::create_dir_all(out.parent().ok_or("Bad backup path")?)
        .ctx("Could not create the backup folder")?;
    let part = out.with_extension("adit-part");
    let result = (|| {
        let file = std::fs::File::create(&part).ctx("Could not create the backup")?;
        let mut zip = zip::ZipWriter::new(std::io::BufWriter::new(file));
        let opts = SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(true);
        let mut done = 0;
        for path in &files {
            let rel = path
                .strip_prefix(server_dir)
                .ctx("Bad path")?
                .to_string_lossy()
                .replace('\\', "/");
            if path.is_dir() {
                zip.add_directory(rel, opts)
                    .ctx("Could not write the backup")?;
                continue;
            }
            let mut src = std::fs::File::open(path).ctx(&format!("Could not read {rel}"))?;
            zip.start_file(rel.as_str(), opts)
                .ctx("Could not write the backup")?;
            done += std::io::copy(&mut src, &mut zip).ctx(&format!("Could not back up {rel}"))?;
            progress(done.min(total), Some(total.max(1)));
        }
        zip.finish()
            .ctx("Could not finish the backup")?
            .into_inner()
            .ctx("Could not finish the backup")?;
        std::fs::rename(&part, out).ctx("Could not save the backup")?;
        std::fs::metadata(out)
            .map(|m| m.len())
            .ctx("Could not read the backup")
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Replaces each top level entry of the server folder with the one in the archive.
pub fn unpack(archive: &Path, server_dir: &Path) -> R<()> {
    let staging = server_dir.join(".adit-restore");
    let old = server_dir.join(".adit-old");
    // left by a restore that could not put everything back, so it may hold the only copy of files
    if old.exists() {
        return Err(
            "An earlier restore did not finish, and the files it replaced are in the \
             .adit-old folder inside the server folder. Move back anything you need, then delete \
             that folder and try again."
                .into(),
        );
    }
    let _ = std::fs::remove_dir_all(&staging);
    let file = std::fs::File::open(archive).ctx("Could not open the backup")?;
    let extracted = zip::ZipArchive::new(file).and_then(|mut z| z.extract(&staging));
    if let Err(e) = extracted {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(format!("The backup could not be unpacked: {e}"));
    }
    std::fs::create_dir_all(&old).ctx("Could not prepare the restore")?;
    let mut swapped: Vec<std::ffi::OsString> = Vec::new();
    let result = (|| -> R<()> {
        for entry in std::fs::read_dir(&staging)
            .ctx("Could not read the restore")?
            .flatten()
        {
            let name = entry.file_name();
            let target = server_dir.join(&name);
            if target.exists() {
                std::fs::rename(&target, old.join(&name))
                    .ctx(&format!("{} is in use", name.to_string_lossy()))?;
            }
            swapped.push(name);
            std::fs::rename(entry.path(), &target).ctx("Could not move restored files")?;
        }
        Ok(())
    })();
    let mut undone = true;
    if result.is_err() {
        // put the previous files back so a failed restore changes nothing
        for name in swapped {
            let kept = old.join(&name);
            let target = server_dir.join(&name);
            // what the backup brought in goes, including names the folder did not have before
            if target.exists() && std::fs::rename(&target, staging.join(&name)).is_err() {
                undone = false;
                continue;
            }
            if kept.exists() && std::fs::rename(&kept, &target).is_err() {
                undone = false;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&staging);
    // kept when anything could not be put back, as it then holds the only copy
    if result.is_ok() || undone {
        let _ = std::fs::remove_dir_all(&old);
    }
    match result {
        Err(e) if !undone => Err(format!(
            "{e}. Some files could not be put back and are in the .adit-old folder inside the \
             server folder."
        )),
        other => other,
    }
}

/// Flushes the world and pauses saving so the files hold still while they are copied.
async fn pause_saving(core: &Arc<Core>, id: &str) -> R<()> {
    if let Ok(mut rcon) = runtime::rcon_for(core, id).await {
        rcon.command("save-off").await?;
        if rcon.command("save-all flush").await.is_ok() {
            return Ok(());
        }
    }
    let seen = core.live(id, |l| l.seq);
    runtime::send(core, id, "save-off")?;
    runtime::send(core, id, "save-all flush")?;
    let patience = if core.server(id)?.unmanaged() {
        20
    } else {
        120
    };
    let end = Instant::now() + Duration::from_secs(patience);
    while !core.live(id, |l| {
        l.console
            .iter()
            .any(|c| c.seq > seen && c.text.ends_with(": Saved the game"))
    }) {
        if Instant::now() > end {
            return Err("The server did not confirm the world save".into());
        }
        sleep(Duration::from_millis(200)).await;
    }
    Ok(())
}

async fn resume_saving(core: &Arc<Core>, id: &str) {
    if let Ok(mut rcon) = runtime::rcon_for(core, id).await {
        if rcon.command("save-on").await.is_ok() {
            return;
        }
    }
    let _ = runtime::send(core, id, "save-on");
}

pub async fn create(core: &Arc<Core>, id: &str, name: &str, scope: &str, kind: &str) -> R<Backup> {
    let server = core.server(id)?;
    let world_only = scope == "world" && !server.unmanaged();
    let scope = if world_only { "world" } else { "full" };
    let mut busy = Busy::begin(core, id, "Backing up")?;
    let status = core.live(id, |l| l.status);
    if matches!(status, Status::Starting | Status::Stopping) {
        return Err("Wait for the server to finish starting or stopping".into());
    }
    let running = status == Status::Running;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let bid = new_id();
    let file = format!("{stamp}_{bid}.zip");
    let dir = core.backups_dir(id);
    let root = server.game_dir();
    if dir.starts_with(&root) {
        return Err("Backups cannot live inside the server folder".into());
    }
    if running {
        busy.step("Saving the world");
        if let Err(e) = pause_saving(core, id).await {
            resume_saving(core, id).await;
            if !server.unmanaged() {
                return Err(e);
            }
            // what a custom server is cannot be known, so it is copied as it stands
            core.log(
                id,
                "warn",
                "Saving could not be paused, so files in use may be missed or half written",
            );
        }
    }
    let (from, to, what) = (root.clone(), dir.join(&file), scope.to_string());
    let packed = tokio::task::spawn_blocking(move || {
        let r = pack(&from, &to, &what, |d, t| busy.progress("Backing up", d, t));
        (r, busy)
    })
    .await;
    if running {
        resume_saving(core, id).await;
    }
    let (size, mut busy) = packed.ctx("Backup failed")?;
    let size = size?;
    let name = name.trim();
    let backup = Backup {
        id: bid,
        file,
        name: if name.is_empty() {
            "Backup".into()
        } else {
            name.chars().take(80).collect()
        },
        created: now_ms(),
        size,
        folder: (root != server.dir).then_some(root),
        scope: scope.into(),
        kind: kind.into(),
    };
    let mut all = list_in(&dir)?;
    all.insert(0, backup.clone());
    let keep_auto = server.backups.keep.max(1) as usize;
    let mut gone = prune(&dir, &mut all, "auto", keep_auto);
    gone.extend(prune(&dir, &mut all, "safety", 3));
    save(&dir, &all)?;
    core.log(id, "you", format!("Backup \"{}\" created", backup.name));
    if let Some(base) = copy_base(core) {
        busy.step("Copying the backup");
        let (from, server, file) = (dir.join(&backup.file), server.clone(), backup.file.clone());
        let copied = tokio::task::spawn_blocking(move || {
            copy_to(&base, &server, &from, &file)?;
            drop_copies(&base, &server.id, &gone);
            Ok::<_, String>(())
        })
        .await
        .ctx("The copy failed")
        .and_then(|r| r);
        // the backup itself is safe, so this is a warning rather than a failure
        if let Err(e) = copied {
            core.log(id, "warn", format!("The backup was not copied: {e}"));
            core.alert(id, "has a backup that was not copied", e);
        }
    }
    let archive = dir.join(&backup.file).display().to_string();
    crate::scripts::fire(
        core,
        id,
        crate::config::Trigger::Backup,
        vec![("ADIT_BACKUP", archive)],
    );
    Ok(backup)
}

fn copy_base(core: &Core) -> Option<PathBuf> {
    Some(core.settings().backup_copy_dir)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

/// This server's folder among the copies. Found by id, so renaming the server keeps using it.
fn copy_folder(base: &Path, id: &str) -> Option<PathBuf> {
    let end = format!("-{id}");
    std::fs::read_dir(base)
        .ok()?
        .flatten()
        .find(|e| e.file_name().to_string_lossy().ends_with(&end) && e.path().is_dir())
        .map(|e| e.path())
}

fn copy_to(base: &Path, server: &Server, from: &Path, file: &str) -> R<()> {
    if base.starts_with(server.game_dir()) {
        return Err("Backup copies cannot live inside the server folder".into());
    }
    let folder = copy_folder(base, &server.id).unwrap_or_else(|| {
        let name: String = server
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || " -_".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        base.join(format!("{}-{}", name.trim(), server.id))
    });
    std::fs::create_dir_all(&folder).ctx("Could not make the folder for backup copies")?;
    // renamed into place, so a syncing folder never picks up half an archive
    let part = folder.join(format!("{file}.part"));
    let result = std::fs::copy(from, &part).and_then(|_| std::fs::rename(&part, folder.join(file)));
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.ctx("Could not copy it")
}

/// Removes only the named archives, so nothing else in the folder is ever touched.
fn drop_copies(base: &Path, id: &str, files: &[String]) {
    let Some(folder) = copy_folder(base, id) else {
        return;
    };
    for file in files {
        let _ = std::fs::remove_file(folder.join(file));
    }
}

/// Removes the oldest backups of one kind beyond `keep`, returning their files. `list` is newest first.
fn prune(dir: &Path, list: &mut Vec<Backup>, kind: &str, keep: usize) -> Vec<String> {
    let mut seen = 0;
    let mut gone = Vec::new();
    list.retain(|b| {
        if b.kind != kind {
            return true;
        }
        seen += 1;
        if seen <= keep {
            return true;
        }
        let kept = std::fs::remove_file(dir.join(&b.file)).is_err();
        if !kept {
            gone.push(b.file.clone());
        }
        kept
    });
    gone
}

/// The automatic backups to remove: those beyond `keep` and those older than `max_age_days`.
/// The newest one always stays. `list` is newest first.
fn expired(list: &[Backup], keep: u32, max_age_days: u32, now: i64) -> Vec<String> {
    let limit = i64::from(max_age_days) * 86_400_000;
    list.iter()
        .filter(|b| b.kind == "auto")
        .enumerate()
        .filter(|(n, b)| {
            *n > 0 && (*n >= keep.max(1) as usize || (limit > 0 && now - b.created > limit))
        })
        .map(|(_, b)| b.id.clone())
        .collect()
}

/// Removes automatic backups that are too many or too old, returning how many went.
pub fn prune_now(core: &Core, id: &str) -> R<usize> {
    let plan = core.server(id)?.backups;
    let dir = core.backups_dir(id);
    let mut all = list_in(&dir)?;
    let gone = expired(&all, plan.keep, plan.max_age_days, now_ms());
    let mut files = Vec::new();
    all.retain(|b| {
        if !gone.contains(&b.id) {
            return true;
        }
        let kept = std::fs::remove_file(dir.join(&b.file)).is_err();
        if !kept {
            files.push(b.file.clone());
        }
        kept
    });
    save(&dir, &all)?;
    if let Some(base) = copy_base(core) {
        drop_copies(&base, id, &files);
    }
    if !gone.is_empty() {
        core.log(id, "you", format!("Pruned {} old backups", gone.len()));
    }
    Ok(gone.len())
}

fn find(core: &Core, id: &str, bid: &str) -> R<(PathBuf, Backup)> {
    let dir = core.backups_dir(id);
    let backup = list_in(&dir)?
        .into_iter()
        .find(|b| b.id == bid)
        .ok_or("That backup no longer exists")?;
    Ok((dir, backup))
}

pub async fn restore(core: &Arc<Core>, id: &str, bid: &str) -> R<()> {
    let server = core.server(id)?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server before restoring".into());
    }
    let (dir, backup) = find(core, id, bid)?;
    let archive = dir.join(&backup.file);
    // pruning the safety copies must never remove the archive being restored
    let held = dir.join(format!("{}.restoring", backup.id));
    let _ = std::fs::remove_file(&held);
    std::fs::hard_link(&archive, &held)
        .or_else(|_| std::fs::copy(&archive, &held).map(|_| ()))
        .ctx("Could not read the backup")?;
    let result = async {
        if backup.scope == "full" || has_content(&server) {
            create(core, id, "Before restore", &backup.scope, "safety").await?;
        }
        let mut busy = Busy::begin(core, id, "Restoring")?;
        busy.step("Restoring");
        if core.live(id, |l| l.status != Status::Stopped) {
            return Err("Stop the server before restoring".to_string());
        }
        // back where it came from, even if the script no longer leads there
        let target = backup
            .folder
            .clone()
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| server.game_dir());
        let (from, to) = (held.clone(), target);
        tokio::task::spawn_blocking(move || unpack(&from, &to))
            .await
            .ctx("Restore failed")??;
        core.log(id, "you", format!("Restored \"{}\"", backup.name));
        Ok(())
    }
    .await;
    let _ = std::fs::remove_file(&held);
    result
}

pub fn delete(core: &Core, id: &str, bid: &str) -> R<()> {
    let (dir, backup) = find(core, id, bid)?;
    std::fs::remove_file(dir.join(&backup.file)).ctx("Could not delete the backup")?;
    if let Some(base) = copy_base(core) {
        drop_copies(&base, id, &[backup.file]);
    }
    let list = list_in(&dir)?;
    save(&dir, &list)
}

pub fn path(core: &Core, id: &str, bid: &str) -> R<PathBuf> {
    let (dir, backup) = find(core, id, bid)?;
    Ok(dir.join(backup.file))
}

/// Whether the clock, the weekday and the players allow an automatic backup right now.
pub fn allowed(
    plan: &crate::config::BackupPlan,
    now: chrono::DateTime<chrono::Local>,
    players: u32,
) -> bool {
    use chrono::{Datelike, Timelike};
    if !plan.days.is_empty() {
        let today = now.weekday().num_days_from_monday() as u8;
        if !plan.days.contains(&today) {
            return false;
        }
    }
    if let (Some(from), Some(to)) = (
        crate::schedule::parse_time(&plan.from),
        crate::schedule::parse_time(&plan.to),
    ) {
        let t = now.time().with_nanosecond(0).unwrap_or(now.time());
        let inside = if from < to {
            t >= from && t < to
        } else {
            t >= from || t < to
        };
        if !inside {
            return false;
        }
    }
    match plan.players.as_str() {
        "online" => players > 0,
        "empty" => players == 0,
        _ => true,
    }
}

/// Whether any file in the server folder is newer than `since`, ignoring Adit's own copies.
pub fn changed_since(dir: &Path, since: i64) -> bool {
    fn walk(dir: &Path, since: std::time::SystemTime) -> bool {
        let Ok(read) = std::fs::read_dir(dir) else {
            return false;
        };
        for entry in read.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if walk(&entry.path(), since) {
                    return true;
                }
            } else if meta.modified().is_ok_and(|m| m > since) {
                return true;
            }
        }
        false
    }
    let since = std::time::UNIX_EPOCH + Duration::from_millis(since.max(0) as u64);
    walk(dir, since)
}

pub async fn scheduler(core: Arc<Core>) {
    loop {
        sleep(Duration::from_secs(30)).await;
        for server in core.servers() {
            let plan = &server.backups;
            let prune_every = i64::from(plan.prune_hours) * 3_600_000;
            if prune_every > 0 && now_ms() - plan.last_prune >= prune_every {
                let _ = core.edit_server(&server.id, |s| s.backups.last_prune = now_ms());
                if let Err(e) = prune_now(&core, &server.id) {
                    core.log(&server.id, "err", format!("Pruning backups failed: {e}"));
                }
            }
            let every = i64::from(plan.every()) * 60_000;
            let due = every > 0 && now_ms() - plan.last_auto >= every;
            if !due || !server.installed || !has_content(&server) {
                continue;
            }
            let (ready, players) = core.live(&server.id, |l| {
                (
                    l.task.is_none() && matches!(l.status, Status::Running | Status::Stopped),
                    l.players.len() as u32,
                )
            });
            // not yet the right time: stay due, so it runs as soon as it is allowed
            if !ready || !allowed(plan, chrono::Local::now(), players) {
                continue;
            }
            // recorded first so a failing backup retries next interval, not every 30 seconds
            let previous = plan.last_auto;
            if core
                .edit_server(&server.id, |s| s.backups.last_auto = now_ms())
                .is_err()
            {
                continue;
            }
            if plan.only_changed && previous > 0 && !changed_since(&server.game_dir(), previous) {
                continue;
            }
            if let Err(e) = create(&core, &server.id, "Automatic backup", &plan.scope, "auto").await
            {
                core.log(&server.id, "err", format!("Automatic backup failed: {e}"));
                core.alert(&server.id, "was not backed up", e.clone());
                core.live(&server.id, |l| {
                    l.error = Some(format!("Automatic backup failed: {e}"))
                });
                core.changed();
            }
        }
    }
}

/// A backup taken after a clean stop, when the plan asks for one.
pub fn after_stop(core: &Arc<Core>, id: &str) {
    let Ok(server) = core.server(id) else { return };
    if !server.backups.on_stop || !has_content(&server) {
        return;
    }
    let (core, id, scope) = (core.clone(), id.to_string(), server.backups.scope);
    tokio::spawn(async move {
        // the stop is still being finished, so let it settle first
        sleep(Duration::from_secs(2)).await;
        if let Err(e) = create(&core, &id, "Backup after stop", &scope, "auto").await {
            core.log(&id, "err", format!("Backup after stop failed: {e}"));
            core.alert(&id, "was not backed up", e);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn copies_follow_the_server_and_only_the_named_files_go() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "a.zip", "a");
        write(tmp.path(), "copies/mine-abc/keep.txt", "mine");
        let base = tmp.path().join("copies");
        let mut server: Server = serde_json::from_value(serde_json::json!({
            "id": "abc", "name": "Renamed", "kind": "paper", "mcVersion": "1.21", "dir": "x",
            "jar": "server.jar", "javaMajor": 21, "memoryMb": 1024, "icon": "", "createdAt": 0
        }))
        .unwrap();
        server.dir = tmp.path().join("server");

        copy_to(&base, &server, &tmp.path().join("a.zip"), "a.zip").unwrap();
        assert!(base.join("mine-abc/a.zip").is_file());

        drop_copies(&base, "abc", &["a.zip".to_string()]);
        assert!(!base.join("mine-abc/a.zip").exists());
        assert!(base.join("mine-abc/keep.txt").is_file());
    }

    fn plan() -> crate::config::BackupPlan {
        crate::config::BackupPlan::default()
    }

    fn at(day: u32, h: u32, m: u32) -> chrono::DateTime<chrono::Local> {
        use chrono::TimeZone;
        // 2026-06-01 is a Monday
        chrono::Local
            .with_ymd_and_hms(2026, 6, day, h, m, 0)
            .earliest()
            .unwrap()
    }

    #[test]
    fn pruning_keeps_the_newest_and_drops_the_old() {
        let mk = |n: i64, kind: &str, days: i64| Backup {
            id: format!("b{n}"),
            file: String::new(),
            name: String::new(),
            created: 1_000_000_000_000 - days * 86_400_000,
            size: 0,
            scope: "full".into(),
            kind: kind.into(),
            folder: None,
        };
        let list = vec![
            mk(0, "auto", 0),
            mk(1, "manual", 1),
            mk(2, "auto", 2),
            mk(3, "auto", 9),
            mk(4, "auto", 20),
        ];
        let now = 1_000_000_000_000;
        assert_eq!(expired(&list, 10, 0, now), Vec::<String>::new());
        assert_eq!(expired(&list, 2, 0, now), vec!["b3", "b4"]);
        assert_eq!(expired(&list, 10, 7, now), vec!["b3", "b4"]);
        // the newest automatic backup is never pruned, even when it is old
        assert_eq!(expired(&list[4..], 1, 1, now), Vec::<String>::new());
    }

    #[test]
    fn weekdays_limit_when_a_backup_may_run() {
        let p = crate::config::BackupPlan {
            days: vec![0, 2],
            ..plan()
        };
        assert!(allowed(&p, at(1, 12, 0), 0));
        assert!(!allowed(&p, at(2, 12, 0), 0));
        assert!(allowed(&p, at(3, 12, 0), 0));
    }

    #[test]
    fn a_window_can_run_through_midnight() {
        let p = crate::config::BackupPlan {
            from: "22:00".into(),
            to: "06:00".into(),
            ..plan()
        };
        assert!(allowed(&p, at(1, 23, 30), 0));
        assert!(allowed(&p, at(2, 5, 59), 0));
        assert!(!allowed(&p, at(2, 6, 0), 0));
        assert!(!allowed(&p, at(2, 12, 0), 0));
        let day = crate::config::BackupPlan {
            from: "09:00".into(),
            to: "17:00".into(),
            ..plan()
        };
        assert!(allowed(&day, at(1, 9, 0), 0));
        assert!(!allowed(&day, at(1, 17, 0), 0));
    }

    #[test]
    fn player_rules_follow_who_is_online() {
        let online = crate::config::BackupPlan {
            players: "online".into(),
            ..plan()
        };
        let empty = crate::config::BackupPlan {
            players: "empty".into(),
            ..plan()
        };
        assert!(!allowed(&online, at(1, 12, 0), 0) && allowed(&online, at(1, 12, 0), 2));
        assert!(allowed(&empty, at(1, 12, 0), 0) && !allowed(&empty, at(1, 12, 0), 1));
    }

    #[test]
    fn old_hourly_plans_still_work() {
        let p = crate::config::BackupPlan {
            interval_hours: 3,
            ..plan()
        };
        assert_eq!(p.every(), 180);
        let p = crate::config::BackupPlan {
            interval_hours: 3,
            every_mins: 45,
            ..plan()
        };
        assert_eq!(p.every(), 45);
        assert!(!plan().automatic());
        assert!(crate::config::BackupPlan {
            on_stop: true,
            ..plan()
        }
        .automatic());
    }

    #[test]
    fn changes_are_found_by_modification_time() {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "world/level.dat", "x");
        assert!(changed_since(d.path(), 0));
        assert!(!changed_since(d.path(), now_ms() + 60_000));
    }

    #[test]
    fn full_backup_round_trips() {
        let d = tempfile::tempdir().unwrap();
        let server = d.path().join("s");
        write(&server, "world/level.dat", "v1");
        write(&server, "world/session.lock", "x");
        write(&server, "server.properties", "motd=one");
        write(&server, "logs/latest.log", "log");
        let zip = d.path().join("b.zip");
        pack(&server, &zip, "full", |_, _| {}).unwrap();

        write(&server, "world/level.dat", "v2");
        write(&server, "world/new-chunk", "n");
        write(&server, "server.properties", "motd=two");
        write(&server, "logs/latest.log", "newer");
        unpack(&zip, &server).unwrap();

        let read = |r: &str| std::fs::read_to_string(server.join(r)).unwrap();
        assert_eq!(read("world/level.dat"), "v1");
        assert_eq!(read("server.properties"), "motd=one");
        assert_eq!(read("logs/latest.log"), "newer");
        assert!(!server.join("world/new-chunk").exists());
        assert!(!server.join(".adit-old").exists());
        assert!(!server.join(".adit-restore").exists());
    }

    #[test]
    fn a_restore_left_unfinished_is_never_cleared_away() {
        let d = tempfile::tempdir().unwrap();
        let server = d.path().join("s");
        write(&server, "server.properties", "motd=one");
        let zip = d.path().join("b.zip");
        pack(&server, &zip, "full", |_, _| {}).unwrap();
        write(&server, ".adit-old/world/level.dat", "only copy");
        assert!(unpack(&zip, &server).is_err());
        assert_eq!(
            std::fs::read_to_string(server.join(".adit-old/world/level.dat")).unwrap(),
            "only copy"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_failed_restore_takes_away_what_it_brought_in() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tempfile::tempdir().unwrap();
        let server = d.path().join("s");
        write(&server, "a-new.txt", "from the backup");
        write(&server, "z-busy.txt", "old");
        let zip = d.path().join("b.zip");
        pack(&server, &zip, "full", |_, _| {}).unwrap();
        std::fs::remove_file(server.join("a-new.txt")).unwrap();

        // held open without sharing, so it cannot be moved aside
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(server.join("z-busy.txt"))
            .unwrap();
        assert!(unpack(&zip, &server).is_err());
        drop(held);
        assert!(!server.join("a-new.txt").exists());
        assert_eq!(
            std::fs::read_to_string(server.join("z-busy.txt")).unwrap(),
            "old"
        );
        assert!(!server.join(".adit-old").exists());
        assert!(!server.join(".adit-restore").exists());
    }

    #[test]
    fn world_backup_only_holds_worlds() {
        let d = tempfile::tempdir().unwrap();
        let server = d.path().join("s");
        write(&server, "server.properties", "level-name=home");
        let zip = d.path().join("b.zip");
        assert!(pack(&server, &zip, "world", |_, _| {}).is_err());
        write(&server, "home/level.dat", "w");
        write(&server, "plugins/a.jar", "p");
        pack(&server, &zip, "world", |_, _| {}).unwrap();
        let z = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        assert!(z.file_names().flatten().all(|n| n.starts_with("home")));
    }

    #[test]
    fn prune_keeps_newest_of_a_kind() {
        let d = tempfile::tempdir().unwrap();
        let mk = |n: i64, kind: &str| {
            write(d.path(), &format!("{n}.zip"), "z");
            Backup {
                id: n.to_string(),
                file: format!("{n}.zip"),
                name: "b".into(),
                created: n,
                size: 1,
                scope: "full".into(),
                kind: kind.into(),
                folder: None,
            }
        };
        let mut list = vec![mk(4, "auto"), mk(3, "manual"), mk(2, "auto"), mk(1, "auto")];
        prune(d.path(), &mut list, "auto", 2);
        assert_eq!(
            list.iter().map(|b| b.created).collect::<Vec<_>>(),
            [4, 3, 2]
        );
        assert!(!d.path().join("1.zip").exists());
    }
}
