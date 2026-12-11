//! Sunrise and sunset (NOAA's approximation, a few minutes of error) and the scene ranges they
//! give. Pure math: the location comes from the caller.

use std::f64::consts::PI;

use super::{Clock, Ranges};
use crate::widgets::Date;

/// The afternoon scene covers this long before sunset.
const GOLDEN_MINUTES: i32 = 150;

/// Sunrise and sunset in minutes after 00:00 UTC (may fall outside 0..1440), or `None` where the
/// sun does not rise or set that day.
pub fn sun_utc(date: Date, latitude: f64, longitude: f64) -> Option<(i32, i32)> {
    let january_first = Date { year: date.year, month: 1, day: 1 };
    let day = (date.ordinal() - january_first.ordinal()) as f64;
    let gamma = 2.0 * PI / 365.0 * day;
    let equation = 229.18
        * (0.000075 + 0.001868 * gamma.cos()
            - 0.032077 * gamma.sin()
            - 0.014615 * (2.0 * gamma).cos()
            - 0.040849 * (2.0 * gamma).sin());
    let declination = 0.006918 - 0.399912 * gamma.cos() + 0.070257 * gamma.sin() - 0.006758 * (2.0 * gamma).cos()
        + 0.000907 * (2.0 * gamma).sin()
        - 0.002697 * (3.0 * gamma).cos()
        + 0.00148 * (3.0 * gamma).sin();
    let latitude = latitude.to_radians();
    // 90.833°: the sun's radius and refraction at the horizon.
    let cos_hour = 90.833f64.to_radians().cos() / (latitude.cos() * declination.cos())
        - latitude.tan() * declination.tan();
    if !(-1.0..=1.0).contains(&cos_hour) {
        return None;
    }
    let hour = cos_hour.acos().to_degrees();
    let noon = 720.0 - 4.0 * longitude - equation;
    Some(((noon - 4.0 * hour).round() as i32, (noon + 4.0 * hour).round() as i32))
}

/// Day from sunrise, afternoon for the last hours of light, night from sunset. `utc_offset` is the
/// local time zone in minutes.
pub fn ranges(date: Date, latitude: f64, longitude: f64, utc_offset: i32) -> Option<Ranges> {
    let (rise, set) = sun_utc(date, latitude, longitude)?;
    Some(Ranges {
        day: Clock::from_minutes(rise + utc_offset),
        afternoon: Clock::from_minutes((set - GOLDEN_MINUTES).max(rise) + utc_offset),
        night: Clock::from_minutes(set + utc_offset),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn santiago_in_december_has_long_days() {
        let date = Date::new(2026, 12, 11).unwrap();
        let found = ranges(date, -33.45, -70.66, -180).unwrap();
        // About 06:28 and 20:45 local.
        let near = |clock: Clock, minutes: i32| (i32::from(clock.minutes()) - minutes).abs() <= 6;
        assert!(near(found.day, 6 * 60 + 28), "{}", found.day);
        assert!(near(found.night, 20 * 60 + 45), "{}", found.night);
        assert_eq!(i32::from(found.night.minutes() - found.afternoon.minutes()), GOLDEN_MINUTES);
    }

    #[test]
    fn polar_days_have_no_sunset() {
        assert!(sun_utc(Date::new(2026, 6, 21).unwrap(), 78.2, 15.6).is_none());
    }
}
