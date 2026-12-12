//! A daily window in which a widget stays silent (no toast), shared by the widgets that notify.

use serde::{Deserialize, Serialize};

/// Local minutes since midnight; the window wraps over midnight when `start > end` (22:00 – 08:00).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuietHours {
    pub start: u16,
    pub end: u16,
}

impl QuietHours {
    /// The windows the settings offer, besides "Off".
    pub const PRESETS: [QuietHours; 3] = [
        QuietHours { start: 22 * 60, end: 8 * 60 },
        QuietHours { start: 23 * 60, end: 7 * 60 },
        QuietHours { start: 0, end: 6 * 60 },
    ];

    pub fn contains(self, minute: u16) -> bool {
        match self.start.cmp(&self.end) {
            std::cmp::Ordering::Equal => false,
            std::cmp::Ordering::Less => (self.start..self.end).contains(&minute),
            std::cmp::Ordering::Greater => minute >= self.start || minute < self.end,
        }
    }

    /// "22:00 – 08:00".
    pub fn label(self) -> String {
        format!("{:02}:{:02} – {:02}:{:02}", self.start / 60, self.start % 60, self.end / 60, self.end % 60)
    }
}

/// Whether `quiet` covers `minute` (`None`: no quiet hours).
pub fn is_quiet(quiet: Option<QuietHours>, minute: u16) -> bool {
    quiet.is_some_and(|q| q.contains(minute))
}

/// Local minutes since midnight now.
#[cfg(windows)]
pub fn local_minute() -> u16 {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    now.wHour * 60 + now.wMinute
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_wrap_over_midnight() {
        let night = QuietHours { start: 22 * 60, end: 8 * 60 };
        assert!(night.contains(23 * 60) && night.contains(0) && night.contains(7 * 60 + 59));
        assert!(!night.contains(8 * 60) && !night.contains(12 * 60) && !night.contains(21 * 60 + 59));
        let day = QuietHours { start: 9 * 60, end: 17 * 60 };
        assert!(day.contains(9 * 60) && !day.contains(17 * 60));
        assert!(!QuietHours { start: 5, end: 5 }.contains(5));
        assert!(!is_quiet(None, 0) && is_quiet(Some(night), 0));
        assert_eq!(night.label(), "22:00 – 08:00");
    }
}
