//! Durations and dates as text.

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

pub const DATE_TIME_SECONDS: &str = "%b %d, %Y %H:%M:%S";
pub const DATE_TIME: &str = "%b %d, %Y %H:%M";
pub const DATE: &str = "%b %d %Y";
pub const SHORT_DATE_TIME: &str = "%b %d %H:%M";

pub fn date(t: Timestamp, tz: &TimeZone, layout: &str) -> String {
    t.to_zoned(tz.clone()).strftime(layout).to_string()
}

/// Days, hours, minutes and seconds.
pub fn split(d: SignedDuration) -> (i64, i64, i64, i64) {
    let total = d.as_secs().max(0);
    (total / 86400, total % 86400 / 3600, total % 3600 / 60, total % 60)
}

/// "3d 04:12:55", also with zero days.
pub fn clock(d: SignedDuration) -> String {
    let (days, h, m, s) = split(d);
    format!("{days}d {h:02}:{m:02}:{s:02}")
}

/// "3d 04:12:55", without the days when zero.
pub fn compact(d: SignedDuration) -> String {
    let s = clock(d);
    s.strip_prefix("0d ").map(str::to_string).unwrap_or(s)
}

/// Coarse, e.g. "2d 3h" or "15m".
pub fn short(d: SignedDuration) -> String {
    match split(d) {
        (0, 0, 0, s) => format!("{s}s"),
        (0, 0, m, _) => format!("{m}m"),
        (0, h, m, _) => format!("{h}h {m}m"),
        (days, h, ..) => format!("{days}d {h}h"),
    }
}

/// Names a threshold: "48 hours", "512 days (~1.4 yrs)".
pub fn milestone(d: SignedDuration) -> String {
    let hours = d.as_hours();
    if hours < 72 {
        return format!("{hours} hours");
    }
    let days = hours / 24;
    if days < 365 {
        return format!("{days} days");
    }
    format!("{days} days (~{:.1} yrs)", days as f64 / 365.25)
}

/// "48h", "512d".
pub fn short_milestone(d: SignedDuration) -> String {
    match d.as_hours() {
        h if h < 72 => format!("{h}h"),
        h => format!("{}d", h / 24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        let d = SignedDuration::from_secs;
        assert_eq!(compact(d(90)), "00:01:30");
        assert_eq!(clock(d(90)), "0d 00:01:30");
        assert_eq!(compact(d(10 * 86400 + 5)), "10d 00:00:05");
        assert_eq!(compact(d(-5)), "00:00:00");
        for (secs, want) in [(5, "5s"), (125, "2m"), (7260, "2h 1m"), (90000, "1d 1h"), (86400, "1d 0h")] {
            assert_eq!(short(d(secs)), want);
        }
        let h = SignedDuration::from_hours;
        assert_eq!(milestone(h(48)), "48 hours");
        assert_eq!(milestone(h(96)), "4 days");
        assert_eq!(milestone(h(2048 * 24)), "2048 days (~5.6 yrs)");
        assert_eq!(short_milestone(h(96)), "4d");
    }
}
