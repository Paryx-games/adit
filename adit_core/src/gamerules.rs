//! Game rules as plain switches, read and changed through the running server.
//!
//! Java 1.21.11 renamed every rule to snake case, `keepInventory` to `keep_inventory`, and turned
//! `disableRaids` into `raids` the other way round. Adit asks in the naming the server's version
//! uses, and tries the other naming when that is refused, so an unknown version still works.

use crate::core::{Core, Status};
use crate::runtime;
use crate::util::R;
use serde::Serialize;
use std::sync::Arc;

pub struct Rule {
    /// The name since 1.21.11, which is also the key the interface uses.
    pub key: &'static str,
    /// The name before, or "" when the rule only exists under its new name.
    pub old: &'static str,
    /// The old rule meant the opposite, as `disableRaids` did.
    pub inverted: bool,
    /// The first release with the rule, as (minor, patch) of 1.x.
    pub since: (u32, u32),
    pub number: bool,
}

const fn flag(key: &'static str, old: &'static str, since: (u32, u32)) -> Rule {
    Rule {
        key,
        old,
        inverted: false,
        since,
        number: false,
    }
}

pub const RULES: &[Rule] = &[
    flag("keep_inventory", "keepInventory", (4, 2)),
    flag("mob_griefing", "mobGriefing", (4, 2)),
    flag("advance_time", "doDaylightCycle", (6, 1)),
    flag("advance_weather", "doWeatherCycle", (11, 0)),
    flag("spawn_phantoms", "doInsomnia", (15, 0)),
    flag("spawn_mobs", "doMobSpawning", (4, 2)),
    Rule {
        key: "raids",
        old: "disableRaids",
        inverted: true,
        since: (14, 3),
        number: false,
    },
    flag("natural_health_regeneration", "naturalRegeneration", (6, 1)),
    flag("fall_damage", "fallDamage", (15, 0)),
    flag("fire_damage", "fireDamage", (15, 0)),
    flag("drowning_damage", "drowningDamage", (15, 0)),
    flag("immediate_respawn", "doImmediateRespawn", (15, 0)),
    flag("show_death_messages", "showDeathMessages", (8, 0)),
    flag("show_advancement_messages", "announceAdvancements", (12, 0)),
    flag("tnt_explodes", "tntExplodes", (21, 5)),
    Rule {
        key: "players_sleeping_percentage",
        old: "playersSleepingPercentage",
        inverted: false,
        since: (17, 0),
        number: true,
    },
    Rule {
        key: "random_tick_speed",
        old: "randomTickSpeed",
        inverted: false,
        since: (4, 2),
        number: true,
    },
];

/// Whether a version uses the new names: 1.21.11 and later, the year numbered releases after it,
/// and snapshots from 25w44a. None when the version string says nothing either way.
fn new_names(version: &str) -> Option<bool> {
    let v = version.trim();
    if let Some((year, week)) = v.split_once('w').filter(|(y, _)| y.len() == 2) {
        let year: u32 = year.parse().ok()?;
        let week: u32 = week.get(..2)?.parse().ok()?;
        return Some((year, week) >= (25, 44));
    }
    let mut parts = v.split(['.', '-', ' ']);
    let major: u32 = parts.next()?.parse().ok()?;
    if major > 1 {
        return Some(true);
    }
    let minor: u32 = parts.next()?.parse().ok()?;
    let patch: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    Some((minor, patch) >= (21, 11))
}

/// Whether a 1.x release has the rule. Versions Adit cannot read are asked about everything.
fn has(rule: &Rule, version: &str) -> bool {
    let mut parts = version.trim().split(['.', '-', ' ']);
    match (
        parts.next().and_then(|p| p.parse::<u32>().ok()),
        parts.next().and_then(|p| p.parse::<u32>().ok()),
    ) {
        (Some(1), Some(minor)) => {
            let patch = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
            (minor, patch) >= rule.since && (!rule.old.is_empty() || (minor, patch) >= (21, 11))
        }
        _ => true,
    }
}

/// The value at the end of a reply such as "Gamerule keepInventory is currently set to: false".
fn value_in(reply: &str) -> Option<String> {
    let mut clean = String::with_capacity(reply.len());
    let mut chars = reply.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            clean.push(c);
        }
    }
    let lower = clean.to_lowercase();
    if ["unknown", "incorrect", "invalid", "error", "expected"]
        .iter()
        .any(|w| lower.contains(w))
    {
        return None;
    }
    let last = clean
        .rsplit([':', ' '])
        .find(|s| !s.trim().is_empty())?
        .trim()
        .trim_end_matches('.');
    (last == "true" || last == "false" || last.parse::<i64>().is_ok()).then(|| last.to_string())
}

fn flip(value: &str) -> String {
    match value {
        "true" => "false".into(),
        "false" => "true".into(),
        v => v.into(),
    }
}

/// Asks the server something, over RCON when it is on and through the console when not.
struct Asker {
    rcon: Option<crate::rcon::Rcon>,
}

impl Asker {
    async fn new(core: &Core, id: &str) -> Self {
        Self {
            rcon: runtime::rcon_for(core, id).await.ok(),
        }
    }

    async fn ask(&mut self, core: &Core, id: &str, command: &str) -> Option<String> {
        let reply = match self.rcon.as_mut() {
            Some(rcon) => rcon.command(command).await.ok()?,
            // the console only hands back the line that answers, so a refused name times out
            None => runtime::query(core, id, command, "Gamerule ").await.ok()?,
        };
        value_in(&reply)
    }
}

#[derive(Serialize)]
pub struct Value {
    pub key: &'static str,
    pub value: String,
}

fn ready(core: &Core, id: &str) -> R<String> {
    let server = core.server(id)?;
    if server.unmanaged() {
        return Err("Game rules are only available for servers Adit manages".into());
    }
    if core.live(id, |l| l.status != Status::Running) {
        return Err("Start the server to see its game rules".into());
    }
    Ok(server.mc_version)
}

/// The name to ask about, and whether its value is the opposite of the switch.
fn name(rule: &Rule, new: bool) -> (&'static str, bool) {
    if new || rule.old.is_empty() {
        (rule.key, false)
    } else {
        (rule.old, rule.inverted)
    }
}

async fn read_one(
    asker: &mut Asker,
    core: &Core,
    id: &str,
    rule: &Rule,
    new: bool,
) -> Option<String> {
    let (name, inverted) = name(rule, new);
    let v = asker.ask(core, id, &format!("gamerule {name}")).await?;
    Some(if inverted { flip(&v) } else { v })
}

/// Which naming this server answers to: its version's, or the other when that one is refused.
async fn naming(asker: &mut Asker, core: &Core, id: &str, version: &str) -> bool {
    let guess = new_names(version).unwrap_or(true);
    let probe = &RULES[0];
    if read_one(asker, core, id, probe, guess).await.is_some() {
        return guess;
    }
    if read_one(asker, core, id, probe, !guess).await.is_some() {
        return !guess;
    }
    guess
}

pub async fn read(core: &Arc<Core>, id: &str) -> R<Vec<Value>> {
    let version = ready(core, id)?;
    let mut asker = Asker::new(core, id).await;
    let new = naming(&mut asker, core, id, &version).await;
    let mut out = Vec::new();
    for rule in RULES.iter().filter(|r| has(r, &version)) {
        if let Some(value) = read_one(&mut asker, core, id, rule, new).await {
            out.push(Value {
                key: rule.key,
                value,
            });
        }
        // the server may have stopped while it was being asked
        if core.live(id, |l| l.status != Status::Running) {
            return Err("The server stopped".into());
        }
    }
    if out.is_empty() {
        return Err("The server did not report its game rules".into());
    }
    Ok(out)
}

/// Changes a rule and returns the value the server reports afterwards.
pub async fn set(core: &Arc<Core>, id: &str, key: &str, value: &str) -> R<String> {
    let version = ready(core, id)?;
    let rule = RULES
        .iter()
        .find(|r| r.key == key)
        .ok_or("Unknown game rule")?;
    let valid = if rule.number {
        value
            .parse::<i64>()
            .is_ok_and(|n| (0..=1_000_000).contains(&n))
    } else {
        value == "true" || value == "false"
    };
    if !valid {
        return Err("That value does not fit this rule".into());
    }
    let mut asker = Asker::new(core, id).await;
    let new = naming(&mut asker, core, id, &version).await;
    let (name, inverted) = name(rule, new);
    let sent = if inverted {
        flip(value)
    } else {
        value.to_string()
    };
    let command = format!("gamerule {name} {sent}");
    match asker.rcon.as_mut() {
        Some(rcon) => {
            rcon.command(&command).await?;
        }
        None => {
            runtime::query(core, id, &command, "Gamerule ").await?;
        }
    }
    read_one(&mut asker, core, id, rule, new)
        .await
        .ok_or_else(|| "The server did not confirm the change".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_choose_the_naming() {
        assert_eq!(new_names("1.21.11"), Some(true));
        assert_eq!(new_names("1.21.10"), Some(false));
        assert_eq!(new_names("1.20.4"), Some(false));
        assert_eq!(new_names("26.1"), Some(true));
        assert_eq!(new_names("25w44a"), Some(true));
        assert_eq!(new_names("25w31a"), Some(false));
        assert_eq!(new_names("1.21.11-rc1"), Some(true));
        assert_eq!(new_names("custom"), None);
    }

    #[test]
    fn old_versions_are_not_asked_about_rules_they_lack() {
        let rule = |k| RULES.iter().find(|r| r.key == k).unwrap();
        assert!(has(rule("keep_inventory"), "1.8.9"));
        assert!(!has(rule("fall_damage"), "1.14.4"));
        assert!(has(rule("fall_damage"), "1.15"));
        assert!(!has(rule("tnt_explodes"), "1.21.4"));
        assert!(has(rule("tnt_explodes"), "26.1"));
        assert!(has(rule("raids"), "something odd"));
    }

    #[test]
    fn replies_are_read_and_refusals_ignored() {
        assert_eq!(
            value_in("Gamerule keepInventory is currently set to: false").as_deref(),
            Some("false")
        );
        assert_eq!(
            value_in("Gamerule randomTickSpeed is now set to: 3").as_deref(),
            Some("3")
        );
        assert_eq!(
            value_in("§eGamerule keep_inventory is currently set to: §ftrue").as_deref(),
            Some("true")
        );
        assert_eq!(
            value_in("Incorrect argument for command\ngamerule keepInventory<--[HERE]"),
            None
        );
        assert_eq!(
            value_in("Unknown or incomplete command, see below for error"),
            None
        );
        assert_eq!(value_in(""), None);
        // the switch for raids is the opposite of the old rule
        let raids = RULES.iter().find(|r| r.key == "raids").unwrap();
        assert_eq!(name(raids, false), ("disableRaids", true));
        assert_eq!(name(raids, true), ("raids", false));
        assert_eq!(flip("true"), "false");
    }
}
