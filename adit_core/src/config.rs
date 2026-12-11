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

/// When Adit copies files between an imported server and the folder it came from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncPlan {
    /// Copy changes back to the original folder after the server stops cleanly.
    pub push_on_stop: bool,
    /// Copy changes from the original folder just before the server starts.
    pub pull_on_start: bool,
}

/// Several messages of the day that take turns. Minecraft only reads the message when the server
/// starts, so the one for the current window is written to `server.properties` ahead of every start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MotdPlan {
    pub enabled: bool,
    /// How long each message is used before the next one, in minutes.
    pub interval_min: u32,
    pub entries: Vec<String>,
    /// When the first message started, in milliseconds.
    pub anchor: i64,
}

/// A custom domain that players type instead of a tunnel's own address. It works through an SRV record
/// that points at the tunnel, so it has to be updated whenever the tunnel's address changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PublicPlan {
    /// The name players type, such as `mc.example.com`.
    pub domain: String,
    /// What the SRV record was last set to, so a changed tunnel can be told apart.
    pub target_host: String,
    pub target_port: u16,
    /// The tunnel moved and the record has not been updated yet.
    pub stale: bool,
    /// The record was looked up and leads to the target. Looked up again every time the service starts, so
    /// a value read from the file is not trusted.
    pub detected: bool,
}

/// Where an imported server was copied from. Adit never changes this folder unless a sync is asked for.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Origin {
    pub path: PathBuf,
    pub sync: SyncPlan,
    /// Milliseconds since the epoch of the last finished sync, or 0.
    pub last_sync: i64,
    /// What the last sync did, or why it failed.
    pub last_result: String,
}

impl Default for Origin {
    fn default() -> Self {
        Self {
            path: PathBuf::new(),
            sync: SyncPlan::default(),
            last_sync: 0,
            last_result: String::new(),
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
    /// Minutes between automatic backups. When 0, `interval_hours` is used, as older settings do.
    pub every_mins: u32,
    /// Weekdays automatic backups may run on, 0 is Monday. Empty means every day.
    pub days: Vec<u8>,
    /// Local `HH:MM` window automatic backups stay inside. Both empty means all day, and a window
    /// whose start is later than its end runs through midnight.
    pub from: String,
    pub to: String,
    /// "any", "online" (only while someone is playing) or "empty" (only while nobody is).
    pub players: String,
    /// Skip a backup when no file has changed since the last one.
    pub only_changed: bool,
    /// Also back up after the server stops cleanly.
    pub on_stop: bool,
    /// Hours between prunes of old automatic backups. 0 prunes only when a backup is made.
    pub prune_hours: u32,
    /// Automatic backups older than this many days are pruned. 0 keeps them for any age.
    pub max_age_days: u32,
    pub last_prune: i64,
}

impl BackupPlan {
    /// The minutes between automatic backups, 0 when they are off.
    pub fn every(&self) -> u32 {
        if self.every_mins > 0 {
            self.every_mins
        } else {
            self.interval_hours.saturating_mul(60)
        }
    }

    /// Whether any automatic backup can happen at all.
    pub fn automatic(&self) -> bool {
        self.every() > 0 || self.on_stop
    }
}

impl Default for BackupPlan {
    fn default() -> Self {
        Self {
            interval_hours: 0,
            keep: 5,
            scope: "full".into(),
            last_auto: 0,
            every_mins: 0,
            days: Vec::new(),
            from: String::new(),
            to: String::new(),
            players: "any".into(),
            only_changed: false,
            on_stop: false,
            prune_hours: 0,
            max_age_days: 0,
            last_prune: 0,
        }
    }
}

/// Stopping a server nobody is on, and starting it again when someone joins.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct SleepPlan {
    pub enabled: bool,
    pub after_mins: u32,
}

impl Default for SleepPlan {
    fn default() -> Self {
        Self {
            enabled: false,
            after_mins: 15,
        }
    }
}

/// What happens when a server stops without being asked to.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Recovery {
    pub enabled: bool,
    /// Seconds to wait before starting again. Grows with each attempt when `backoff` is on.
    pub delay_secs: u32,
    /// How many restarts are allowed inside `window_mins` before giving up.
    pub max_restarts: u32,
    pub window_mins: u32,
    pub backoff: bool,
    /// Also restart a server that stopped by itself with exit code 0 without being asked to.
    pub on_clean_exit: bool,
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            enabled: false,
            delay_secs: 5,
            max_restarts: 3,
            window_mins: 10,
            backoff: true,
            on_clean_exit: false,
        }
    }
}

impl Recovery {
    /// Keeps values inside what the runtime can honour.
    pub fn checked(mut self) -> R<Self> {
        if !(1..=3600).contains(&self.delay_secs) {
            return Err("The restart delay must be between 1 second and 1 hour".into());
        }
        if !(1..=50).contains(&self.max_restarts) {
            return Err("Allow between 1 and 50 restarts".into());
        }
        if !(1..=1440).contains(&self.window_mins) {
            return Err("The restart window must be between 1 minute and 24 hours".into());
        }
        self.enabled = self.enabled && self.max_restarts > 0;
        Ok(self)
    }
}

/// What a schedule does when it fires.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Restart,
    Start,
    Stop,
    Backup,
    Command,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Daily,
    Weekly,
    Every,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub action: Action,
    /// The console command for `Action::Command`.
    #[serde(default)]
    pub command: String,
    pub repeat: Repeat,
    /// Local time as `HH:MM`, for daily and weekly schedules.
    #[serde(default)]
    pub time: String,
    /// Weekdays for weekly schedules, 0 is Monday.
    #[serde(default)]
    pub days: Vec<u8>,
    /// Minutes between runs for `Repeat::Every`.
    #[serde(default)]
    pub every_mins: u32,
    /// Minutes before a restart or stop at which players are warned in chat.
    #[serde(default)]
    pub warn_mins: Vec<u32>,
    #[serde(default)]
    pub last_run: i64,
}

impl Schedule {
    pub fn checked(mut self) -> R<Self> {
        self.label = self.label.trim().to_string();
        if self.label.len() > 80 {
            return Err("Use a shorter name for the schedule".into());
        }
        match self.repeat {
            Repeat::Daily | Repeat::Weekly => {
                crate::schedule::parse_time(&self.time).ok_or("Use a time like 04:30")?;
            }
            Repeat::Every => {
                if !(5..=10_080).contains(&self.every_mins) {
                    return Err("Repeat every 5 minutes to 7 days".into());
                }
            }
        }
        if self.repeat == Repeat::Weekly {
            self.days.sort_unstable();
            self.days.dedup();
            if self.days.is_empty() || self.days.iter().any(|d| *d > 6) {
                return Err("Pick at least one day".into());
            }
        }
        if self.action == Action::Command {
            self.command = self.command.trim().trim_start_matches('/').to_string();
            if self.command.is_empty() || self.command.contains(['\n', '\r']) {
                return Err("Enter a single line command".into());
            }
        }
        if matches!(self.action, Action::Restart | Action::Stop) {
            self.warn_mins.retain(|m| (1..=120).contains(m));
            self.warn_mins.sort_unstable_by(|a, b| b.cmp(a));
            self.warn_mins.dedup();
            self.warn_mins.truncate(5);
        } else {
            self.warn_mins.clear();
        }
        Ok(self)
    }
}

/// Mapping of the game port on the router through UPnP.
#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Upnp {
    /// Open the game port on the router while the server runs.
    pub enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Bedrock {
    /// The port Bedrock players connect to. 0 is off.
    pub port: u16,
    /// The jars Adit added, so turning it off removes only those.
    pub files: Vec<String>,
    /// What `enforce-secure-profile` was before, to put back.
    pub secure_profile: String,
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
    /// Shown to players. Follows the playit tunnel on its own unless `public_custom` is on.
    #[serde(default)]
    pub public_address: String,
    /// The person typed their own address, so Adit leaves `public_address` alone.
    #[serde(default)]
    pub public_custom: bool,
    #[serde(default)]
    pub auto_start: bool,
    /// Replaced by `recovery`. Still read so older configuration keeps working.
    #[serde(default, skip_serializing)]
    pub auto_restart: bool,
    #[serde(default)]
    pub recovery: Recovery,
    #[serde(default)]
    pub sleep: SleepPlan,
    #[serde(default)]
    pub upnp: Upnp,
    #[serde(default)]
    pub schedules: Vec<Schedule>,
    /// Live TPS and player data over a password protected RCON connection.
    #[serde(default = "yes")]
    pub monitoring: bool,
    #[serde(default)]
    pub imported: bool,
    /// The folder an imported server was copied from. Absent for servers made by Adit.
    #[serde(default)]
    pub origin: Option<Origin>,
    #[serde(default)]
    pub public: PublicPlan,
    #[serde(default)]
    pub motd_rotation: MotdPlan,
    /// False while the first download is running or after it failed.
    #[serde(default = "yes")]
    pub installed: bool,
    pub created_at: i64,
    #[serde(default)]
    pub backups: BackupPlan,
    /// A script or command line that runs the server. When set, Adit only starts, stops and watches
    /// it: it installs nothing and never changes or deletes the folder's files.
    #[serde(default)]
    pub command: String,
    /// What is typed into a command server to stop it. Empty ends its processes instead.
    #[serde(default)]
    pub stop_command: String,
    /// Run the playit program kept beside a command server whenever that server runs.
    #[serde(default)]
    pub run_playit: bool,
    /// Where that program is, when it was pointed out rather than found.
    #[serde(default)]
    pub playit_path: String,
    /// Show that program in a terminal window instead of running it hidden inside Adit.
    #[serde(default)]
    pub playit_window: bool,
    #[serde(default)]
    pub bedrock: Bedrock,
    /// Programs run alongside this server, in its folder.
    #[serde(default)]
    pub scripts: Vec<Script>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub command: String,
    /// When it runs on its own. It can always be run by hand.
    #[serde(default)]
    pub when: Vec<Trigger>,
    /// Show it in a terminal window instead of running it hidden inside Adit.
    #[serde(default)]
    pub window: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Trigger {
    Start,
    Online,
    Stop,
    Crash,
    Restart,
    Backup,
    Join,
    Leave,
    /// One written by a newer Adit, which never fires here.
    #[serde(other)]
    Unknown,
}

impl Trigger {
    /// What a script finds in `ADIT_EVENT`.
    pub fn word(self) -> &'static str {
        match self {
            Trigger::Start => "start",
            Trigger::Online => "online",
            Trigger::Stop => "stop",
            Trigger::Crash => "crash",
            Trigger::Restart => "restart",
            Trigger::Backup => "backup",
            Trigger::Join => "join",
            Trigger::Leave => "leave",
            Trigger::Unknown => "unknown",
        }
    }
}

impl Server {
    pub fn external(&self) -> bool {
        !self.command.is_empty()
    }

    /// A custom server is only run: console, files and backups. Adit does not set it up, monitor it
    /// over RCON or look after its add-ons and worlds.
    pub fn unmanaged(&self) -> bool {
        self.external() || self.kind == Kind::Custom
    }

    /// Where the server itself runs. A command server's script often sits in a folder of its own and
    /// changes into the real one, which is where the settings and files are.
    pub fn game_dir(&self) -> PathBuf {
        let here = |d: &Path| d.join("server.properties").is_file();
        if !self.external() || here(&self.dir) {
            return self.dir.clone();
        }
        let script = self.dir.join(self.command.trim_matches('"'));
        let readable = script
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ["bat", "cmd", "ps1", "sh"].contains(&&*e.to_ascii_lowercase()))
            && script.metadata().is_ok_and(|m| m.len() < 64 * 1024);
        let text = readable
            .then(|| std::fs::read_to_string(&script).ok())
            .flatten()
            .unwrap_or_default();
        text.lines()
            .filter_map(|line| changes_into(line, &self.dir))
            .chain(self.dir.parent().map(Path::to_path_buf))
            .find(|d| here(d))
            .unwrap_or_else(|| self.dir.clone())
    }

    /// The playit program for a custom server: the one pointed out, or else one kept with it.
    pub fn playit_exe(&self) -> Option<PathBuf> {
        if !self.unmanaged() {
            return None;
        }
        let chosen = PathBuf::from(&self.playit_path);
        if chosen.is_file() {
            return Some(chosen);
        }
        [self.game_dir(), self.dir.clone()].iter().find_map(|dir| {
            let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
                .ok()?
                .flatten()
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                    name.starts_with("playit") && name.ends_with(".exe")
                })
                .map(|e| e.path())
                .collect();
            found.sort();
            found.into_iter().next()
        })
    }
}

/// The folder a script line changes into, with `%~dp0` and `$PSScriptRoot` meaning the script's own.
fn changes_into(line: &str, own: &Path) -> Option<PathBuf> {
    let line = line.trim().trim_start_matches('@');
    let lower = line.to_ascii_lowercase();
    let command = ["cd /d ", "cd ", "pushd ", "set-location "]
        .iter()
        .find(|c| lower.starts_with(**c))?;
    let here = format!("{}{}", own.display(), std::path::MAIN_SEPARATOR);
    let target = line[command.len()..]
        .trim()
        .trim_matches('"')
        .replace("%~dp0", &here)
        .replace("$PSScriptRoot", &here);
    std::path::absolute(own.join(target)).ok()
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
    /// Keep servers running after the window closes. Off stops the service with the last window.
    pub keep_running: bool,
    /// Start the service when you sign in to Windows. Needs `keep_running`.
    pub start_at_login: bool,
    /// Start servers that were running when the service died without a chance to stop them.
    pub restore_after_crash: bool,
    /// Run the playit agent whenever the service starts, if an account is linked.
    pub playit_autostart: bool,
    pub check_updates: bool,
    /// Size at which Adit's own copy of a console log starts a new file, in MB. 0 never rotates.
    pub log_file_mb: u32,
    /// How many of those files are kept per server.
    pub log_files: u32,
    /// Largest total size of a server's own `logs` folder, in MB. 0 never deletes anything.
    pub server_log_mb: u32,
    /// A second folder new backups are copied to, for example one that syncs online. Empty is off.
    pub backup_copy_dir: String,
    /// The tab a server is first opened on. The interface falls back to the overview.
    pub server_tab: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            default_memory_mb: 4096,
            servers_dir: String::new(),
            confirm_stop: false,
            keep_running: true,
            start_at_login: false,
            restore_after_crash: true,
            playit_autostart: false,
            check_updates: true,
            log_file_mb: 10,
            log_files: 5,
            server_log_mb: 200,
            backup_copy_dir: String::new(),
            server_tab: "overview".into(),
        }
    }
}

impl Settings {
    pub fn checked(mut self) -> R<Self> {
        if self.log_file_mb > 1024 || self.server_log_mb > 100_000 {
            return Err("That log size is too large".into());
        }
        if !(1..=100).contains(&self.log_files) {
            return Err("Keep between 1 and 100 log files".into());
        }
        self.backup_copy_dir = self.backup_copy_dir.trim().to_string();
        if !self.backup_copy_dir.is_empty() && !Path::new(&self.backup_copy_dir).is_absolute() {
            return Err("Choose a whole folder path for the backup copies".into());
        }
        const TABS: [&str; 9] = [
            "overview", "console", "players", "content", "worlds", "files", "backups", "access",
            "options",
        ];
        if !TABS.contains(&self.server_tab.as_str()) {
            self.server_tab = "overview".into();
        }
        // signing in starts the service on its own, so it has to be allowed to outlive the window
        if self.start_at_login {
            self.keep_running = true;
        }
        Ok(self)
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
    /// Holds the webhook links, which are secret, so it stays out of `Settings` too.
    #[serde(default)]
    pub discord: crate::discord::Config,
}

impl Store {
    pub fn load(path: &Path) -> R<Self> {
        let mut store: Self = match std::fs::read(path) {
            Ok(bytes) => serde_json::from_slice(&bytes).ctx("panel.json is damaged")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("Could not read panel.json: {e}")),
        };
        for server in &mut store.servers {
            // the old on/off switch becomes the new recovery plan with its defaults
            if server.auto_restart {
                server.recovery.enabled = true;
                server.auto_restart = false;
            }
            server.public.detected = false;
            // an address typed in before the override existed stays, as an override
            if !server.public_address.is_empty()
                && !server.public_custom
                && !crate::playit::is_playit_address(&server.public_address)
            {
                server.public_custom = true;
            }
        }
        Ok(store)
    }

    /// Loads `panel.json`, keeping a damaged file for recovery instead of overwriting it.
    pub fn load_or_recover(root: &Path) -> R<Self> {
        let file = root.join("panel.json");
        match Self::load(&file) {
            Ok(store) => Ok(store),
            Err(e) => {
                let keep = root.join(format!("panel.damaged-{}.json", crate::util::now_ms()));
                std::fs::rename(&file, &keep).ctx("Could not set the damaged panel.json aside")?;
                eprintln!("{e}. Moved it to {}", keep.display());
                Ok(Self::default())
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_typed_before_the_override_existed_becomes_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("panel.json");
        let server = |id: &str, address: &str| {
            format!(
                r#"{{"id":"{id}","name":"A","kind":"paper","mcVersion":"1.21","dir":"C:/x","jar":"server.jar",
                "javaMajor":21,"memoryMb":2048,"icon":"","publicAddress":"{address}","createdAt":1}}"#
            )
        };
        std::fs::write(
            &file,
            format!(
                r#"{{"servers":[{},{}],"settings":{{"defaultMemoryMb":2048}}}}"#,
                server("own", "play.example.net"),
                server("tunnel", "quick-fox.joinmc.link:12345")
            ),
        )
        .unwrap();
        let store = Store::load(&file).unwrap();
        assert!(store.get("own").unwrap().public_custom);
        assert!(!store.get("tunnel").unwrap().public_custom);
    }

    #[test]
    fn an_old_config_still_loads_and_keeps_auto_restart() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("panel.json");
        std::fs::write(
            &file,
            r#"{"servers":[{"id":"a","name":"A","kind":"paper","mcVersion":"1.21","dir":"C:/x",
            "jar":"server.jar","javaMajor":21,"memoryMb":2048,"icon":"","autoRestart":true,
            "createdAt":1}],"settings":{"defaultMemoryMb":2048}}"#,
        )
        .unwrap();
        let store = Store::load(&file).unwrap();
        let server = &store.servers[0];
        assert!(server.recovery.enabled);
        assert!(!server.auto_restart);
        assert!(server.schedules.is_empty());
        // settings added later fall back to their defaults
        assert!(store.settings.keep_running);
        assert_eq!(store.settings.log_files, 5);
    }

    #[test]
    fn a_damaged_config_is_set_aside_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("panel.json"), b"{ nope").unwrap();
        let store = Store::load_or_recover(dir.path()).unwrap();
        assert!(store.servers.is_empty());
        let kept = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(Result::ok)
            .any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("panel.damaged-")
            });
        assert!(kept);
    }

    #[test]
    fn recovery_limits_are_enforced() {
        assert!(Recovery::default().checked().is_ok());
        assert!(Recovery {
            delay_secs: 0,
            ..Recovery::default()
        }
        .checked()
        .is_err());
        assert!(Recovery {
            max_restarts: 0,
            ..Recovery::default()
        }
        .checked()
        .is_err());
        assert!(Recovery {
            window_mins: 5000,
            ..Recovery::default()
        }
        .checked()
        .is_err());
    }

    #[test]
    fn signing_in_forces_the_service_to_stay_running() {
        let s = Settings {
            start_at_login: true,
            keep_running: false,
            ..Settings::default()
        };
        assert!(s.checked().unwrap().keep_running);
        assert!(Settings {
            log_files: 0,
            ..Settings::default()
        }
        .checked()
        .is_err());
    }

    #[test]
    fn schedules_are_validated() {
        let base = Schedule {
            id: "s".into(),
            label: " Nightly ".into(),
            enabled: true,
            action: Action::Restart,
            command: String::new(),
            repeat: Repeat::Daily,
            time: "04:00".into(),
            days: vec![],
            every_mins: 0,
            warn_mins: vec![1, 10, 5, 5, 999],
            last_run: 0,
        };
        let ok = base.clone().checked().unwrap();
        assert_eq!(ok.label, "Nightly");
        assert_eq!(ok.warn_mins, [10, 5, 1]);
        assert!(Schedule {
            time: "25:00".into(),
            ..base.clone()
        }
        .checked()
        .is_err());
        assert!(Schedule {
            repeat: Repeat::Weekly,
            ..base.clone()
        }
        .checked()
        .is_err());
        assert!(Schedule {
            repeat: Repeat::Every,
            every_mins: 1,
            ..base.clone()
        }
        .checked()
        .is_err());
        let cmd = Schedule {
            action: Action::Command,
            command: "/say hi".into(),
            ..base.clone()
        };
        assert_eq!(cmd.checked().unwrap().command, "say hi");
        let multi = Schedule {
            action: Action::Command,
            command: "a\nb".into(),
            ..base
        };
        assert!(multi.checked().is_err());
    }
}
