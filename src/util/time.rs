//! Timestamp conversion and formatting.
//!
//! Log timestamps are the player's local wall-clock time. Each login line records the
//! session's timezone offset, so we can recover UTC exactly and display in any zone.

use crate::model::store::TZ_UNKNOWN;
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike, Utc};

#[derive(Clone, Debug, PartialEq)]
pub enum TzChoice {
    Local,
    Named(chrono_tz::Tz),
}

impl TzChoice {
    pub fn from_setting(s: &Option<String>) -> Self {
        match s {
            Some(name) => name.parse::<chrono_tz::Tz>().map(TzChoice::Named).unwrap_or(TzChoice::Local),
            None => TzChoice::Local,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TimeFmt {
    pub hour12: bool,
    pub seconds: bool,
    pub tz: TzChoice,
}

impl Default for TimeFmt {
    fn default() -> Self {
        Self { hour12: true, seconds: false, tz: TzChoice::Local }
    }
}

pub fn naive_of(secs: i64) -> NaiveDateTime {
    DateTime::<Utc>::from_timestamp(secs, 0).map(|d| d.naive_utc()).unwrap_or_default()
}

/// UTC seconds for a log timestamp.
pub fn utc_of(naive_secs: i64, tz_off: i32) -> i64 {
    if tz_off != TZ_UNKNOWN {
        naive_secs - tz_off as i64
    } else {
        let n = naive_of(naive_secs);
        match Local.from_local_datetime(&n).earliest() {
            Some(dt) => dt.timestamp(),
            None => naive_secs,
        }
    }
}

/// Convert UTC seconds to wall-clock time in the chosen zone.
pub fn display_dt(utc: i64, tz: &TzChoice) -> NaiveDateTime {
    let Some(u) = DateTime::<Utc>::from_timestamp(utc, 0) else { return NaiveDateTime::default() };
    match tz {
        TzChoice::Local => u.with_timezone(&Local).naive_local(),
        TzChoice::Named(z) => u.with_timezone(z).naive_local(),
    }
}

pub fn fmt_time(dt: &NaiveDateTime, f: &TimeFmt) -> String {
    let (h, m, s) = (dt.hour(), dt.minute(), dt.second());
    if f.hour12 {
        let (h12, ampm) = match h {
            0 => (12, "AM"),
            1..=11 => (h, "AM"),
            12 => (12, "PM"),
            _ => (h - 12, "PM"),
        };
        if f.seconds { format!("{h12}:{m:02}:{s:02} {ampm}") } else { format!("{h12}:{m:02} {ampm}") }
    } else if f.seconds {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{h:02}:{m:02}")
    }
}

pub fn fmt_date_long(d: &NaiveDate) -> String {
    d.format("%A, %-d %B %Y").to_string()
}

pub fn fmt_full(dt: &NaiveDateTime, f: &TimeFmt) -> String {
    let t = fmt_time(dt, &TimeFmt { seconds: true, ..f.clone() });
    format!("{} {}, {}", dt.format("%a %-d %b"), dt.year(), t)
}

/// "3 days ago", "just now", "in 2 hours".
pub fn relative(utc: i64, now: i64) -> String {
    let d = now - utc;
    let (future, d) = if d < 0 { (true, -d) } else { (false, d) };
    let s = if d < 45 {
        return "just now".into();
    } else if d < 90 {
        "1 minute".to_string()
    } else if d < 3600 {
        format!("{} minutes", (d + 30) / 60)
    } else if d < 5400 {
        "1 hour".to_string()
    } else if d < 86400 {
        format!("{} hours", (d + 1800) / 3600)
    } else if d < 172800 {
        "1 day".to_string()
    } else if d < 30 * 86400 {
        format!("{} days", d / 86400)
    } else if d < 365 * 86400 {
        let mo = d / (30 * 86400);
        if mo <= 1 { "1 month".to_string() } else { format!("{mo} months") }
    } else {
        let y = d / (365 * 86400);
        if y <= 1 { "1 year".to_string() } else { format!("{y} years") }
    };
    if future { format!("in {s}") } else { format!("{s} ago") }
}

pub fn duration_short(secs: i64) -> String {
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{m}m {}s", secs % 60)
    }
}

pub fn now_utc() -> i64 {
    Utc::now().timestamp()
}

/// Name of the system timezone, for display.
pub fn local_tz_name() -> String {
    iana_time_zone::get_timezone().unwrap_or_else(|_| "Local".into())
}

/// Parse `YYYY-MM-DD`, `YY-MM-DD` or `DD/MM/YYYY` into a date.
pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(d);
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%y-%m-%d") {
        return Some(d);
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%d/%m/%Y") {
        return Some(d);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats() {
        let dt = NaiveDate::from_ymd_opt(2026, 11, 24).unwrap().and_hms_opt(13, 5, 9).unwrap();
        assert_eq!(fmt_time(&dt, &TimeFmt { hour12: true, seconds: false, tz: TzChoice::Local }), "1:05 PM");
        assert_eq!(fmt_time(&dt, &TimeFmt { hour12: false, seconds: true, tz: TzChoice::Local }), "13:05:09");
        assert_eq!(relative(0, 3 * 86400 + 5), "3 days ago");
        assert_eq!(utc_of(13 * 3600, 13 * 3600), 0);
    }
}
