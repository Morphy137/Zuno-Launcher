//! Timestamps APIs send (`2026-12-11T00:49:32.191Z`) and the local clock, without a date crate.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::widgets::Date;

pub const DAY: i64 = 86_400;

/// Unix seconds of an RFC 3339 / ISO 8601 timestamp (`Z` or `±hh:mm`, optional fraction).
pub fn parse_iso8601(text: &str) -> Option<i64> {
    let text = text.trim();
    let (date, rest) = text.split_once(['T', 't', ' '])?;
    let date = Date::parse(date)?;
    let split = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (clock, zone) = rest.split_at(split);
    let mut parts = clock.splitn(3, ':');
    let hour: i64 = parts.next()?.parse().ok()?;
    let minute: i64 = parts.next()?.parse().ok()?;
    let second: i64 = parts.next().unwrap_or("0").split('.').next()?.parse().ok()?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let offset = match zone.chars().next() {
        None | Some('Z' | 'z') => 0,
        Some(sign) => {
            let (h, m) = zone[1..].split_once(':').unwrap_or((&zone[1..], "0"));
            let seconds = h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60;
            if sign == '-' { -seconds } else { seconds }
        }
    };
    Some(date.ordinal() * DAY + hour * 3600 + minute * 60 + second - offset)
}

pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Seconds the local clock is ahead of UTC.
#[cfg(windows)]
pub fn local_offset() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut info = TIME_ZONE_INFORMATION::default();
    let id = unsafe { GetTimeZoneInformation(&mut info) };
    // Bias is minutes to add to local time to get UTC; daylight time has its own.
    let bias = match id {
        2 => info.Bias + info.DaylightBias,
        _ => info.Bias + info.StandardBias,
    };
    -i64::from(bias) * 60
}

#[cfg(not(windows))]
pub fn local_offset() -> i64 {
    0
}

/// Days since 1970-01-01 of the local calendar day containing `unix`.
pub fn local_day(unix: i64) -> i64 {
    (unix + local_offset()).div_euclid(DAY)
}

/// "14:05" in local time.
pub fn local_clock(unix: i64) -> String {
    let secs = (unix + local_offset()).rem_euclid(DAY);
    format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60)
}

/// The calendar date of `days` since 1970-01-01.
pub fn date_of(days: i64) -> Date {
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
    Date { year, month, day }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_parse_with_fractions_and_offsets() {
        assert_eq!(parse_iso8601("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso8601("2026-12-11T00:49:32.191Z"), parse_iso8601("2026-12-11T01:49:32+01:00"));
        assert_eq!(
            parse_iso8601("2026-12-11T00:49:32-05:00").unwrap() - parse_iso8601("2026-12-11T00:49:32Z").unwrap(),
            5 * 3600
        );
        assert_eq!(parse_iso8601("2026-12-11T00:00:00Z").unwrap() % DAY, 0);
        for bad in ["", "2026-12-11", "2026-13-01T00:00:00Z", "2026-12-11T25:00:00Z", "yesterday"] {
            assert_eq!(parse_iso8601(bad), None, "{bad}");
        }
    }

    #[test]
    fn days_convert_back_to_dates() {
        for text in ["1970-01-01", "2024-02-29", "2026-12-12", "1999-12-31"] {
            let date = Date::parse(text).unwrap();
            assert_eq!(date_of(date.ordinal()), date);
        }
    }
}
