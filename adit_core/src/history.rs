//! Who played when: first and last seen, time played and the busiest hours, kept per server.
//!
//! Built from the online list changing, which comes from join and leave lines in the console,
//! so it works for every server Adit runs, managed or not.

use crate::util::{now_ms, write_atomic, Ctx, R};
use chrono::{Datelike, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One slot per hour of each weekday, Monday first.
pub const SLOTS: usize = 7 * 24;
/// A session longer than this is cut short, as it can only mean a missed leave line.
const LONGEST: i64 = 3 * 86_400_000;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Record {
    pub name: String,
    pub uuid: String,
    pub first_seen: i64,
    pub last_seen: i64,
    pub played_ms: i64,
    pub sessions: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct History {
    /// By lower case name, so a change of capitals is the same player.
    pub players: BTreeMap<String, Record>,
    /// Minutes played in each hour of the week, all players together.
    pub minutes: Vec<u64>,
    /// When recording began.
    pub since: i64,
}

impl History {
    fn slots(&mut self) -> &mut Vec<u64> {
        self.minutes.resize(SLOTS, 0);
        &mut self.minutes
    }

    fn joined(&mut self, name: &str, uuid: &str, at: i64) {
        if self.since == 0 {
            self.since = at;
        }
        let r = self.players.entry(name.to_lowercase()).or_default();
        r.name = name.to_string();
        if !uuid.is_empty() {
            r.uuid = uuid.to_string();
        }
        if r.first_seen == 0 {
            r.first_seen = at;
        }
        r.last_seen = at;
        r.sessions += 1;
    }

    fn left(&mut self, name: &str, since: i64, at: i64) {
        let from = since.max(at - LONGEST);
        if let Some(r) = self.players.get_mut(&name.to_lowercase()) {
            r.played_ms += (at - from).max(0);
            r.last_seen = at;
        }
        spread(self.slots(), from, at);
    }
}

/// Adds each minute between two times to the hour of the week it fell in, in local time.
fn spread(slots: &mut [u64], from: i64, to: i64) {
    let mut t = from;
    while t < to {
        let Some(local) = Local.timestamp_millis_opt(t).single() else {
            return;
        };
        let slot = local.weekday().num_days_from_monday() as usize * 24 + local.hour() as usize;
        let into_hour = i64::from(local.minute()) * 60_000
            + i64::from(local.second()) * 1000
            + i64::from(local.timestamp_subsec_millis());
        let end = (t - into_hour + 3_600_000).min(to);
        slots[slot] += ((end - t) / 60_000) as u64;
        // a leftover under a minute still moves on, so the loop always ends
        t = end.max(t + 1);
    }
}

/// Who is online on one server, by lower case name: their name and when they came in.
type Online = HashMap<String, (String, i64)>;

/// Everyone's history, kept in memory and written to disk after each change.
pub struct Book {
    dir: PathBuf,
    all: Mutex<HashMap<String, History>>,
    /// When each player now online came in, by server.
    open: Mutex<HashMap<String, Online>>,
    /// The newest copy written of each file, so an older write that finishes late is skipped.
    written: std::sync::Arc<Mutex<HashMap<String, u64>>>,
    version: std::sync::atomic::AtomicU64,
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

impl Book {
    /// Reads every saved history. A damaged file starts that server afresh rather than failing.
    pub fn load(dir: PathBuf) -> Self {
        let mut all = HashMap::new();
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| safe_id(s))
            else {
                continue;
            };
            if path.extension().is_some_and(|e| e == "json") {
                if let Ok(h) = std::fs::read(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|b| serde_json::from_slice::<History>(&b).map_err(|e| e.to_string()))
                {
                    all.insert(id.to_string(), h);
                }
            }
        }
        Self {
            dir,
            all: Mutex::new(all),
            open: Mutex::new(HashMap::new()),
            written: Default::default(),
            version: Default::default(),
        }
    }

    /// Compares who is online now with who was, and records the comings and goings.
    /// `online` is each player's name and UUID. Returns who joined and who left.
    pub fn sync(&self, id: &str, online: &[(String, String)]) -> (Vec<String>, Vec<String>) {
        if !safe_id(id) {
            return (vec![], vec![]);
        }
        let at = now_ms();
        let (joined, left) = {
            let mut open = lock(&self.open);
            let here = open.entry(id.to_string()).or_default();
            let joined: Vec<(String, String)> = online
                .iter()
                .filter(|(n, _)| !here.contains_key(&n.to_lowercase()))
                .cloned()
                .collect();
            let gone: Vec<String> = here
                .keys()
                .filter(|k| !online.iter().any(|(n, _)| n.to_lowercase() == **k))
                .cloned()
                .collect();
            let left: Vec<(String, i64)> =
                gone.into_iter().filter_map(|k| here.remove(&k)).collect();
            for (name, _) in &joined {
                here.insert(name.to_lowercase(), (name.clone(), at));
            }
            (joined, left)
        };
        if joined.is_empty() && left.is_empty() {
            return (vec![], vec![]);
        }
        let snapshot = {
            let mut all = lock(&self.all);
            let h = all.entry(id.to_string()).or_default();
            for (name, uuid) in &joined {
                h.joined(name, uuid, at);
            }
            for (name, since) in &left {
                h.left(name, *since, at);
            }
            h.clone()
        };
        self.save(id, &snapshot);
        (
            joined.into_iter().map(|(n, _)| n).collect(),
            left.into_iter().map(|(n, _)| n).collect(),
        )
    }

    fn save(&self, id: &str, history: &History) {
        let version = self
            .version
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        let Ok(bytes) = serde_json::to_vec(history) else {
            return;
        };
        let (path, written, id) = (
            self.dir.join(format!("{id}.json")),
            self.written.clone(),
            id.to_string(),
        );
        let write = move || {
            let mut newest = lock(&written);
            if newest.get(&id).is_some_and(|v| *v > version) {
                return;
            }
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")));
            if write_atomic(&path, &bytes).is_ok() {
                newest.insert(id, version);
            }
        };
        // off the async threads where there are some, as it touches the disk
        match tokio::runtime::Handle::try_current() {
            Ok(rt) => drop(rt.spawn_blocking(write)),
            Err(_) => write(),
        }
    }

    /// The history as it stands, with the time of those still online counted up to now.
    pub fn view(&self, id: &str) -> View {
        let at = now_ms();
        let mut h = lock(&self.all).get(id).cloned().unwrap_or_default();
        let open = lock(&self.open).get(id).cloned().unwrap_or_default();
        for (name, since) in open.values() {
            h.left(name, *since, at);
        }
        h.slots();
        let mut players: Vec<PlayerView> = h
            .players
            .into_values()
            .map(|r| PlayerView {
                online: open.contains_key(&r.name.to_lowercase()),
                record: r,
            })
            .collect();
        players.sort_by(|a, b| {
            b.online
                .cmp(&a.online)
                .then(b.record.last_seen.cmp(&a.record.last_seen))
        });
        View {
            players,
            minutes: h.minutes,
            since: h.since,
        }
    }

    /// Forgets a server, for when it is removed from Adit.
    pub fn forget(&self, id: &str) -> R<()> {
        lock(&self.all).remove(id);
        lock(&self.open).remove(id);
        if !safe_id(id) {
            return Ok(());
        }
        match std::fs::remove_file(self.dir.join(format!("{id}.json"))) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(e).ctx("Could not remove the player history")
            }
            _ => Ok(()),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    #[serde(flatten)]
    pub record: Record,
    pub online: bool,
}

#[derive(Serialize)]
pub struct View {
    pub players: Vec<PlayerView>,
    pub minutes: Vec<u64>,
    pub since: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day: u32, hour: u32, minute: u32) -> i64 {
        // 1 January 2024 was a Monday
        Local
            .with_ymd_and_hms(2024, 1, day, hour, minute, 0)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn time_is_spread_over_the_hours_it_was_played() {
        let mut slots = vec![0; SLOTS];
        spread(&mut slots, at(1, 9, 30), at(1, 11, 15));
        assert_eq!(&slots[9..12], &[30, 60, 15]);
        // a session across midnight lands on two days
        let mut slots = vec![0; SLOTS];
        spread(&mut slots, at(2, 23, 40), at(3, 0, 20));
        assert_eq!(slots[24 + 23], 20);
        assert_eq!(slots[48], 20);
        assert_eq!(slots.iter().sum::<u64>(), 40);
    }

    #[test]
    fn joining_and_leaving_build_up_each_players_record() {
        let mut h = History::default();
        h.joined("Steve", "uuid-a", at(1, 10, 0));
        h.left("Steve", at(1, 10, 0), at(1, 11, 0));
        h.joined("steve", "", at(2, 20, 0));
        h.left("steve", at(2, 20, 0), at(2, 20, 30));
        let r = &h.players["steve"];
        assert_eq!(r.sessions, 2);
        assert_eq!(r.first_seen, at(1, 10, 0));
        assert_eq!(r.last_seen, at(2, 20, 30));
        assert_eq!(r.played_ms, 90 * 60_000);
        assert_eq!(r.uuid, "uuid-a");
        assert_eq!(h.minutes[10], 60);
        assert_eq!(h.minutes[24 + 20], 30);
        // a leave that was never seen cannot add days of play
        h.left("steve", at(1, 0, 0), at(20, 0, 0));
        assert_eq!(h.players["steve"].played_ms, 90 * 60_000 + LONGEST);
    }

    #[test]
    fn the_book_records_changes_and_keeps_them_on_disk() {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::load(dir.path().to_path_buf());
        let alex = ("Alex".to_string(), "u-alex".to_string());
        let steve = ("Steve".to_string(), String::new());
        assert_eq!(
            book.sync("srv", std::slice::from_ref(&alex)),
            (vec!["Alex".into()], vec![])
        );
        assert_eq!(
            book.sync("srv", &[alex.clone(), steve.clone()]),
            (vec!["Steve".into()], vec![])
        );
        assert_eq!(
            book.sync("srv", std::slice::from_ref(&steve)),
            (vec![], vec!["Alex".into()])
        );
        let view = book.view("srv");
        assert_eq!(view.players.len(), 2);
        assert!(view.players[0].online);
        assert_eq!(view.players[0].record.name, "Steve");
        assert_eq!(view.minutes.len(), SLOTS);

        let again = Book::load(dir.path().to_path_buf());
        assert_eq!(again.view("srv").players.len(), 2);
        assert!(book.sync("../bad", &[alex]).0.is_empty());
        book.forget("srv").unwrap();
        assert!(book.view("srv").players.is_empty());
        assert!(!dir.path().join("srv.json").exists());
    }
}
