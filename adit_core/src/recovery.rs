//! Deciding whether to start a crashed server again, and remembering what should be running.

use crate::config::Recovery;
use crate::util::write_atomic;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

const FILE: &str = "running.json";
const LONGEST_DELAY: u64 = 900;

/// Which servers were meant to be running when the service last wrote this down.
/// The file is emptied on a clean shutdown, so anything found at startup means the service died.
pub fn load_desired(root: &Path) -> HashSet<String> {
    std::fs::read(root.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
        .map(|ids| ids.into_iter().collect())
        .unwrap_or_default()
}

pub fn save_desired(root: &Path, ids: &[String]) {
    if let Ok(json) = serde_json::to_vec(ids) {
        let _ = write_atomic(&root.join(FILE), &json);
    }
}

/// Records a crash and says how long to wait before the next start, or `None` to give up.
/// `history` holds the times of recent restarts and is pruned to the plan's window.
pub fn next_attempt(plan: &Recovery, history: &mut Vec<i64>, now_ms: i64) -> Option<Duration> {
    if !plan.enabled {
        return None;
    }
    let window = i64::from(plan.window_mins) * 60_000;
    history.retain(|t| now_ms - t < window);
    if history.len() >= plan.max_restarts as usize {
        return None;
    }
    let prior = history.len() as u32;
    history.push(now_ms);
    let factor = if plan.backoff {
        1u64 << prior.min(10)
    } else {
        1
    };
    let secs =
        (u64::from(plan.delay_secs) * factor).min(LONGEST_DELAY.max(u64::from(plan.delay_secs)));
    Some(Duration::from_secs(secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> Recovery {
        Recovery {
            enabled: true,
            delay_secs: 5,
            max_restarts: 3,
            window_mins: 10,
            backoff: true,
            on_clean_exit: false,
        }
    }

    #[test]
    fn delays_double_until_the_limit_then_it_gives_up() {
        let mut history = Vec::new();
        let secs = |d: Option<Duration>| d.map(|d| d.as_secs());
        assert_eq!(secs(next_attempt(&plan(), &mut history, 1_000)), Some(5));
        assert_eq!(secs(next_attempt(&plan(), &mut history, 2_000)), Some(10));
        assert_eq!(secs(next_attempt(&plan(), &mut history, 3_000)), Some(20));
        assert_eq!(next_attempt(&plan(), &mut history, 4_000), None);
    }

    #[test]
    fn old_crashes_fall_out_of_the_window() {
        let mut history = vec![0, 1_000, 2_000];
        let later = 11 * 60_000;
        assert_eq!(
            next_attempt(&plan(), &mut history, later),
            Some(Duration::from_secs(5))
        );
        assert_eq!(history, vec![later]);
    }

    #[test]
    fn without_backoff_the_delay_stays_flat() {
        let flat = Recovery {
            backoff: false,
            ..plan()
        };
        let mut history = Vec::new();
        for i in 0..3 {
            assert_eq!(
                next_attempt(&flat, &mut history, i),
                Some(Duration::from_secs(5))
            );
        }
    }

    #[test]
    fn a_disabled_plan_never_restarts() {
        let off = Recovery {
            enabled: false,
            ..plan()
        };
        assert_eq!(next_attempt(&off, &mut Vec::new(), 0), None);
    }

    #[test]
    fn backoff_is_capped() {
        let big = Recovery {
            max_restarts: 50,
            delay_secs: 300,
            ..plan()
        };
        let mut history = Vec::new();
        let mut last = Duration::ZERO;
        for i in 0..8 {
            last = next_attempt(&big, &mut history, i).unwrap();
        }
        assert_eq!(last, Duration::from_secs(900));
    }

    #[test]
    fn the_running_list_survives_a_restart_and_clears() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load_desired(dir.path()).is_empty());
        save_desired(dir.path(), &["a".into(), "b".into()]);
        assert_eq!(load_desired(dir.path()).len(), 2);
        save_desired(dir.path(), &[]);
        assert!(load_desired(dir.path()).is_empty());
        std::fs::write(dir.path().join(FILE), b"not json").unwrap();
        assert!(load_desired(dir.path()).is_empty());
    }
}
