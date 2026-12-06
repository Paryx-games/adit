//! Persisted panel configuration.

use crate::util::{write_atomic, Ctx, R};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Vanilla,
    Paper,
    Purpur,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
    /// An imported server whose software the panel cannot update.
    Custom,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Vanilla => "Vanilla",
            Kind::Paper => "Paper",
            Kind::Purpur => "Purpur",
            Kind::Fabric => "Fabric",
            Kind::Quilt => "Quilt",
            Kind::Forge => "Forge",
            Kind::NeoForge => "NeoForge",
            Kind::Custom => "Custom",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackupPlan {
    /// 0 turns automatic backups off.
    pub interval_hours: u32,
    /// How many automatic backups are kept.
    pub keep: u32,
    /// "full" or "world"
    pub scope: String,
    pub last_auto: i64,
}

impl Default for BackupPlan {
    fn default() -> Self {
        Self {
            interval_hours: 0,
            keep: 5,
            scope: "full".into(),
            last_auto: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub mc_version: String,
    #[serde(default)]
    pub build: String,
    pub dir: PathBuf,
    /// Jar file name relative to `dir`, or an `@argfile` for Forge style servers.
    pub jar: String,
    pub java_major: u32,
    /// Empty means pick automatically.
    #[serde(default)]
    pub java_path: String,
    pub memory_mb: u32,
    #[serde(default)]
    pub jvm_args: String,
    pub icon: String,
    #[serde(default)]
    pub public_address: String,
    #[serde(default)]
    pub auto_start: bool,
    #[serde(default)]
    pub auto_restart: bool,
    /// Live TPS and player data over a password protected RCON connection.
    #[serde(default = "yes")]
    pub monitoring: bool,
    #[serde(default)]
    pub imported: bool,
    /// False while the first download is running or after it failed.
    #[serde(default = "yes")]
    pub installed: bool,
    pub created_at: i64,
    #[serde(default)]
    pub backups: BackupPlan,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub default_memory_mb: u32,
    /// Where new servers are created. Empty means inside the app data folder.
    pub servers_dir: String,
    pub confirm_stop: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_memory_mb: 4096,
            servers_dir: String::new(),
            confirm_stop: false,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub servers: Vec<Server>,
    pub settings: Settings,
    /// Kept apart from `Settings` so it is never sent to the interface.
    #[serde(default)]
    pub curseforge_key: String,
}

impl Store {
    pub fn load(path: &Path) -> R<Self> {
        match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).ctx("panel.json is damaged"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Could not read panel.json: {e}")),
        }
    }

    pub fn save(&self, path: &Path) -> R<()> {
        let json = serde_json::to_vec_pretty(self).ctx("Could not encode config")?;
        write_atomic(path, &json)
    }

    pub fn get(&self, id: &str) -> R<&Server> {
        self.servers
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| "Server not found".to_string())
    }
}
