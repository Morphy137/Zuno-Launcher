//! Starting points for popular games. Names are the games' own terms and every value stays
//! editable. Reminders that need a date only the player knows (rotating modes, passes, events)
//! start switched off with a placeholder date.

use super::{Game, Goal, Region, Reminder, Schedule, time::date_of};

pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    short: &'static str,
    accent: &'static str,
    daily_reset: u32,
}

pub const PRESETS: [Preset; 4] = [
    Preset { id: "wuwa", name: "Wuthering Waves", short: "WW", accent: "#0D9488", daily_reset: 4 * 60 },
    Preset { id: "zzz", name: "Zenless Zone Zero", short: "ZZZ", accent: "#CA8A04", daily_reset: 4 * 60 },
    Preset { id: "hsr", name: "Honkai: Star Rail", short: "HSR", accent: "#7C3AED", daily_reset: 4 * 60 },
    Preset { id: "nte", name: "Neverness to Everness", short: "NTE", accent: "#DB2777", daily_reset: 5 * 60 },
];

pub fn find(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

impl Preset {
    /// Whether `accent` is still the preset's own colour, not one taken from a picture or picked.
    pub fn has_accent(&self, accent: Option<&str>) -> bool {
        accent == Some(self.accent)
    }

    /// A new game as of day number `today`, ready for `GameReminders::add_game`.
    pub fn build(&self, today: i64, region: Region) -> Game {
        let energy = |name: &str, cap, minutes, stored_cap, stored_minutes| {
            Reminder::new(name, Schedule::Energy { cap, minutes, stored_cap, stored_minutes })
        };
        let goal = |reminder: Reminder, target, unit: &str| Reminder {
            goal: Some(Goal { target, unit: unit.into() }),
            ..reminder
        };
        let later = |reminder: Reminder| Reminder { enabled: false, ..reminder };
        let every = |name: &str, days: u32| {
            later(Reminder::new(name, Schedule::Every { days, next: date_of(today + i64::from(days)) }))
        };
        let pass = |name: &str| later(Reminder::new(name, Schedule::Monthly { ends: date_of(today + 30) }));
        let event =
            |name: &str| later(Reminder::new(name, Schedule::Event { starts: None, ends: date_of(today + 20) }));
        let daily = |name: &str| Reminder::new(name, Schedule::Daily);
        let weekly = |name: &str| Reminder::new(name, Schedule::Weekly { day: None });
        let reminders = match self.id {
            "wuwa" => vec![
                energy("Waveplates", 240, 6, 480, 12),
                goal(daily("Daily activity"), 100, ""),
                goal(weekly("Weekly bosses"), 3, ""),
                goal(every("Tower of Adversity", 28), 30, "stars"),
                goal(event("Limited event"), 6, "stages"),
            ],
            "zzz" => vec![
                energy("Battery Charge", 240, 6, 0, 0),
                goal(daily("Engagement"), 400, ""),
                every("Shiyu Defense", 14),
                pass("Inter-Knot Membership"),
            ],
            "hsr" => vec![
                energy("Trailblaze Power", 300, 6, 2400, 18),
                goal(daily("Daily Training"), 500, ""),
                goal(weekly("Echo of War"), 3, ""),
                goal(every("Pure Fiction", 42), 36, "stars"),
                pass("Express Supply Pass"),
                goal(event("Version event"), 6, "stages"),
            ],
            _ => vec![energy("Stamina", 240, 6, 0, 0), goal(daily("Daily commissions"), 4, ""), event("Limited event")],
        };
        Game {
            name: self.name.into(),
            short: self.short.into(),
            preset: Some(self.id.into()),
            region,
            daily_reset: self.daily_reset,
            accent: Some(self.accent.into()),
            reminders,
            ..Game::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_build_with_dated_reminders_switched_off() {
        for preset in &PRESETS {
            let game = preset.build(20_000, Region::Asia);
            assert!(game.reminders.iter().any(|r| r.schedule.is_energy() && r.enabled), "{}", preset.id);
            for r in &game.reminders {
                let dated =
                    matches!(r.schedule, Schedule::Every { .. } | Schedule::Monthly { .. } | Schedule::Event { .. });
                assert_eq!(r.enabled, !dated, "{}", r.name);
            }
        }
        assert_eq!(find("hsr").unwrap().build(0, Region::Local).reminders.len(), 6);
        assert!(find("nope").is_none());
    }
}
