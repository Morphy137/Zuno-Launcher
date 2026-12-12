//! Reset rules. Instants are Unix seconds; a "wall" value is the same clock shifted to a zone, so
//! `wall / 86400` is the day number there. Game servers use fixed offsets (no daylight saving);
//! [`Region::Local`] follows the PC's time zone, daylight saving included.

use serde::{Deserialize, Serialize};

use super::super::Date;

const DAY: i64 = 86_400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Region {
    Asia,
    America,
    Europe,
    TwHkMo,
    /// The PC's own time zone.
    #[default]
    Local,
}

impl Region {
    pub const ALL: [Region; 5] = [Self::Asia, Self::America, Self::Europe, Self::TwHkMo, Self::Local];

    /// Server offset from UTC in minutes; `None` follows the PC.
    pub fn offset_minutes(self) -> Option<i32> {
        match self {
            Self::Asia | Self::TwHkMo => Some(8 * 60),
            Self::America => Some(-5 * 60),
            Self::Europe => Some(60),
            Self::Local => None,
        }
    }
}

/// The current instant and the PC's UTC offset (seconds) at any instant.
#[derive(Clone, Copy)]
pub struct Clock<'a> {
    pub now: i64,
    pub local_offset: &'a dyn Fn(i64) -> i64,
}

impl std::fmt::Debug for Clock<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clock").field("now", &self.now).finish_non_exhaustive()
    }
}

impl Clock<'_> {
    pub fn offset(&self, region: Region, utc: i64) -> i64 {
        region.offset_minutes().map_or_else(|| (self.local_offset)(utc), |m| i64::from(m) * 60)
    }

    pub fn to_wall(&self, region: Region, utc: i64) -> i64 {
        utc + self.offset(region, utc)
    }

    pub fn to_utc(&self, region: Region, wall: i64) -> i64 {
        // Two passes settle on the right side of a daylight saving change.
        let guess = wall - self.offset(region, wall);
        wall - self.offset(region, guess)
    }

    /// The instant of `minute` after midnight on day number `day` in `region`.
    pub fn at(&self, region: Region, day: i64, minute: u32) -> i64 {
        self.to_utc(region, day * DAY + i64::from(minute) * 60)
    }

    /// First day number whose reset at `minute` is still ahead.
    fn first_day_ahead(&self, region: Region, minute: u32) -> i64 {
        let day = self.to_wall(region, self.now).div_euclid(DAY) - 1;
        (day..).find(|&d| self.at(region, d, minute) > self.now).expect("a later day exists")
    }

    fn next_daily_day(&self, region: Region, minute: u32) -> i64 {
        self.first_day_ahead(region, minute)
    }

    pub fn next_daily(&self, region: Region, minute: u32) -> i64 {
        self.at(region, self.next_daily_day(region, minute), minute)
    }

    /// The reset that last passed (at or before now).
    pub fn prev_daily(&self, region: Region, minute: u32) -> i64 {
        self.at(region, self.next_daily_day(region, minute) - 1, minute)
    }

    /// `weekday` 0 = Monday.
    fn next_weekly_day(&self, region: Region, weekday: u8, minute: u32) -> i64 {
        let first = self.first_day_ahead(region, minute);
        first + (i64::from(weekday % 7) - weekday_of(first)).rem_euclid(7)
    }

    pub fn next_weekly(&self, region: Region, weekday: u8, minute: u32) -> i64 {
        self.at(region, self.next_weekly_day(region, weekday, minute), minute)
    }

    pub fn prev_weekly(&self, region: Region, weekday: u8, minute: u32) -> i64 {
        self.at(region, self.next_weekly_day(region, weekday, minute) - 7, minute)
    }

    fn next_every_day(&self, region: Region, anchor: Date, days: u32, minute: u32) -> i64 {
        let (anchor, step) = (anchor.ordinal(), i64::from(days.max(1)));
        let first = self.first_day_ahead(region, minute);
        if first <= anchor { anchor } else { anchor + (first - anchor + step - 1) / step * step }
    }

    /// Resets every `days` days starting at `anchor`.
    pub fn next_every(&self, region: Region, anchor: Date, days: u32, minute: u32) -> i64 {
        self.at(region, self.next_every_day(region, anchor, days, minute), minute)
    }

    /// The reset of the cycle that just ended; `None` before `anchor`.
    pub fn prev_every(&self, region: Region, anchor: Date, days: u32, minute: u32) -> Option<i64> {
        let day = self.next_every_day(region, anchor, days, minute) - i64::from(days.max(1));
        (day >= anchor.ordinal()).then(|| self.at(region, day, minute))
    }
}

/// Weekday of a day number, 0 = Monday (1970-01-01 was a Thursday).
pub fn weekday_of(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

/// The calendar date of a day number (inverse of [`Date::ordinal`]).
pub fn date_of(day: i64) -> Date {
    // Howard Hinnant's civil_from_days.
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Date { year: (yoe + era * 400 + i64::from(m <= 2)) as i32, month: m, day: d }
}

/// The current instant.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Seconds the PC's time zone adds to UTC at `utc`.
#[cfg(windows)]
pub fn system_offset(utc: i64) -> i64 {
    use windows::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime},
    };
    /// 1601-01-01 to 1970-01-01 in seconds.
    const EPOCH_GAP: i64 = 11_644_473_600;
    let ticks = ((utc + EPOCH_GAP).max(0) as u64) * 10_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut system, mut local, mut back) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    // SAFETY: every pointer is a valid local for the duration of the call.
    let converted = unsafe {
        FileTimeToSystemTime(&file, &mut system).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &system, &mut local).is_ok()
            && SystemTimeToFileTime(&local, &mut back).is_ok()
    };
    if !converted {
        return 0;
    }
    let local_ticks = (u64::from(back.dwHighDateTime) << 32) | u64::from(back.dwLowDateTime);
    (local_ticks as i64 - ticks as i64) / 10_000_000
}

/// Now, in the PC's time zone.
#[cfg(windows)]
pub fn system_clock() -> Clock<'static> {
    Clock { now: unix_now(), local_offset: &system_offset }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    /// `YYYY-MM-DD HH:MM` UTC.
    fn utc(date: &str, hour: i64, minute: i64) -> i64 {
        d(date).ordinal() * DAY + hour * 3_600 + minute * 60
    }

    fn clock(now: i64) -> Clock<'static> {
        Clock { now, local_offset: &|_| 0 }
    }

    #[test]
    fn day_numbers_round_trip_and_know_their_weekday() {
        for date in ["1970-01-01", "2026-02-28", "2028-02-29", "2026-12-31"] {
            assert_eq!(date_of(d(date).ordinal()), d(date));
        }
        assert_eq!(weekday_of(d("2026-12-07").ordinal()), 0, "a Monday");
        assert_eq!(weekday_of(d("2026-12-13").ordinal()), 6);
    }

    #[test]
    fn daily_reset_follows_the_server_offset() {
        // 04:00 in UTC+8 is 20:00 UTC the day before.
        let c = clock(utc("2026-12-11", 19, 0));
        assert_eq!(c.next_daily(Region::Asia, 240), utc("2026-12-11", 20, 0));
        let after = clock(utc("2026-12-11", 20, 0));
        assert_eq!(after.next_daily(Region::Asia, 240), utc("2026-12-12", 20, 0), "strictly ahead");
        // 04:00 in UTC-5 is 09:00 UTC; in UTC+1 it is 03:00 UTC.
        assert_eq!(c.next_daily(Region::America, 240), utc("2026-12-12", 9, 0));
        assert_eq!(c.next_daily(Region::Europe, 240), utc("2026-12-12", 3, 0));
    }

    #[test]
    fn weekly_reset_lands_on_the_server_weekday() {
        // Friday 2026-12-11; Monday 04:00 UTC+8 is Sunday 20:00 UTC.
        let c = clock(utc("2026-12-11", 12, 0));
        assert_eq!(c.next_weekly(Region::Asia, 0, 240), utc("2026-12-13", 20, 0));
        // On Monday after the reset it moves a week.
        let monday = clock(utc("2026-12-14", 12, 0));
        assert_eq!(monday.next_weekly(Region::Asia, 0, 240), utc("2026-12-20", 20, 0));
    }

    #[test]
    fn every_n_days_steps_from_its_anchor() {
        let c = clock(utc("2026-12-11", 12, 0));
        let at = |anchor: &str| c.next_every(Region::Europe, d(anchor), 14, 240);
        assert_eq!(at("2026-12-20"), utc("2026-12-20", 3, 0), "a future anchor is the next reset");
        assert_eq!(at("2026-12-01"), utc("2026-12-15", 3, 0));
        assert_eq!(at("2026-11-27"), utc("2026-12-25", 3, 0), "today's passed reset does not count");
    }

    #[test]
    fn local_time_keeps_the_wall_clock_across_daylight_saving() {
        // UTC+0 until 2027-03-28 01:00 UTC, then UTC+1.
        let change = utc("2027-03-28", 1, 0);
        let offset = move |t: i64| if t >= change { 3_600 } else { 0 };
        let c = Clock { now: utc("2027-03-27", 12, 0), local_offset: &offset };
        assert_eq!(c.next_daily(Region::Local, 240), utc("2027-03-28", 3, 0), "04:00 summer time");
    }

    #[test]
    fn the_previous_reset_is_the_last_one_at_or_before_now() {
        let c = clock(utc("2026-12-11", 20, 0));
        assert_eq!(c.prev_daily(Region::Asia, 240), utc("2026-12-11", 20, 0), "a reset exactly now has passed");
        assert_eq!(c.prev_daily(Region::Europe, 240), utc("2026-12-11", 3, 0));
        assert_eq!(c.prev_weekly(Region::Asia, 0, 240), utc("2026-12-06", 20, 0));
        let every = |anchor: &str| c.prev_every(Region::Europe, d(anchor), 14, 240);
        assert_eq!(every("2026-11-27"), Some(utc("2026-12-11", 3, 0)));
        assert_eq!(every("2026-12-20"), None, "before the anchor there is no cycle");
    }
}
