//! Times and dates as LiveSplit writes them.

use std::fmt;
use std::ops::{Add, Sub};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TICKS_PER_SECOND: i64 = 10_000_000;
const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
/// The longest time read from a file: far above any Run, and low enough that adding up times never
/// overflows.
const MAX_SECONDS: i64 = 10_000 * SECONDS_PER_DAY;

/// A time or a difference between two, in LiveSplit's precision of 100 ns.
///
/// Its `Display` is the one for the player: hundredths, cut off like LiveSplit's and not rounded
/// (`1:02.34`, `-0.50`). `{:+}` puts a sign before positive times too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeSpan(i64);

impl TimeSpan {
    pub const ZERO: TimeSpan = TimeSpan(0);

    pub const fn from_millis(millis: i64) -> TimeSpan {
        TimeSpan(millis * (TICKS_PER_SECOND / 1000))
    }

    /// Reads .NET's `[-][d.]hh:mm:ss[.fffffff]`; the hours and minutes may be missing.
    pub(super) fn parse(text: &str) -> Option<TimeSpan> {
        let text = text.trim();
        let (negative, text) = text.strip_prefix('-').map_or((false, text), |rest| (true, rest));
        let (days, clock) = match text.split_once('.') {
            Some((days, clock)) if clock.contains(':') => (number(days)?, clock),
            _ => (0, text),
        };
        let (clock, fraction) = clock.split_once('.').unwrap_or((clock, "0"));
        number(fraction.get(..1)?)?;
        if !fraction.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let ticks = fraction.bytes().chain(std::iter::repeat(b'0')).take(7);
        let ticks = ticks.fold(0, |sum, digit| sum * 10 + i64::from(digit - b'0'));
        let mut seconds = 0;
        let mut parts = 0;
        for part in clock.split(':') {
            parts += 1;
            seconds = number(part)?.checked_add(seconds * 60)?;
            if parts > 3 || seconds > MAX_SECONDS {
                return None;
            }
        }
        let seconds = days.checked_mul(SECONDS_PER_DAY)?.checked_add(seconds)?;
        if seconds > MAX_SECONDS {
            return None;
        }
        let total = seconds * TICKS_PER_SECOND + ticks;
        Some(TimeSpan(if negative { -total } else { total }))
    }

    /// The form [`TimeSpan::parse`] reads, as .NET writes it.
    pub(super) fn to_lss(self) -> String {
        let ticks = self.0.unsigned_abs();
        let (seconds, fraction) = (ticks / TICKS_PER_SECOND as u64, ticks % TICKS_PER_SECOND as u64);
        let (days, seconds) = (seconds / SECONDS_PER_DAY as u64, seconds % SECONDS_PER_DAY as u64);
        let sign = if self.0 < 0 { "-" } else { "" };
        let days = if days > 0 {
            format!("{days}.")
        } else {
            String::new()
        };
        let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        format!("{sign}{days}{h:02}:{m:02}:{s:02}.{fraction:07}")
    }

    /// The length of this time, for one that isn't negative.
    pub(super) fn duration(self) -> Duration {
        Duration::from_nanos(self.0.max(0) as u64 * 100)
    }
}

/// A number of digits only: no sign, no space.
fn number(text: &str) -> Option<i64> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

impl From<Duration> for TimeSpan {
    fn from(duration: Duration) -> TimeSpan {
        TimeSpan((duration.as_nanos() / 100).min((MAX_SECONDS * TICKS_PER_SECOND) as u128) as i64)
    }
}

impl Add for TimeSpan {
    type Output = TimeSpan;
    fn add(self, other: TimeSpan) -> TimeSpan {
        TimeSpan(self.0.saturating_add(other.0))
    }
}

impl Sub for TimeSpan {
    type Output = TimeSpan;
    fn sub(self, other: TimeSpan) -> TimeSpan {
        TimeSpan(self.0.saturating_sub(other.0))
    }
}

impl fmt::Display for TimeSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hundredths = self.0.unsigned_abs() / (TICKS_PER_SECOND as u64 / 100);
        let sign = match self.0 {
            ..0 => "-",
            _ if f.sign_plus() => "+",
            _ => "",
        };
        let (h, m) = (hundredths / 360_000, hundredths / 6000 % 60);
        let (s, c) = (hundredths / 100 % 60, hundredths % 100);
        match (h, m) {
            (0, 0) => write!(f, "{sign}{s}.{c:02}"),
            (0, _) => write!(f, "{sign}{m}:{s:02}.{c:02}"),
            _ => write!(f, "{sign}{h}:{m:02}:{s:02}.{c:02}"),
        }
    }
}

/// Reads LiveSplit's `MM/dd/yyyy HH:mm:ss`, in UTC. `None` for anything else.
pub(super) fn parse_date(text: &str) -> Option<SystemTime> {
    let (date, clock) = text.trim().split_once(' ')?;
    let mut date = date.split('/').map(number);
    let (month, day, year) = (date.next()??, date.next()??, date.next()??);
    let mut clock = clock.split(':').map(number);
    let (h, m, s) = (clock.next()??, clock.next()??, clock.next()??);
    let valid = (1..=12).contains(&month) && (1..=31).contains(&day) && (1..=9999).contains(&year);
    if !valid || h > 23 || m > 59 || s > 60 || date.next().is_some() || clock.next().is_some() {
        return None;
    }
    let seconds = days_from_civil(year, month, day) * SECONDS_PER_DAY + h * 3600 + m * 60 + s;
    let length = Duration::from_secs(seconds.unsigned_abs());
    if seconds < 0 {
        UNIX_EPOCH.checked_sub(length)
    } else {
        UNIX_EPOCH.checked_add(length)
    }
}

/// The form [`parse_date`] reads. A clock set before 1970 gives 1970.
pub(super) fn date_to_lss(date: SystemTime) -> String {
    let seconds = date.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let (year, month, day) = civil_from_days(seconds / SECONDS_PER_DAY);
    let clock = seconds % SECONDS_PER_DAY;
    let (h, m, s) = (clock / 3600, clock / 60 % 60, clock % 60);
    format!("{month:02}/{day:02}/{year:04} {h:02}:{m:02}:{s:02}")
}

/// Days from 1970-01-01 to a date, counting years from March so a leap day comes last.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    year * 365 + year / 4 - year / 100 + year / 400 + day_of_year - 719_468
}

/// The other way round, for days from 1970 on.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day_of_year = day - (365 * year + year / 4 - year / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let month = (shifted + 2) % 12 + 1;
    let year = era * 400 + year + i64::from(month <= 2);
    (year, month, day_of_year - (153 * shifted + 2) / 5 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_and_write_in_livesplits_form() {
        for text in [
            "00:00:00.0000000",
            "01:02:03.4567890",
            "-00:00:01.5000000",
            "2.03:04:05.0000001",
        ] {
            assert_eq!(TimeSpan::parse(text).unwrap().to_lss(), text);
        }
        assert_eq!(TimeSpan::parse("00:01:02"), Some(TimeSpan::from_millis(62_000)));
        // livesplit-core writes nanoseconds.
        assert_eq!(
            TimeSpan::parse("00:00:01.500000099"),
            Some(TimeSpan::from_millis(1500))
        );
        for text in [
            "",
            "abc",
            "1:2:3:4",
            "00:00:01.",
            "00:-1:00",
            "1.-2:00:00",
            "99999999999999999999",
            "1.é",
        ] {
            assert_eq!(TimeSpan::parse(text), None, "{text}");
        }
        assert_eq!(TimeSpan::parse("9223372036854775807.00:00:00"), None);
    }

    #[test]
    fn times_show_hundredths() {
        let shown = |millis| TimeSpan::from_millis(millis).to_string();
        assert_eq!(shown(9_999), "9.99");
        assert_eq!(shown(62_340), "1:02.34");
        assert_eq!(shown(3_600_000), "1:00:00.00");
        assert_eq!(shown(-500), "-0.50");
        assert_eq!(format!("{:+}", TimeSpan::from_millis(500)), "+0.50");
    }

    #[test]
    fn dates_read_and_write_in_livesplits_form() {
        for text in [
            "02/29/2024 23:59:59",
            "03/01/2024 00:00:00",
            "12/31/1999 12:00:00",
            "01/01/1970 00:00:00",
        ] {
            assert_eq!(date_to_lss(parse_date(text).unwrap()), text);
        }
        let known = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(date_to_lss(known), "11/14/2023 22:13:20");
        for text in [
            "",
            "2024-02-29 00:00:00",
            "13/01/2024 00:00:00",
            "01/01/2024 24:00:00",
        ] {
            assert_eq!(parse_date(text), None, "{text}");
        }
    }
}
