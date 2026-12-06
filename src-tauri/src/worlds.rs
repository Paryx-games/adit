//! The worlds inside a server folder: listing, generating, switching and removing them.

use crate::config::Server;
use crate::core::{Busy, Core, Status};
use crate::util::{valid_file_name, Ctx, R};
use crate::{nbt, props};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Folders the server uses for other things.
const RESERVED: [&str; 8] = [
    "cache",
    "config",
    "crash-reports",
    "libraries",
    "logs",
    "mods",
    "plugins",
    "versions",
];

#[derive(Serialize)]
pub struct World {
    pub name: String,
    pub active: bool,
    /// False until the server has started with it once.
    pub generated: bool,
    pub size: u64,
    pub modified: i64,
    pub version: String,
    pub seed: String,
    pub hardcore: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorld {
    pub name: String,
    pub seed: String,
    pub level_type: String,
    pub generator_settings: String,
    pub structures: bool,
    pub hardcore: bool,
    pub gamemode: String,
    pub difficulty: String,
}

/// A world and the separate dimension folders Bukkit servers keep beside it.
fn folders(dir: &Path, name: &str) -> Vec<PathBuf> {
    ["", "_nether", "_the_end"]
        .iter()
        .map(|s| dir.join(format!("{name}{s}")))
        .filter(|p| p.is_dir())
        .collect()
}

fn size(paths: &[PathBuf]) -> u64 {
    paths
        .iter()
        .flat_map(|p| walkdir::WalkDir::new(p).into_iter().flatten())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

fn describe(dir: &Path, name: &str, active: &str) -> World {
    let level = dir.join(name).join("level.dat");
    let file = nbt::read_file(&level).unwrap_or(Value::Null);
    let data = &file["Data"];
    // newer versions keep the seed in a file of its own
    let separate = ["dimensions/minecraft/overworld/data", "data"]
        .iter()
        .map(|d| {
            dir.join(name)
                .join(d)
                .join("minecraft/world_gen_settings.dat")
        })
        .find_map(|p| nbt::read_file(&p).ok())
        .unwrap_or(Value::Null);
    let seed = [
        &data["WorldGenSettings"]["seed"],
        &data["RandomSeed"],
        &separate["data"]["seed"],
    ]
    .iter()
    .find_map(|v| match v {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        _ => None,
    })
    .unwrap_or_default();
    World {
        name: name.into(),
        active: name == active,
        generated: level.is_file(),
        size: size(&folders(dir, name)),
        modified: level
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as i64),
        version: data["Version"]["Name"].as_str().unwrap_or("").into(),
        seed,
        hardcore: data["hardcore"]
            .as_i64()
            .or_else(|| data["difficulty_settings"]["hardcore"].as_i64())
            == Some(1),
    }
}

pub fn list(dir: &Path) -> R<Vec<World>> {
    let active = props::level_name(dir);
    let mut names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .flatten()
            .filter(|e| e.path().join("level.dat").is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(format!("Could not read the server folder: {e}")),
    };
    // dimension folders belong to their world
    let all = names.clone();
    names.retain(|n| {
        !["_nether", "_the_end"].iter().any(|s| {
            n.strip_suffix(s)
                .is_some_and(|b| all.iter().any(|a| a == b))
        })
    });
    if !names.contains(&active) {
        names.push(active.clone());
    }
    names.sort_by_key(|n| (*n != active, n.to_lowercase()));
    Ok(names.iter().map(|n| describe(dir, n, &active)).collect())
}

/// Worlds may only change while the server is stopped.
fn locked(core: &Arc<Core>, id: &str, label: &str) -> R<(Server, Busy)> {
    let server = core.server(id)?;
    let busy = Busy::begin(core, id, label)?;
    if core.live(id, |l| l.status != Status::Stopped) {
        return Err("Stop the server first".into());
    }
    Ok((server, busy))
}

fn new_name<'a>(dir: &Path, name: &'a str) -> R<&'a str> {
    let name = name.trim();
    valid_file_name(name)?;
    if name.chars().count() > 40 || RESERVED.iter().any(|r| r.eq_ignore_ascii_case(name)) {
        return Err("Pick a different world name".into());
    }
    if dir.join(name).exists() {
        return Err(format!("There is already a folder called {name}"));
    }
    Ok(name)
}

/// A usable name for an imported world, numbered if the wanted one is taken.
pub fn free_name(dir: &Path, wanted: &str) -> R<String> {
    let base: String = wanted.trim().chars().take(36).collect();
    let base = base.trim_end_matches(['.', ' ']);
    let base = if valid_file_name(base).is_ok() {
        base
    } else {
        "imported-world"
    };
    (1..100)
        .map(|n| match n {
            1 => base.to_string(),
            n => format!("{base}-{n}"),
        })
        .find(|name| new_name(dir, name).is_ok())
        .ok_or_else(|| "Could not find a free world name".to_string())
}

fn existing<'a>(dir: &Path, name: &'a str) -> R<&'a str> {
    valid_file_name(name)?;
    if !dir.join(name).join("level.dat").is_file() {
        return Err(format!("There is no world called {name}"));
    }
    Ok(name)
}

fn set(dir: &Path, values: &[(&str, String)]) -> R<()> {
    let map: BTreeMap<String, String> = values
        .iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect();
    props::update(dir, &map)
}

/// Points the server at a new, empty world. It is generated on the next start.
pub fn create(core: &Arc<Core>, id: &str, w: NewWorld) -> R<()> {
    let (server, _busy) = locked(core, id, "Creating world")?;
    let name = new_name(&server.dir, &w.name)?;
    let one_line = |s: &str| s.replace(['\r', '\n'], " ");
    let settings = if w.generator_settings.trim().is_empty() {
        "{}".to_string()
    } else {
        serde_json::from_str::<Value>(&w.generator_settings)
            .ctx("The generator settings are not valid JSON")?
            .to_string()
    };
    set(
        &server.dir,
        &[
            ("level-name", name.to_string()),
            ("level-seed", one_line(&w.seed)),
            ("level-type", one_line(&w.level_type)),
            ("generator-settings", settings),
            ("generate-structures", w.structures.to_string()),
            ("hardcore", w.hardcore.to_string()),
            ("gamemode", one_line(&w.gamemode)),
            ("difficulty", one_line(&w.difficulty)),
        ],
    )?;
    core.log(
        id,
        "you",
        format!("World {name} will be generated on the next start"),
    );
    Ok(())
}

pub fn activate(core: &Arc<Core>, id: &str, name: &str) -> R<()> {
    let (server, _busy) = locked(core, id, "Switching world")?;
    existing(&server.dir, name)?;
    set(&server.dir, &[("level-name", name.to_string())])
}

pub fn duplicate(core: &Arc<Core>, id: &str, name: &str, copy: &str) -> R<()> {
    let (server, _busy) = locked(core, id, "Copying world")?;
    existing(&server.dir, name)?;
    let copy = new_name(&server.dir, copy)?;
    for source in folders(&server.dir, name) {
        let suffix = source
            .file_name()
            .and_then(|f| f.to_str())
            .and_then(|f| f.strip_prefix(name))
            .unwrap_or("");
        let target = server.dir.join(format!("{copy}{suffix}"));
        for entry in walkdir::WalkDir::new(&source) {
            let entry = entry.ctx("Could not read the world")?;
            let to = target.join(entry.path().strip_prefix(&source).ctx("Bad path")?);
            if entry.file_type().is_dir() {
                std::fs::create_dir_all(&to).ctx("Could not copy the world")?;
            } else if entry.file_type().is_file() && entry.file_name() != "session.lock" {
                std::fs::copy(entry.path(), &to).ctx("Could not copy the world")?;
            }
        }
    }
    Ok(())
}

/// Moves a world to the Recycle Bin.
pub fn delete(core: &Arc<Core>, id: &str, name: &str) -> R<()> {
    let (server, _busy) = locked(core, id, "Deleting world")?;
    existing(&server.dir, name)?;
    if name == props::level_name(&server.dir) {
        return Err("Switch to another world before deleting this one".into());
    }
    trash::delete_all(folders(&server.dir, name)).ctx("Could not move the world to the Recycle Bin")
}

fn dimension_folders(dir: &Path, name: &str, part: &str) -> R<Vec<PathBuf>> {
    let world = dir.join(name);
    let paths = match part {
        "nether" => vec![
            world.join("DIM-1"),
            world.join("dimensions/minecraft/the_nether"),
            dir.join(format!("{name}_nether")),
        ],
        "end" => vec![
            world.join("DIM1"),
            world.join("dimensions/minecraft/the_end"),
            dir.join(format!("{name}_the_end")),
        ],
        "all" => folders(dir, name),
        _ => return Err("Nothing to reset".into()),
    };
    Ok(paths.into_iter().filter(|p| p.is_dir()).collect())
}

/// Throws away a world or one of its dimensions so it generates again.
pub fn reset(core: &Arc<Core>, id: &str, name: &str, part: &str) -> R<()> {
    let (server, _busy) = locked(core, id, "Resetting")?;
    existing(&server.dir, name)?;
    let paths = dimension_folders(&server.dir, name, part)?;
    if paths.is_empty() {
        return Err("That part has not been generated yet".into());
    }
    trash::delete_all(paths).ctx("Could not move it to the Recycle Bin")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_worlds_with_the_pending_one_first() {
        let d = tempfile::tempdir().unwrap();
        for n in ["world", "world_nether", "creative"] {
            std::fs::create_dir(d.path().join(n)).unwrap();
            std::fs::write(d.path().join(n).join("level.dat"), b"x").unwrap();
        }
        std::fs::write(d.path().join("server.properties"), "level-name=fresh\n").unwrap();
        let w = list(d.path()).unwrap();
        let names: Vec<&str> = w.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["fresh", "creative", "world"]);
        assert!(w[0].active && !w[0].generated);
        assert!(new_name(d.path(), "world").is_err());
        assert!(new_name(d.path(), "Plugins").is_err());
        assert!(new_name(d.path(), "../x").is_err());
        assert_eq!(
            dimension_folders(d.path(), "world", "all").unwrap().len(),
            2
        );
    }
}
