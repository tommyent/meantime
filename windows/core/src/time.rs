//! Instants, calendar dates, ISO-8601 formatting/parsing, and local time zone resolution.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const MIN_UNIX_SECS: f64 = -11_644_473_600.0;
pub const MAX_UNIX_SECS: f64 = 253_402_300_799.0;

pub fn unix_secs(t: SystemTime) -> f64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs_f64(),
        Err(e) => -e.duration().as_secs_f64(),
    }
}

pub fn try_from_unix(secs: f64) -> Option<SystemTime> {
    if !(MIN_UNIX_SECS..=MAX_UNIX_SECS).contains(&secs) {
        return None;
    }
    let d = Duration::try_from_secs_f64(secs.abs()).ok()?;
    if secs >= 0.0 {
        UNIX_EPOCH.checked_add(d)
    } else {
        UNIX_EPOCH.checked_sub(d)
    }
}

pub fn secs_between(a: SystemTime, b: SystemTime) -> f64 {
    unix_secs(b) - unix_secs(a)
}

pub fn try_add_secs(t: SystemTime, secs: f64) -> Option<SystemTime> {
    if !(MIN_UNIX_SECS..=MAX_UNIX_SECS).contains(&(unix_secs(t) + secs)) {
        return None;
    }
    let d = Duration::try_from_secs_f64(secs.abs()).ok()?;
    if secs >= 0.0 {
        t.checked_add(d)
    } else {
        t.checked_sub(d)
    }
}

/// Days since 1970-01-01 (Howard Hinnant's proleptic Gregorian algorithm).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

pub fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(y) => 29,
        2 => 28,
        _ => 30,
    }
}

/// A calendar date without time-of-day (e.g. a time entry's date).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CivilDate {
    pub year: i64,
    pub month: u32,
    pub day: u32,
}

impl CivilDate {
    pub fn new(year: i64, month: u32, day: u32) -> Option<Self> {
        if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        if !(1..=days_in_month(year, month)).contains(&day) {
            return None;
        }
        Some(Self { year, month, day })
    }

    pub fn from_day_number(days: i64) -> Self {
        let (year, month, day) = civil_from_days(days);
        Self { year, month, day }
    }

    pub fn day_number(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    pub fn add_days(self, delta: i64) -> Self {
        Self::from_day_number(self.day_number() + delta)
    }

    /// 0 = Sunday .. 6 = Saturday.
    pub fn weekday(self) -> u32 {
        (self.day_number() + 4).rem_euclid(7) as u32
    }

    pub fn format_iso(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn format_mdy(self) -> String {
        format!("{:02}/{:02}/{:04}", self.month, self.day, self.year)
    }

    pub fn parse_iso(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        if b.len() < 10 || b[4] != b'-' || b[7] != b'-' {
            return None;
        }
        let y: i64 = std::str::from_utf8(&b[0..4]).ok()?.parse().ok()?;
        let m: u32 = std::str::from_utf8(&b[5..7]).ok()?.parse().ok()?;
        let d: u32 = std::str::from_utf8(&b[8..10]).ok()?.parse().ok()?;
        Self::new(y, m, d)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CivilDateTime {
    pub date: CivilDate,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl CivilDateTime {
    pub fn at(t: SystemTime, offset_secs: i64) -> Self {
        let secs = unix_secs(t).floor() as i64 + offset_secs;
        let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
        Self {
            date: CivilDate::from_day_number(days),
            hour: (rem / 3600) as u32,
            minute: ((rem % 3600) / 60) as u32,
            second: (rem % 60) as u32,
        }
    }

    /// Wall-clock ISO-8601 without timezone offset ("2026-12-18T14:30:00"), as Freshbos expects.
    pub fn format_wall_clock(self) -> String {
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            self.date.year, self.date.month, self.date.day, self.hour, self.minute, self.second
        )
    }
}

pub fn iso8601_utc(t: SystemTime) -> String {
    let c = CivilDateTime::at(t, 0);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        c.date.year, c.date.month, c.date.day, c.hour, c.minute, c.second
    )
}

pub fn parse_iso8601(s: &str) -> Option<SystemTime> {
    let b = s.as_bytes();
    let num = |from: usize, len: usize| -> Option<i64> {
        let part = b.get(from..from + len)?;
        part.iter()
            .all(u8::is_ascii_digit)
            .then(|| std::str::from_utf8(part).ok()?.parse().ok())?
    };
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (y, mo, d, h, mi, sec) = (
        num(0, 4)?,
        num(5, 2)?,
        num(8, 2)?,
        num(11, 2)?,
        num(14, 2)?,
        num(17, 2)?,
    );
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    let mut i = 19;
    let mut fraction = 0.0;
    if b.get(i) == Some(&b'.') {
        let start = i + 1;
        i = start;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == start {
            return None;
        }
        fraction = format!("0.{}", std::str::from_utf8(&b[start..i]).ok()?)
            .parse()
            .ok()?;
    }
    let offset = match b.get(i) {
        Some(b'Z' | b'z') if i + 1 == b.len() => 0,
        Some(sign @ (b'+' | b'-')) => {
            let (oh, om) = match b.len() - i {
                6 if b[i + 3] == b':' => (num(i + 1, 2)?, num(i + 4, 2)?),
                5 => (num(i + 1, 2)?, num(i + 3, 2)?),
                _ => return None,
            };
            if oh > 23 || om > 59 {
                return None;
            }
            (oh * 3600 + om * 60) * if *sign == b'-' { -1 } else { 1 }
        }
        _ => return None,
    };
    let secs = days_from_civil(y, mo as u32, d as u32) * 86_400 + h * 3600 + mi * 60 + sec - offset;
    try_add_secs(try_from_unix(secs as f64)?, fraction)
}

pub fn relative_time(past: SystemTime, now: SystemTime) -> String {
    let secs = secs_between(past, now).max(0.0) as u64;
    if secs < 60 {
        "just now".to_owned()
    } else if secs < 3600 {
        format!("{} min ago", secs / 60)
    } else if secs < 86_400 {
        let h = secs / 3600;
        format!("{h} {} ago", if h == 1 { "hr" } else { "hrs" })
    } else {
        let d = secs / 86_400;
        format!("{d} {} ago", if d == 1 { "day" } else { "days" })
    }
}

pub trait LocalClock: Send + Sync {
    fn offset_secs(&self, t: SystemTime) -> i64;

    fn local_datetime(&self, t: SystemTime) -> CivilDateTime {
        CivilDateTime::at(t, self.offset_secs(t))
    }

    fn local_date(&self, t: SystemTime) -> CivilDate {
        self.local_datetime(t).date
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FixedClock {
    pub offset_secs: i64,
}

impl LocalClock for FixedClock {
    fn offset_secs(&self, _: SystemTime) -> i64 {
        self.offset_secs
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl LocalClock for SystemClock {
    fn offset_secs(&self, t: SystemTime) -> i64 {
        platform::offset_secs(t)
    }
}

#[cfg(unix)]
mod platform {
    use std::time::SystemTime;

    #[repr(C)]
    struct Tm {
        tm_sec: i32,
        tm_min: i32,
        tm_hour: i32,
        tm_mday: i32,
        tm_mon: i32,
        tm_year: i32,
        tm_wday: i32,
        tm_yday: i32,
        tm_isdst: i32,
        tm_gmtoff: std::ffi::c_long,
        tm_zone: *const std::ffi::c_char,
    }

    unsafe extern "C" {
        fn localtime_r(time: *const i64, result: *mut Tm) -> *mut Tm;
    }

    pub fn offset_secs(t: SystemTime) -> i64 {
        let secs = super::unix_secs(t).floor() as i64;
        let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
        let ok = unsafe { !localtime_r(&secs, tm.as_mut_ptr()).is_null() };
        if ok {
            unsafe { tm.assume_init() }.tm_gmtoff
        } else {
            0
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::time::SystemTime;

    #[repr(C)]
    #[derive(Default)]
    struct SystemTimeW {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SystemTimeToTzSpecificLocalTime(
            zone: *const std::ffi::c_void,
            universal: *const SystemTimeW,
            local: *mut SystemTimeW,
        ) -> i32;
    }

    pub fn offset_secs(t: SystemTime) -> i64 {
        let utc = super::CivilDateTime::at(t, 0);
        let universal = SystemTimeW {
            year: utc.date.year as u16,
            month: utc.date.month as u16,
            day_of_week: utc.date.weekday() as u16,
            day: utc.date.day as u16,
            hour: utc.hour as u16,
            minute: utc.minute as u16,
            second: utc.second as u16,
            milliseconds: 0,
        };
        let mut local = SystemTimeW::default();
        if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &universal, &mut local) } == 0
        {
            return 0;
        }
        let local_secs =
            super::days_from_civil(local.year as i64, local.month as u32, local.day as u32)
                * 86_400
                + local.hour as i64 * 3600
                + local.minute as i64 * 60
                + local.second as i64;
        let utc_secs = utc.date.day_number() * 86_400
            + utc.hour as i64 * 3600
            + utc.minute as i64 * 60
            + utc.second as i64;
        local_secs - utc_secs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_date_round_trips_and_arithmetic() {
        let d = CivilDate::new(2026, 12, 18).unwrap();
        assert_eq!(d.format_iso(), "2026-12-18");
        assert_eq!(CivilDate::parse_iso("2026-12-18"), Some(d));
        assert_eq!(d.add_days(-1), CivilDate::new(2026, 12, 17).unwrap());
        assert_eq!(
            CivilDate::new(2024, 2, 29).unwrap().add_days(1),
            CivilDate::new(2024, 3, 1).unwrap()
        );
        assert_eq!(CivilDate::new(2025, 2, 29), None);
    }

    #[test]
    fn wall_clock_respects_local_offset() {
        let utc = parse_iso8601("2026-12-19T02:30:00Z").unwrap();
        let est = FixedClock {
            offset_secs: -5 * 3600,
        };
        assert_eq!(
            est.local_datetime(utc).format_wall_clock(),
            "2026-12-18T21:30:00"
        );
        assert_eq!(est.local_date(utc), CivilDate::new(2026, 12, 18).unwrap());
    }
}
