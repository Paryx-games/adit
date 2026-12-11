//! Messages of the day that take turns.

use crate::config::MotdPlan;
use crate::core::Core;
use crate::props;
use crate::util::{now_ms, R};
use std::collections::BTreeMap;

const MAX_ENTRIES: usize = 20;
const MAX_LEN: usize = 400;

/// Tidies a plan from the interface before it is stored.
pub fn checked(mut plan: MotdPlan) -> R<MotdPlan> {
    plan.entries = plan
        .entries
        .into_iter()
        .map(|e| e.replace(char::from(13), ""))
        .filter(|e| !e.trim().is_empty())
        .collect();
    if plan.entries.len() > MAX_ENTRIES {
        return Err(format!("Use at most {MAX_ENTRIES} messages"));
    }
    if plan.entries.iter().any(|e| e.chars().count() > MAX_LEN) {
        return Err(format!("A message can be at most {MAX_LEN} characters"));
    }
    plan.interval_min = plan.interval_min.clamp(5, 60 * 24 * 14);
    if plan.entries.len() < 2 {
        plan.enabled = false;
    }
    Ok(plan)
}

/// The message whose turn it is at `now`.
pub fn current(plan: &MotdPlan, now: i64) -> Option<&str> {
    if !plan.enabled || plan.entries.is_empty() {
        return None;
    }
    let window = i64::from(plan.interval_min.max(1)) * 60_000;
    let turn = ((now - plan.anchor).max(0) / window) as usize;
    plan.entries
        .get(turn % plan.entries.len())
        .map(String::as_str)
}

/// Writes the message for this window into `server.properties` when it differs.
pub fn apply(core: &Core, id: &str) {
    let Ok(server) = core.server(id) else { return };
    let Some(wanted) = current(&server.motd_rotation, now_ms()) else {
        return;
    };
    let dir = server.game_dir();
    if props::read(&dir).get("motd").map(String::as_str) == Some(wanted) {
        return;
    }
    let change = BTreeMap::from([("motd".to_string(), wanted.to_string())]);
    if let Err(e) = props::update(&dir, &change) {
        core.log(
            id,
            "warn",
            format!("Could not rotate the message of the day: {e}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> MotdPlan {
        MotdPlan {
            enabled: true,
            interval_min: 60,
            entries: vec!["one".into(), "two".into(), "three".into()],
            anchor: 1_000,
        }
    }

    #[test]
    fn the_messages_take_turns_by_window() {
        let p = plan();
        assert_eq!(current(&p, 1_000), Some("one"));
        assert_eq!(current(&p, 1_000 + 61 * 60_000), Some("two"));
        assert_eq!(current(&p, 1_000 + 3 * 60 * 60_000), Some("one"));
        let off = MotdPlan {
            enabled: false,
            ..p
        };
        assert_eq!(current(&off, 5), None);
    }

    #[test]
    fn a_plan_needs_two_messages_and_a_sane_interval() {
        let one = MotdPlan {
            entries: vec!["only".into(), " ".into()],
            interval_min: 1,
            enabled: true,
            anchor: 0,
        };
        let fixed = checked(one).unwrap();
        assert!(!fixed.enabled);
        assert_eq!(fixed.interval_min, 5);
        assert_eq!(fixed.entries.len(), 1);
    }
}
