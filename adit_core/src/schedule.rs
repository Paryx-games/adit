//! Scheduled restarts, commands, backups, starts and stops.

use crate::config::{Action, Repeat, Schedule};
use crate::core::{Core, Status};
use crate::util::R;
use crate::{backups, runtime};
use chrono::{DateTime, Datelike, Duration as Span, Local, NaiveTime, TimeZone};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

/// A run that is later than this after its slot is skipped, for example after the PC slept.
const MISSED: i64 = 10 * 60_000;
const TICK: Duration = Duration::from_secs(15);

pub fn parse_time(text: &str) -> Option<NaiveTime> {
    let (h, m) = text.split_once(':')?;
    if h.len() != 2 || m.len() != 2 {
        return None;
    }
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().ok()?, 0)
}

fn at(day: chrono::NaiveDate, time: NaiveTime) -> Option<DateTime<Local>> {
    // a time skipped by a clock change simply does not exist that day
    Local.from_local_datetime(&day.and_time(time)).earliest()
}

/// The latest moment at or before `now` this schedule was supposed to fire.
pub fn latest_slot(s: &Schedule, now: DateTime<Local>) -> Option<i64> {
    match s.repeat {
        Repeat::Every => {
            let every = i64::from(s.every_mins) * 60_000;
            (s.last_run > 0 && every > 0 && s.last_run + every <= now.timestamp_millis())
                .then(|| s.last_run + every * ((now.timestamp_millis() - s.last_run) / every))
        }
        Repeat::Daily | Repeat::Weekly => {
            let time = parse_time(&s.time)?;
            (0..8).find_map(|back| {
                let day = now.date_naive() - Span::days(back);
                let weekday = day.weekday().num_days_from_monday() as u8;
                if s.repeat == Repeat::Weekly && !s.days.contains(&weekday) {
                    return None;
                }
                at(day, time)
                    .filter(|slot| *slot <= now)
                    .map(|slot| slot.timestamp_millis())
            })
        }
    }
}

/// The next moment after `now` this schedule fires.
pub fn next_slot(s: &Schedule, now: DateTime<Local>) -> Option<i64> {
    match s.repeat {
        Repeat::Every => {
            let every = i64::from(s.every_mins) * 60_000;
            (s.last_run > 0 && every > 0).then(|| {
                let passed = (now.timestamp_millis() - s.last_run).max(0) / every;
                s.last_run + every * (passed + 1)
            })
        }
        Repeat::Daily | Repeat::Weekly => {
            let time = parse_time(&s.time)?;
            (0..8).find_map(|ahead| {
                let day = now.date_naive() + Span::days(ahead);
                let weekday = day.weekday().num_days_from_monday() as u8;
                if s.repeat == Repeat::Weekly && !s.days.contains(&weekday) {
                    return None;
                }
                at(day, time)
                    .filter(|slot| *slot > now)
                    .map(|slot| slot.timestamp_millis())
            })
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Due {
    No,
    /// Fire now, and remember this slot as handled.
    Run(i64),
    /// Missed by too long, remember the slot without running.
    Skip(i64),
}

pub fn due(s: &Schedule, now: DateTime<Local>) -> Due {
    if !s.enabled {
        return Due::No;
    }
    match latest_slot(s, now) {
        Some(slot) if slot > s.last_run => {
            if now.timestamp_millis() - slot <= MISSED {
                Due::Run(slot)
            } else {
                Due::Skip(slot)
            }
        }
        _ => Due::No,
    }
}

fn announce(minutes: u32) -> String {
    if minutes == 1 {
        "1 minute".to_string()
    } else {
        format!("{minutes} minutes")
    }
}

async fn run_action(core: &Arc<Core>, server: &str, s: &Schedule) -> R<()> {
    let status = core.live(server, |l| l.status);
    match s.action {
        Action::Restart if status == Status::Running => runtime::restart(core, server).await,
        Action::Start if status == Status::Stopped => runtime::start(core, server).await,
        Action::Stop if status == Status::Running => runtime::stop(core, server),
        Action::Command if status == Status::Running => runtime::send(core, server, &s.command),
        Action::Backup => {
            let scope = core.server(server)?.backups.scope;
            backups::create(core, server, &s.label, &scope, "scheduled")
                .await
                .map(|_| ())
        }
        // nothing to do, for example restarting a server that is already stopped
        _ => Ok(()),
    }
}

/// Checks every schedule on every server a few times a minute.
pub async fn runner(core: Arc<Core>) {
    let mut warned: HashSet<(String, i64, u32)> = HashSet::new();
    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tick.tick().await;
        let now = Local::now();
        for server in core.servers() {
            crate::motd::apply(&core, &server.id);
            for s in &server.schedules {
                warn_players(&core, &server.id, s, now, &mut warned);
                match due(s, now) {
                    Due::No => {}
                    Due::Skip(slot) => remember(&core, &server.id, &s.id, slot),
                    Due::Run(slot) => {
                        remember(&core, &server.id, &s.id, slot);
                        let (core, id, s) = (core.clone(), server.id.clone(), s.clone());
                        tokio::spawn(async move {
                            if let Err(e) = run_action(&core, &id, &s).await {
                                core.log(
                                    &id,
                                    "err",
                                    format!("Schedule \"{}\" failed: {e}", s.label),
                                );
                                core.alert(
                                    &id,
                                    "has a failed schedule",
                                    format!("{}: {e}", s.label),
                                );
                            }
                        });
                    }
                }
            }
        }
        let current = now.timestamp_millis();
        warned.retain(|(_, slot, _)| *slot > current - MISSED);
    }
}

fn warn_players(
    core: &Core,
    server: &str,
    s: &Schedule,
    now: DateTime<Local>,
    warned: &mut HashSet<(String, i64, u32)>,
) {
    if !s.enabled || s.warn_mins.is_empty() || core.live(server, |l| l.status) != Status::Running {
        return;
    }
    let Some(slot) = next_slot(s, now) else {
        return;
    };
    let left = slot - now.timestamp_millis();
    // the smallest warning that is already due is the one worth saying
    let Some(minutes) = s
        .warn_mins
        .iter()
        .copied()
        .filter(|m| left <= i64::from(*m) * 60_000)
        .min()
    else {
        return;
    };
    if !warned.insert((s.id.clone(), slot, minutes)) {
        return;
    }
    let what = if s.action == Action::Stop {
        "stop"
    } else {
        "restart"
    };
    let _ = runtime::send(
        core,
        server,
        &format!("say Server will {what} in {}", announce(minutes)),
    );
}

fn remember(core: &Core, server: &str, schedule: &str, slot: i64) {
    let _ = core.edit_server(server, |s| {
        if let Some(found) = s.schedules.iter_mut().find(|x| x.id == schedule) {
            found.last_run = slot;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(y, mo, d, h, mi, 0)
            .earliest()
            .unwrap()
    }

    fn base(repeat: Repeat) -> Schedule {
        Schedule {
            id: "s".into(),
            label: "t".into(),
            enabled: true,
            action: Action::Restart,
            command: String::new(),
            repeat,
            time: "04:00".into(),
            days: vec![],
            every_mins: 60,
            warn_mins: vec![],
            last_run: 0,
        }
    }

    #[test]
    fn times_need_two_digits_each_side() {
        assert!(parse_time("04:30").is_some());
        assert!(parse_time("4:30").is_none());
        assert!(parse_time("24:00").is_none());
        assert!(parse_time("04:60").is_none());
        assert!(parse_time("0430").is_none());
    }

    #[test]
    fn a_daily_schedule_fires_once_after_its_time() {
        let s = base(Repeat::Daily);
        let before = local(2026, 3, 10, 3, 59);
        assert_eq!(
            due(
                &Schedule {
                    last_run: local(2026, 3, 9, 4, 0).timestamp_millis(),
                    ..s.clone()
                },
                before
            ),
            Due::No
        );
        let after = local(2026, 3, 10, 4, 1);
        let slot = local(2026, 3, 10, 4, 0).timestamp_millis();
        let yesterday = local(2026, 3, 9, 4, 0).timestamp_millis();
        assert_eq!(
            due(
                &Schedule {
                    last_run: yesterday,
                    ..s.clone()
                },
                after
            ),
            Due::Run(slot)
        );
        // already handled
        assert_eq!(
            due(
                &Schedule {
                    last_run: slot,
                    ..s
                },
                after
            ),
            Due::No
        );
    }

    #[test]
    fn a_missed_slot_is_skipped_not_run_late() {
        let s = Schedule {
            last_run: local(2026, 3, 9, 4, 0).timestamp_millis(),
            ..base(Repeat::Daily)
        };
        let woke = local(2026, 3, 10, 9, 0);
        assert_eq!(
            due(&s, woke),
            Due::Skip(local(2026, 3, 10, 4, 0).timestamp_millis())
        );
    }

    #[test]
    fn weekly_only_uses_the_chosen_days() {
        // 2026-03-10 is a Tuesday, index 1
        let s = Schedule {
            days: vec![0],
            last_run: local(2026, 3, 1, 0, 0).timestamp_millis(),
            ..base(Repeat::Weekly)
        };
        let tuesday = local(2026, 3, 10, 4, 1);
        let monday_slot = local(2026, 3, 9, 4, 0).timestamp_millis();
        assert_eq!(latest_slot(&s, tuesday), Some(monday_slot));
        let next = next_slot(&s, tuesday).unwrap();
        assert_eq!(next, local(2026, 3, 16, 4, 0).timestamp_millis());
    }

    #[test]
    fn repeating_schedules_count_from_the_last_run() {
        let start = local(2026, 3, 10, 12, 0);
        let s = Schedule {
            every_mins: 30,
            last_run: start.timestamp_millis(),
            ..base(Repeat::Every)
        };
        assert_eq!(due(&s, local(2026, 3, 10, 12, 29)), Due::No);
        assert_eq!(
            due(&s, local(2026, 3, 10, 12, 31)),
            Due::Run(local(2026, 3, 10, 12, 30).timestamp_millis())
        );
        assert_eq!(
            next_slot(&s, local(2026, 3, 10, 12, 10)),
            Some(local(2026, 3, 10, 12, 30).timestamp_millis())
        );
        // never run before it has a starting point
        assert_eq!(due(&Schedule { last_run: 0, ..s }, start), Due::No);
    }

    #[test]
    fn disabled_schedules_stay_quiet() {
        let s = Schedule {
            enabled: false,
            ..base(Repeat::Daily)
        };
        assert_eq!(due(&s, local(2026, 3, 10, 5, 0)), Due::No);
    }

    #[test]
    fn warnings_read_naturally() {
        assert_eq!(announce(1), "1 minute");
        assert_eq!(announce(5), "5 minutes");
    }
}
