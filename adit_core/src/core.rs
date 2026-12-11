//! Shared application state and the snapshots sent to the interface.

use crate::config::{Kind, Server, Settings, Store};
use crate::diagnose::Problem;
use crate::events::Events;
use crate::java;
use crate::props;
use crate::util::{now_ms, R};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::{mpsc, oneshot, Notify};

pub const CONSOLE_LIMIT: usize = 3000;
/// Five minutes at two samples a second.
pub const HISTORY_LIMIT: usize = 600;

#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Stopped,
    Starting,
    Running,
    Stopping,
}

#[derive(Clone, Debug, Serialize)]
pub struct Line {
    pub seq: u64,
    pub t: i64,
    pub level: &'static str,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub name: String,
    pub uuid: String,
    pub joined_at: i64,
    pub dimension: String,
    /// Where the connection came from, in words: this computer, the local network, a tunnel or a direct address.
    pub from: String,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Sample {
    pub t: i64,
    /// Resident memory of the server process in MB.
    pub mem: f32,
    /// Percent of the whole machine.
    pub cpu: f32,
    pub tps: Option<f32>,
    pub mspt: Option<f32>,
    pub players: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Task {
    pub label: String,
    /// 0 to 1, absent while the length is unknown.
    pub progress: Option<f32>,
}

#[derive(Default)]
pub struct Live {
    pub status: Status,
    /// Increments on every launch so stale background tasks can tell they are stale.
    pub run: u64,
    pub pid: Option<u32>,
    pub started_at: Option<i64>,
    pub console: VecDeque<Line>,
    pub seq: u64,
    pub players: BTreeMap<String, Player>,
    pub uuids: HashMap<String, String>,
    /// Where each player who is joining connected from, kept from their login line until they join.
    pub origins: HashMap<String, String>,
    pub stdin: Option<mpsc::UnboundedSender<String>>,
    pub kill: Option<Arc<Notify>>,
    pub history: VecDeque<Sample>,
    pub tps: Option<f32>,
    pub mspt: Option<f32>,
    /// Set once a running server turns out not to know `tick query`.
    pub no_tick_query: bool,
    /// Dropping this ends the playit that was started with the server.
    pub companion: Option<oneshot::Sender<()>>,
    /// What that playit has printed, newest last.
    pub companion_log: VecDeque<String>,
    pub stop_requested: bool,
    pub crashes: Vec<i64>,
    pub task: Option<Task>,
    pub error: Option<String>,
    /// Why the last run failed, where Adit can tell.
    pub problem: Option<Problem>,
    /// This run is a developer test, so nothing may be done to the server on its account.
    pub faked: bool,
    /// The console line count when this run began, so older runs are not read again.
    pub run_seq: u64,
    /// Console replies someone is waiting for, by the start of the message.
    pub waiting: Vec<(String, oneshot::Sender<String>)>,
    /// Since when a running server has had nobody online.
    pub empty_since: Option<i64>,
    /// Seconds before Minecraft pauses this run when empty, once read: None inside when it never does.
    pub pause_after: Option<Option<i64>>,
    /// Minecraft has paused the server because nobody is on.
    pub paused: bool,
    /// The stop under way is to put the server to sleep.
    pub to_sleep: bool,
    /// Listening on the port to wake the server, while it sleeps.
    pub sleeper: Option<crate::sleep::Sleeper>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    #[serde(flatten)]
    pub server: Server,
    pub kind_label: &'static str,
    /// Only run by Adit, so the interface leaves out what it would manage.
    pub unmanaged: bool,
    pub status: Status,
    pub port: u16,
    pub max_players: u32,
    pub players: Vec<Player>,
    pub started_at: Option<i64>,
    pub eula: bool,
    pub task: Option<Task>,
    pub error: Option<String>,
    pub problem: Option<Problem>,
    pub last: Option<Sample>,
    /// Why TPS can never be read for this server, if it cannot.
    pub tps_note: Option<String>,
    /// Why tick time can never be read.
    pub mspt_note: Option<String>,
    /// Where the playit program for a command server is, if one is known.
    pub playit_exe: Option<String>,
    /// The playit started with this server is still open.
    pub playit_running: bool,
    /// Stopped to save memory, and woken when someone joins.
    pub sleeping: bool,
    /// Running, but paused by Minecraft because nobody is on.
    pub paused: bool,
    /// Seconds with nobody on before Minecraft pauses the server, when its version and settings do.
    pub pause_after: Option<i64>,
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub servers: Vec<View>,
    pub settings: Settings,
}

pub struct Core {
    pub root: PathBuf,
    pub events: Events,
    pub http: reqwest::Client,
    store: Mutex<Store>,
    live: Mutex<HashMap<String, Live>>,
    pub javas: Mutex<Option<Vec<java::Runtime>>>,
    pub job: crate::job::Job,
    /// Servers that should be running. What is left here after a crash gets restored.
    desired: Mutex<HashSet<String>>,
    /// Interfaces currently connected to the service.
    pub clients: AtomicUsize,
    /// Asked for once the service should exit.
    pub shutdown: Notify,
    pub logs: crate::logs::Logs,
    /// Ports opened on the router, by server, and whether UDP was opened too.
    pub mappings: Mutex<HashMap<String, Vec<(u16, bool)>>>,
    pub started_at: i64,
    /// A developer test waiting for the next server start.
    pub fault: Mutex<Option<&'static str>>,
    pub runs: crate::scripts::Runs,
    pub history: crate::history::Book,
    pub discord: crate::discord::Queue,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // a panic elsewhere must not take the whole panel down with it
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Core {
    pub fn new(root: PathBuf, store: Store) -> Self {
        let desired = crate::recovery::load_desired(&root);
        let logs = crate::logs::Logs::new(root.join("logs"));
        let history = crate::history::Book::load(root.join("history"));
        logs.configure(&store.settings);
        Self {
            fault: Mutex::new(None),
            runs: Default::default(),
            history,
            discord: Default::default(),
            logs,
            root,
            events: Events::new(),
            http: crate::download::client(),
            store: Mutex::new(store),
            live: Mutex::new(HashMap::new()),
            javas: Mutex::new(None),
            job: crate::job::Job::new(),
            desired: Mutex::new(desired),
            clients: AtomicUsize::new(0),
            shutdown: Notify::new(),
            mappings: Mutex::new(HashMap::new()),
            started_at: now_ms(),
        }
    }

    /// Servers recorded as running when the previous service ended without stopping them.
    pub fn desired(&self) -> Vec<String> {
        let mut ids: Vec<String> = lock(&self.desired).iter().cloned().collect();
        ids.sort();
        ids
    }

    pub fn is_wanted(&self, id: &str) -> bool {
        lock(&self.desired).contains(id)
    }

    pub fn want_running(&self, id: &str, wanted: bool) {
        let changed = {
            let mut set = lock(&self.desired);
            if wanted {
                set.insert(id.to_string())
            } else {
                set.remove(id)
            }
        };
        if changed {
            crate::recovery::save_desired(&self.root, &self.desired());
        }
    }

    pub fn java_dir(&self) -> PathBuf {
        self.root.join("java")
    }

    pub fn servers_dir(&self) -> PathBuf {
        let custom = lock(&self.store).settings.servers_dir.clone();
        if custom.trim().is_empty() {
            self.root.join("servers")
        } else {
            PathBuf::from(custom)
        }
    }

    pub fn backups_dir(&self, id: &str) -> PathBuf {
        self.root.join("backups").join(id)
    }

    pub fn server(&self, id: &str) -> R<Server> {
        lock(&self.store).get(id).cloned()
    }

    pub fn servers(&self) -> Vec<Server> {
        lock(&self.store).servers.clone()
    }

    pub fn settings(&self) -> Settings {
        lock(&self.store).settings.clone()
    }

    pub fn discord_config(&self) -> crate::discord::Config {
        lock(&self.store).discord.clone()
    }

    pub fn curseforge_key(&self) -> Option<String> {
        Some(lock(&self.store).curseforge_key.clone()).filter(|k| !k.is_empty())
    }

    /// Changes the configuration, saves it and tells the interface.
    pub fn edit<T>(&self, f: impl FnOnce(&mut Store) -> R<T>) -> R<T> {
        let out = {
            let mut store = lock(&self.store);
            let mut next = store.clone();
            let out = f(&mut next).inspect_err(|e| dev!("config", "change refused: {e}"))?;
            next.save(&self.root.join("panel.json"))
                .inspect_err(|e| dev!("config", "could not write panel.json: {e}"))?;
            dev!("config", "saved panel.json");
            self.logs.configure(&next.settings);
            *store = next;
            out
        };
        self.changed();
        Ok(out)
    }

    pub fn edit_server(&self, id: &str, f: impl FnOnce(&mut Server)) -> R<()> {
        self.edit(|s| {
            let server = s
                .servers
                .iter_mut()
                .find(|s| s.id == id)
                .ok_or("Server not found")?;
            f(server);
            Ok(())
        })
    }

    /// Runs `f` on the runtime state of a server. Never call back into `Core` from inside.
    pub fn live<T>(&self, id: &str, f: impl FnOnce(&mut Live) -> T) -> T {
        f(lock(&self.live).entry(id.to_string()).or_default())
    }

    pub fn forget(&self, id: &str) {
        lock(&self.live).remove(id);
    }

    pub fn running(&self) -> Vec<String> {
        lock(&self.live)
            .iter()
            .filter(|(_, l)| l.status != Status::Stopped)
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Whether quitting now would interrupt a server or a file operation.
    pub fn active(&self) -> bool {
        lock(&self.live)
            .values()
            .any(|l| l.status != Status::Stopped || l.task.is_some())
            || crate::scripts::any_running(self)
    }

    pub fn view(&self, server: Server) -> View {
        let game = server.game_dir();
        let port = props::port(&game);
        let max_players = props::max_players(&game);
        let eula = props::eula_accepted(&game);
        let pause_after = crate::sleep::pause_after(&game, &server.mc_version);
        let playit_exe = server.playit_exe().map(|p| p.display().to_string());
        let kind_label = if server.external() {
            "Script"
        } else {
            server.kind.label()
        };
        let id = server.id.clone();
        self.live(&id, |l| View {
            unmanaged: server.unmanaged(),
            tps_note: timing_note(&server, l.no_tick_query, true),
            mspt_note: timing_note(&server, l.no_tick_query, false),
            server,
            kind_label,
            status: l.status,
            port,
            max_players,
            players: l.players.values().cloned().collect(),
            started_at: l.started_at,
            eula,
            task: l.task.clone(),
            error: l.error.clone(),
            problem: l.problem.clone(),
            last: l.history.back().copied(),
            playit_exe,
            playit_running: l.companion.as_ref().is_some_and(|c| !c.is_closed()),
            sleeping: l.sleeper.is_some(),
            paused: l.paused && l.status == Status::Running,
            pause_after,
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            servers: self.servers().into_iter().map(|s| self.view(s)).collect(),
            settings: self.settings(),
        }
    }

    pub fn changed(&self) {
        self.events.emit("state", self.snapshot());
    }

    /// Something that happened on its own and that the person should hear about, even with the
    /// window closed. `what` completes the server's name.
    pub fn alert(&self, id: &str, what: &str, body: impl Into<String>) {
        let Ok(server) = self.server(id) else { return };
        self.events.emit(
            "alert",
            serde_json::json!({
                "id": id,
                "title": format!("{} {what}", server.name),
                "body": body.into(),
            }),
        );
    }

    pub fn log(&self, id: &str, level: &'static str, text: impl Into<String>) {
        let line = self.live(id, |l| {
            l.seq += 1;
            let line = Line {
                seq: l.seq,
                t: now_ms(),
                level,
                text: text.into(),
            };
            l.console.push_back(line.clone());
            while l.console.len() > CONSOLE_LIMIT {
                l.console.pop_front();
            }
            line
        });
        self.logs.append(id, &line);
        self.events
            .emit("console", serde_json::json!({ "id": id, "line": line }));
    }

    pub fn players_changed(&self, id: &str) {
        let (players, faked): (Vec<Player>, bool) = self.live(id, |l| {
            if l.players.is_empty() {
                if l.status == Status::Running {
                    l.empty_since.get_or_insert_with(now_ms);
                }
            } else {
                l.empty_since = None;
                l.paused = false;
            }
            (l.players.values().cloned().collect(), l.faked)
        });
        if !faked {
            let online: Vec<(String, String)> = players
                .iter()
                .map(|p| (p.name.clone(), p.uuid.clone()))
                .collect();
            let (joined, left) = self.history.sync(id, &online);
            let count = format!("**Online now:** {}", online.len());
            for name in joined {
                crate::discord::notify(
                    self,
                    id,
                    crate::discord::Event::Joined,
                    &name,
                    vec![count.clone()],
                );
            }
            for name in left {
                crate::discord::notify(
                    self,
                    id,
                    crate::discord::Event::Left,
                    &name,
                    vec![count.clone()],
                );
            }
        }
        self.events.emit(
            "players",
            serde_json::json!({ "id": id, "players": players }),
        );
    }
}

/// Whether the game version has `tick query`, added in 1.20.3. Unknown versions give `None`.
fn has_tick_query(version: &str) -> Option<bool> {
    let mut parts = version
        .split(['.', '-', ' '])
        .map(|p| p.parse::<u32>().ok());
    let major = parts.next()??;
    let minor = parts.next()??;
    let patch = parts.next().flatten().unwrap_or(0);
    Some(match major {
        1 => (minor, patch) >= (20, 3),
        _ => major >= 26,
    })
}

/// The reason tick timing is unreadable. `tps` asks about TPS, otherwise about tick time.
fn timing_note(server: &Server, refused: bool, tps: bool) -> Option<String> {
    if !server.monitoring {
        return Some("Live monitoring is off for this server. Turn it on in Options.".into());
    }
    let missing = refused || has_tick_query(&server.mc_version) == Some(false);
    // Paper and Purpur report TPS on every version through their own command
    if !missing || (tps && matches!(server.kind, Kind::Paper | Kind::Purpur)) {
        return None;
    }
    let what = if tps { "TPS" } else { "Tick time" };
    Some(format!(
        "{what} isn't available for {} {}. It needs Minecraft 1.20.3 or newer.",
        server.kind.label(),
        server.mc_version
    ))
}

/// Marks a server as busy with a long operation until dropped.
pub struct Busy {
    core: Arc<Core>,
    id: String,
    last: std::time::Instant,
}

impl Busy {
    pub fn begin(core: &Arc<Core>, id: &str, label: &str) -> R<Self> {
        core.live(id, |l| match &l.task {
            Some(t) => Err(format!("Wait for \"{}\" to finish first", t.label)),
            None => {
                l.task = Some(Task {
                    label: label.into(),
                    progress: None,
                });
                l.error = None;
                l.problem = None;
                Ok(())
            }
        })?;
        core.changed();
        Ok(Self {
            core: core.clone(),
            id: id.into(),
            last: std::time::Instant::now(),
        })
    }

    pub fn step(&mut self, label: &str) {
        self.publish(Task {
            label: label.into(),
            progress: None,
        });
    }

    pub fn progress(&mut self, label: &str, done: u64, total: Option<u64>) {
        let finished = total.is_some_and(|t| done >= t);
        if !finished && self.last.elapsed().as_millis() < 120 {
            return;
        }
        self.last = std::time::Instant::now();
        self.publish(Task {
            label: label.into(),
            progress: total.filter(|t| *t > 0).map(|t| done as f32 / t as f32),
        });
    }

    fn publish(&self, task: Task) {
        self.core.live(&self.id, |l| l.task = Some(task.clone()));
        self.core
            .events
            .emit("task", serde_json::json!({ "id": self.id, "task": task }));
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        self.core.live(&self.id, |l| l.task = None);
        self.core.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::has_tick_query;

    #[test]
    fn knows_which_versions_report_tick_timing() {
        assert_eq!(has_tick_query("1.20.1"), Some(false));
        assert_eq!(has_tick_query("1.20.3"), Some(true));
        assert_eq!(has_tick_query("1.21"), Some(true));
        assert_eq!(has_tick_query("26.3"), Some(true));
        assert_eq!(has_tick_query("unknown"), None);
    }
}
