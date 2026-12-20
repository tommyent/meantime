//! Pure time math, rounding, entry-date clipping, today totals, notes preview, and list retention.
//! Mirrors `Sources/TimeMath.swift` and `Sources/SelfCheck.swift` from the Mac app.

use crate::model::{Catalog, ProjectCompletion, PushRecord, RoundDirection, TimerDraft};
use crate::time::{CivilDate, CivilDateTime, LocalClock, try_add_secs};
use std::collections::HashMap;
use std::time::SystemTime;

pub fn elapsed_parts(t: f64) -> (u32, u32, u32) {
    let s = t.max(0.0).trunc() as u64;
    let hours = (s / 3600).min(u64::from(u32::MAX)) as u32;
    let minutes = ((s % 3600) / 60) as u32;
    let seconds = (s % 60) as u32;
    (hours, minutes, seconds)
}

/// "1:24:37" — hours unpadded, like a stopwatch.
pub fn format_hms(t: f64) -> String {
    let (h, m, s) = elapsed_parts(t);
    format!("{h}:{m:02}:{s:02}")
}

/// "1:30" — for pushed/rounded durations and tray tooltip/summary.
pub fn format_hm(t: f64) -> String {
    let (h, m, _) = elapsed_parts(t);
    format!("{h}:{m:02}")
}

pub fn duration_from_parts(hours: u32, minutes: u32, seconds: u32) -> Option<f64> {
    if minutes >= 60 || seconds >= 60 {
        return None;
    }
    let total = u64::from(hours)
        .checked_mul(3600)?
        .checked_add(u64::from(minutes) * 60 + u64::from(seconds))?;
    Some(total as f64)
}

/// A running clock can exceed the typing limit; displaying its value must preserve it.
pub fn time_unit_value(digits: &str, current: u32, upper_bound: u32) -> u32 {
    let parsed = match digits.parse::<u32>() {
        Ok(n) => n,
        // Too many digits is over any limit, not zero.
        Err(e) if *e.kind() == std::num::IntErrorKind::PosOverflow => u32::MAX,
        Err(_) => 0,
    };
    if parsed == current {
        current
    } else {
        parsed.min(upper_bound)
    }
}

/// Round for billing. `increment_minutes == 0` rounds to the nearest whole minute (< 30s -> 0).
/// Otherwise 15 or 30:
/// - `Nearest`: any time under half an increment still bills one, so a real stint never pushes zero.
/// - `Up`: always the next increment.
/// - `Down`: floor — under one increment becomes 0 (refused at push).
pub fn round_for_push(t: f64, increment_minutes: u32, direction: RoundDirection) -> f64 {
    // Whole seconds first, as the clock shows them: 0:15:00.12 must not bill as 0:30.
    let t = t.max(0.0).trunc();
    if increment_minutes == 0 {
        return (t / 60.0).round() * 60.0;
    }
    if t <= 0.0 {
        return 0.0;
    }
    let inc = f64::from(increment_minutes * 60);
    match direction {
        RoundDirection::Up => (t / inc).ceil() * inc,
        RoundDirection::Down => (t / inc).floor() * inc,
        RoundDirection::Nearest => {
            let r = (t / inc).round() * inc;
            if r < inc { inc } else { r }
        }
    }
}

/// `started_at` for the Freshbos entry: `(now - duration)` in local wall-clock time if that lands
/// on `entry_date`; otherwise `09:00:00` local on `entry_date` so evening/early-morning or
/// backdated entries never spill onto the wrong calendar day.
pub fn started_at(
    entry_date: CivilDate,
    duration_secs: f64,
    now: SystemTime,
    clock: &dyn LocalClock,
) -> CivilDateTime {
    if let Some(candidate) = try_add_secs(now, -duration_secs.max(0.0)) {
        let local = clock.local_datetime(candidate);
        if local.date == entry_date {
            return local;
        }
    }
    CivilDateTime {
        date: entry_date,
        hour: 9,
        minute: 0,
        second: 0,
    }
}

/// Total seconds and entry count pushed on `day`'s local calendar day.
pub fn today_total(log: &[PushRecord], day: CivilDate, clock: &dyn LocalClock) -> (f64, usize) {
    let mut seconds = 0.0;
    let mut entries = 0;
    for r in log {
        if r.error.is_none() && clock.local_date(r.at) == day {
            seconds += r.seconds;
            entries += 1;
        }
    }
    (seconds, entries)
}

/// Seconds pushed on `day` for one client/project pair.
pub fn today_project_total(
    log: &[PushRecord],
    day: CivilDate,
    client_id: Option<i64>,
    project_id: Option<i64>,
    clock: &dyn LocalClock,
) -> f64 {
    if project_id.is_none() {
        return 0.0;
    }
    log.iter()
        .filter(|r| {
            r.error.is_none()
                && clock.local_date(r.at) == day
                && r.client_id == client_id
                && r.project_id == project_id
        })
        .map(|r| r.seconds)
        .sum()
}

pub fn today_summary(seconds: f64, entries: usize) -> String {
    if entries == 0 {
        "Nothing pushed today".to_owned()
    } else {
        format!(
            "{} pushed today · {} {}",
            format_hm(seconds),
            entries,
            if entries == 1 { "entry" } else { "entries" }
        )
    }
}

/// First non-blank line and line count ignoring trailing blank lines.
pub fn notes_preview(note: &str) -> (String, usize) {
    if note.is_empty() {
        return (String::new(), 0);
    }
    let normalized = note.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let trimmed_count = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .map_or(0, |last| last + 1);
    let first = lines
        .iter()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_owned();
    (first, trimmed_count)
}

pub fn project_completions(catalog: &Catalog) -> Vec<ProjectCompletion> {
    let pairs: Vec<(i64, i64, String)> = catalog
        .projects
        .iter()
        .filter_map(|p| {
            let cid = p.client_id?;
            let c = catalog.clients.iter().find(|c| c.id == cid)?;
            Some((cid, p.id, format!("{} › {}", c.display_name(), p.title)))
        })
        .collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for (_, _, label) in &pairs {
        *counts.entry(label.as_str()).or_insert(0) += 1;
    }
    pairs
        .iter()
        .map(|(cid, pid, label)| {
            let completion = if counts[label.as_str()] > 1 {
                format!("{label} (#{pid})")
            } else {
                label.clone()
            };
            ProjectCompletion {
                client_id: *cid,
                project_id: *pid,
                label: label.clone(),
                completion,
            }
        })
        .collect()
}

pub fn project_pair_for_completion(text: &str, catalog: &Catalog) -> Option<(i64, i64)> {
    let hits: Vec<_> = project_completions(catalog)
        .into_iter()
        .filter(|c| c.completion == text)
        .collect();
    if hits.len() == 1 {
        Some((hits[0].client_id, hits[0].project_id))
    } else {
        None
    }
}

pub fn timer_has_custom_date(d: &TimerDraft, clock: &dyn LocalClock) -> bool {
    d.custom_entry_date
        .unwrap_or_else(|| d.entry_date != clock.local_date(d.created_at))
}

pub fn timer_configured(d: &TimerDraft, clock: &dyn LocalClock) -> bool {
    d.client_id.is_some()
        || d.project_id.is_some()
        || d.service_id.is_some()
        || !d.note.is_empty()
        || !d.billable
        || timer_has_custom_date(d, clock)
}

pub fn timer_worth_keeping(d: &TimerDraft, now: SystemTime, clock: &dyn LocalClock) -> bool {
    d.elapsed(now) >= 1.0 || timer_configured(d, clock)
}

pub fn timers_pruning_blanks(
    timers: Vec<TimerDraft>,
    current_id: &str,
    now: SystemTime,
    clock: &dyn LocalClock,
) -> Vec<TimerDraft> {
    timers
        .into_iter()
        .filter(|d| d.id == current_id || timer_worth_keeping(d, now, clock))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FbClient, FbProject};
    use crate::time::{FixedClock, parse_iso8601, try_add_secs, try_from_unix};

    const EST: FixedClock = FixedClock {
        offset_secs: -5 * 3600,
    };

    #[test]
    fn elapsed_and_formatting_match_mac() {
        let now = try_from_unix(1_700_000_000.0).unwrap();
        let mut d = TimerDraft::new(now, &EST);
        d.running_since = try_add_secs(now, -120.0);
        assert!((d.elapsed(now) - 120.0).abs() < 0.01);
        d.accumulated = 60.0;
        d.running_since = try_add_secs(now, -30.0);
        assert!((d.elapsed(now) - 90.0).abs() < 0.01);
        d.running_since = Some(now);
        assert_eq!(
            d.elapsed(try_add_secs(now, -30.0).unwrap()),
            60.0,
            "clock rollback cannot subtract"
        );

        // Evaluating at last input preserves banked time.
        d.accumulated = 600.0;
        d.running_since = try_add_secs(now, -600.0);
        assert_eq!(d.elapsed(try_add_secs(now, -300.0).unwrap()), 900.0);
        assert_eq!(d.elapsed(try_add_secs(now, -900.0).unwrap()), 600.0);

        assert_eq!(format_hms(90.0), "0:01:30");
        assert_eq!(format_hms(5025.0), "1:23:45");
        assert_eq!(format_hm(5400.0), "1:30");
        assert_eq!(elapsed_parts(601.0), (0, 10, 1));
        assert_eq!(duration_from_parts(0, 10, 0), Some(600.0));
        assert_eq!(duration_from_parts(0, 60, 0), None);
        assert_eq!(duration_from_parts(1000, 0, 1), Some(3_600_001.0));
        assert_eq!(time_unit_value("1000", 1000, 999), 1000);
        assert_eq!(time_unit_value("1000", 0, 999), 999);
        assert_eq!(time_unit_value("", 59, 59), 0);
        // Digits too long for u32 are still "more than the limit", not 0.
        assert_eq!(time_unit_value("9999999999999", 5, 59), 59);
        assert_eq!(time_unit_value("99999999999999999999", 0, 999), 999);
    }

    #[test]
    fn rounding_matches_mac_boundaries() {
        assert_eq!(round_for_push(0.0, 15, RoundDirection::Nearest), 0.0);
        assert_eq!(round_for_push(60.0, 0, RoundDirection::Nearest), 60.0);
        assert_eq!(round_for_push(60.0, 15, RoundDirection::Nearest), 900.0);
        assert_eq!(
            round_for_push(22.0 * 60.0, 15, RoundDirection::Nearest),
            900.0
        );
        assert_eq!(
            round_for_push(23.0 * 60.0, 15, RoundDirection::Nearest),
            1800.0
        );
        assert_eq!(
            round_for_push(8.0 * 60.0, 30, RoundDirection::Nearest),
            1800.0
        );

        assert_eq!(round_for_push(60.0, 15, RoundDirection::Up), 900.0);
        assert_eq!(round_for_push(15.0 * 60.0, 15, RoundDirection::Up), 900.0);
        assert_eq!(round_for_push(16.0 * 60.0, 15, RoundDirection::Up), 1800.0);

        assert_eq!(round_for_push(14.0 * 60.0, 15, RoundDirection::Down), 0.0);
        assert_eq!(round_for_push(16.0 * 60.0, 15, RoundDirection::Down), 900.0);
        assert_eq!(
            round_for_push(44.0 * 60.0, 30, RoundDirection::Down),
            1800.0
        );

        for (input, expected) in [
            (0, 0),
            (1, 0),
            (29, 0),
            (30, 60),
            (59, 60),
            (60, 60),
            (61, 60),
            (89, 60),
            (90, 120),
        ] {
            assert_eq!(
                round_for_push(f64::from(input), 0, RoundDirection::Nearest),
                f64::from(expected)
            );
        }

        // Sub-seconds never cross an increment: the clock shows whole seconds.
        assert_eq!(round_for_push(900.12, 15, RoundDirection::Up), 900.0);
        assert_eq!(round_for_push(1800.5, 30, RoundDirection::Up), 1800.0);
        assert_eq!(round_for_push(900.9, 15, RoundDirection::Nearest), 900.0);
        assert_eq!(round_for_push(960.4, 15, RoundDirection::Down), 900.0);
        assert_eq!(round_for_push(0.5, 15, RoundDirection::Nearest), 0.0);

        for increment in [15, 30] {
            let secs = f64::from(increment * 60);
            assert_eq!(
                round_for_push(secs - 1.0, increment, RoundDirection::Down),
                0.0
            );
            assert_eq!(round_for_push(secs, increment, RoundDirection::Up), secs);
            assert_eq!(
                round_for_push(secs + 1.0, increment, RoundDirection::Up),
                secs * 2.0
            );
            assert_eq!(
                round_for_push(secs * 1.5 - 1.0, increment, RoundDirection::Nearest),
                secs
            );
            assert_eq!(
                round_for_push(secs * 1.5, increment, RoundDirection::Nearest),
                secs * 2.0
            );
        }
    }

    #[test]
    fn started_at_clips_to_nine_am_on_day_spill_or_backdate() {
        // 2026-08-29 15:00 local (EST = UTC-5 -> 20:00Z)
        let afternoon = parse_iso8601("2026-08-29T20:00:00Z").unwrap();
        let aug29 = CivilDate::new(2026, 8, 29).unwrap();
        let s = started_at(aug29, 3600.0, afternoon, &EST);
        assert_eq!(s.format_wall_clock(), "2026-08-29T14:00:00");

        // 2026-08-29 00:10 local (05:10Z) minus 2 hours would spill to Aug 28 -> clip to 09:00.
        let early = parse_iso8601("2026-08-29T05:10:00Z").unwrap();
        let clipped = started_at(aug29, 7200.0, early, &EST);
        assert_eq!(clipped.format_wall_clock(), "2026-08-29T09:00:00");

        // Backdated entry date -> 09:00 on that date.
        let aug27 = CivilDate::new(2026, 8, 27).unwrap();
        let backdated = started_at(aug27, 1800.0, afternoon, &EST);
        assert_eq!(backdated.format_wall_clock(), "2026-08-27T09:00:00");
    }

    #[test]
    fn today_totals_and_notes_preview_and_completions() {
        let now = parse_iso8601("2026-12-18T17:00:00Z").unwrap(); // 12:00 EST
        let today = EST.local_date(now);
        let log = vec![
            PushRecord {
                at: now,
                seconds: 900.0,
                client_id: Some(1),
                project_id: Some(10),
                entry_id: Some(1),
                requested: Some(900.0),
                service_id: None,
                note: None,
                billable: Some(true),
                entry_date: Some(today),
                error: None,
            },
            PushRecord {
                at: try_add_secs(now, -3600.0).unwrap(),
                seconds: 1800.0,
                client_id: Some(1),
                project_id: Some(10),
                entry_id: Some(2),
                requested: Some(1800.0),
                service_id: None,
                note: None,
                billable: Some(true),
                entry_date: Some(today),
                error: None,
            },
            PushRecord {
                at: try_add_secs(now, -90_000.0).unwrap(),
                seconds: 3600.0,
                client_id: Some(1),
                project_id: Some(10),
                entry_id: Some(3),
                requested: Some(3600.0),
                service_id: None,
                note: None,
                billable: Some(true),
                entry_date: None,
                error: None,
            },
            PushRecord {
                at: now,
                seconds: 600.0,
                client_id: Some(2),
                project_id: Some(20),
                entry_id: Some(4),
                requested: Some(600.0),
                service_id: None,
                note: None,
                billable: Some(true),
                entry_date: Some(today),
                error: None,
            },
            PushRecord {
                at: now,
                seconds: 0.0,
                client_id: Some(1),
                project_id: Some(10),
                entry_id: None,
                requested: Some(900.0),
                service_id: None,
                note: None,
                billable: Some(true),
                entry_date: Some(today),
                error: Some("network".into()),
            },
        ];
        assert_eq!(today_total(&log, today, &EST), (3300.0, 3));
        assert_eq!(
            today_project_total(&log, today, Some(1), Some(10), &EST),
            2700.0
        );
        assert_eq!(today_project_total(&log, today, None, None, &EST), 0.0);
        assert_eq!(today_summary(0.0, 0), "Nothing pushed today");
        assert_eq!(today_summary(7200.0, 1), "2:00 pushed today · 1 entry");
        assert_eq!(today_summary(5400.0, 2), "1:30 pushed today · 2 entries");

        assert_eq!(notes_preview(""), ("".into(), 0));
        assert_eq!(notes_preview("  \n\t"), ("".into(), 0));
        assert_eq!(
            notes_preview("\n  Second line  \nthird\n\n"),
            ("Second line".into(), 3)
        );
        assert_eq!(notes_preview("a\r\nb"), ("a".into(), 2));

        let catalog = Catalog {
            clients: vec![
                FbClient {
                    id: 1,
                    organization: Some("Acme".into()),
                    fname: None,
                    lname: None,
                    vis_state: None,
                },
                FbClient {
                    id: 2,
                    organization: Some("Globex".into()),
                    fname: None,
                    lname: None,
                    vis_state: None,
                },
            ],
            projects: vec![
                FbProject {
                    id: 10,
                    title: "Site".into(),
                    client_id: Some(1),
                    complete: None,
                    active: None,
                },
                FbProject {
                    id: 11,
                    title: "Site".into(),
                    client_id: Some(1),
                    complete: None,
                    active: None,
                },
                FbProject {
                    id: 12,
                    title: "Blog".into(),
                    client_id: Some(1),
                    complete: None,
                    active: None,
                },
                FbProject {
                    id: 20,
                    title: "Site".into(),
                    client_id: Some(2),
                    complete: None,
                    active: None,
                },
                FbProject {
                    id: 30,
                    title: "Orphan".into(),
                    client_id: Some(9),
                    complete: None,
                    active: None,
                },
            ],
            services: vec![],
            pulled_at: None,
        };
        let completions: Vec<String> = project_completions(&catalog)
            .into_iter()
            .map(|c| c.completion)
            .collect();
        assert_eq!(
            completions,
            [
                "Acme › Site (#10)",
                "Acme › Site (#11)",
                "Acme › Blog",
                "Globex › Site"
            ]
        );
        assert_eq!(
            project_pair_for_completion("Acme › Site (#11)", &catalog),
            Some((1, 11))
        );
        assert_eq!(project_pair_for_completion("Acme › Site", &catalog), None);
    }
}
