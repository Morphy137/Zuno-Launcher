//! Game reminders: energy that refills, daily / weekly / every-N-days resets, passes and events,
//! all computed locally from what the user enters. This module is the stored model and its edits;
//! [`time`] holds the reset rules, [`engine`] what shows and when something is due, [`presets`]
//! the starting points of popular games.

use serde::{Deserialize, Deserializer, Serialize};

use super::{Date, Widget};
use crate::config::Config;

pub mod engine;
pub mod presets;
pub mod time;

pub use engine::{Energy, Entry};
pub use time::{Clock, Region};

/// The widget's settings and state.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameReminders {
    #[serde(deserialize_with = "lenient_games")]
    pub games: Vec<Game>,
    /// Seconds each reminder stays before the widget shows the next one.
    pub rotate_seconds: u32,
    pub order: Order,
    /// Completed reminders leave the rotation.
    pub skip_completed: bool,
    pub pause_on_hover: bool,
}

impl Default for GameReminders {
    fn default() -> Self {
        Self { games: Vec::new(), rotate_seconds: 8, order: Order::Urgent, skip_completed: true, pause_on_hover: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    /// Most urgent first.
    #[default]
    Urgent,
    /// The order of the games and their reminders in Settings.
    Manual,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub id: String,
    pub name: String,
    /// Short name of the filter chips.
    pub short: String,
    /// Id of the preset it started from.
    pub preset: Option<String>,
    pub region: Region,
    /// Minutes after the server's midnight at which the day resets.
    pub daily_reset: u32,
    /// Weekly reset day, 0 = Monday.
    pub weekly_day: u8,
    /// Image file the user picked as the icon.
    pub icon: Option<String>,
    /// Catalog app whose icon the game shows when no image was picked.
    pub app: Option<String>,
    pub banner: Option<String>,
    /// `#RRGGBB`.
    pub accent: Option<String>,
    #[serde(deserialize_with = "crate::config::lenient::strict_list")]
    pub reminders: Vec<Reminder>,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            short: String::new(),
            preset: None,
            region: Region::Local,
            daily_reset: 4 * 60,
            weekly_day: 0,
            icon: None,
            app: None,
            banner: None,
            accent: None,
            reminders: Vec::new(),
        }
    }
}

/// When a reminder is due.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Schedule {
    /// Refills by one every `minutes` up to `cap`; once full, the overflow is stored one every
    /// `stored_minutes` up to `stored_cap` (0: nothing is stored).
    Energy {
        cap: u32,
        minutes: u32,
        #[serde(default)]
        stored_cap: u32,
        #[serde(default)]
        stored_minutes: u32,
    },
    Daily,
    /// `day` 0 = Monday; `None` follows the game's weekly reset day.
    Weekly {
        #[serde(default)]
        day: Option<u8>,
    },
    /// Repeats every `days` days from `next`.
    Every {
        days: u32,
        next: Date,
    },
    /// A pass that runs out on `ends`.
    Monthly {
        ends: Date,
    },
    Event {
        #[serde(default)]
        starts: Option<Date>,
        ends: Date,
    },
}

impl Schedule {
    pub fn is_energy(&self) -> bool {
        matches!(self, Self::Energy { .. })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotifyWhen {
    /// When it is due (energy: when full).
    #[default]
    Due,
    HourBefore,
    DayBefore,
}

impl NotifyWhen {
    pub fn lead_seconds(self) -> i64 {
        match self {
            Self::Due => 0,
            Self::HourBefore => 3_600,
            Self::DayBefore => 86_400,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notify {
    pub when: NotifyWhen,
    /// Only when it has not been completed.
    pub only_if_open: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    High,
    #[default]
    Normal,
    Low,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub target: u32,
    #[serde(default)]
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub schedule: Schedule,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<Goal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notify: Option<Notify>,
    #[serde(default = "yes")]
    pub in_rotation: bool,
    #[serde(default)]
    pub priority: Priority,
    /// Due instant (Unix seconds) of the cycle that was completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_for: Option<i64>,
    /// Progress towards the goal, in the cycle due at `progress_for`.
    #[serde(default)]
    pub progress: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress_for: Option<i64>,
    /// Energy and stored overflow as the user last left them, at `energy_at`.
    #[serde(default)]
    pub energy: u32,
    #[serde(default)]
    pub stored: u32,
    #[serde(default)]
    pub energy_at: i64,
    /// Due instant already announced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notified_for: Option<i64>,
}

fn yes() -> bool {
    true
}

impl Reminder {
    pub fn new(name: impl Into<String>, schedule: Schedule) -> Self {
        Self {
            id: String::new(),
            name: name.into(),
            enabled: true,
            schedule,
            goal: None,
            notify: None,
            in_rotation: true,
            priority: Priority::Normal,
            done_for: None,
            progress: 0,
            progress_for: None,
            energy: 0,
            stored: 0,
            energy_at: 0,
            notified_for: None,
        }
    }
}

/// A game as stored: a bad field (an unknown region, a wrong type) falls back to its default.
pub(crate) fn parse_game(value: &serde_json::Value) -> Option<Game> {
    crate::config::lenient::repair(value, &[])
}

/// Leaves out what is not a game; the config keeps it raw ([`crate::config::Unparsed`]).
fn lenient_games<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Game>, D::Error> {
    crate::config::lenient::list(deserializer, parse_game)
}

fn next_id<'a>(prefix: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    (1..)
        .map(|n| format!("{prefix}-{n}"))
        .find(|candidate| taken.clone().all(|id| id != candidate))
        .expect("unbounded range")
}

impl GameReminders {
    pub fn game(&self, id: &str) -> Option<&Game> {
        self.games.iter().find(|g| g.id == id)
    }

    pub fn game_mut(&mut self, id: &str) -> Option<&mut Game> {
        self.games.iter_mut().find(|g| g.id == id)
    }

    pub fn reminder(&self, game: &str, id: &str) -> Option<&Reminder> {
        self.game(game)?.reminders.iter().find(|r| r.id == id)
    }

    fn reminder_mut(&mut self, game: &str, id: &str) -> Option<&mut Reminder> {
        self.game_mut(game)?.reminders.iter_mut().find(|r| r.id == id)
    }

    /// Appends a game, giving it and its reminders fresh ids. Returns the game's id.
    pub fn add_game(&mut self, mut game: Game, now: i64) -> String {
        game.id = next_id("game", self.games.iter().map(|g| g.id.as_str()));
        for (i, reminder) in game.reminders.iter_mut().enumerate() {
            reminder.id = format!("r-{}", i + 1);
            reminder.energy_at = now;
        }
        let id = game.id.clone();
        self.games.push(game);
        id
    }

    pub fn remove_game(&mut self, id: &str) -> bool {
        let before = self.games.len();
        self.games.retain(|g| g.id != id);
        self.games.len() != before
    }

    /// Adds (empty `id`) or replaces a reminder; a blank name is refused. Returns its id.
    pub fn save_reminder(&mut self, game: &str, mut reminder: Reminder) -> Option<String> {
        reminder.name = reminder.name.trim().to_string();
        if reminder.name.is_empty() {
            return None;
        }
        let game = self.game_mut(game)?;
        if reminder.id.is_empty() {
            reminder.id = next_id("r", game.reminders.iter().map(|r| r.id.as_str()));
            game.reminders.push(reminder);
            return game.reminders.last().map(|r| r.id.clone());
        }
        let existing = game.reminders.iter_mut().find(|r| r.id == reminder.id)?;
        *existing = reminder;
        Some(existing.id.clone())
    }

    pub fn remove_reminder(&mut self, game: &str, id: &str) -> bool {
        self.game_mut(game).is_some_and(|g| {
            let before = g.reminders.len();
            g.reminders.retain(|r| r.id != id);
            g.reminders.len() != before
        })
    }

    /// A copy right after the original. Returns the copy's id.
    pub fn duplicate_reminder(&mut self, game: &str, id: &str) -> Option<String> {
        let game = self.game_mut(game)?;
        let index = game.reminders.iter().position(|r| r.id == id)?;
        let mut copy = game.reminders[index].clone();
        copy.id = next_id("r", game.reminders.iter().map(|r| r.id.as_str()));
        (copy.done_for, copy.notified_for) = (None, None);
        let new_id = copy.id.clone();
        game.reminders.insert(index + 1, copy);
        Some(new_id)
    }

    /// Moves a reminder to `to` (its index once moved).
    pub fn move_reminder(&mut self, game: &str, id: &str, to: usize) -> bool {
        let Some(game) = self.game_mut(game) else { return false };
        let Some(from) = game.reminders.iter().position(|r| r.id == id) else { return false };
        let to = to.min(game.reminders.len() - 1);
        if to == from {
            return false;
        }
        let reminder = game.reminders.remove(from);
        game.reminders.insert(to, reminder);
        true
    }

    pub fn set_enabled(&mut self, game: &str, id: &str, on: bool) -> bool {
        self.reminder_mut(game, id).is_some_and(|r| std::mem::replace(&mut r.enabled, on) != on)
    }

    /// The check button. Energy: it was spent, so it refills from zero. Anything else: the current
    /// cycle is completed, or reopened when it already was.
    pub fn toggle_complete(&mut self, game: &str, id: &str, clock: &Clock) -> bool {
        let Some(owner) = self.game(game).cloned() else { return false };
        let Some(reminder) = self.reminder_mut(game, id) else { return false };
        if let Some(energy) = engine::energy(reminder, clock.now) {
            reminder.energy = 0;
            reminder.stored = energy.stored;
            reminder.energy_at = clock.now;
            return true;
        }
        let due = engine::due(&owner, reminder, clock);
        if reminder.done_for == Some(due) {
            reminder.done_for = None;
            reminder.progress = 0;
            reminder.progress_for = None;
        } else {
            reminder.done_for = Some(due);
            if let Some(goal) = &reminder.goal {
                reminder.progress = goal.target;
                reminder.progress_for = Some(due);
            }
        }
        true
    }

    /// Records that the reminder's `due` instant was announced.
    pub fn mark_notified(&mut self, game: &str, id: &str, due: i64) -> bool {
        self.reminder_mut(game, id).is_some_and(|r| r.notified_for.replace(due) != Some(due))
    }
}

impl Config {
    /// The Game reminders settings, when the widget is configured.
    pub fn game_reminders(&self) -> Option<&GameReminders> {
        self.widgets.iter().find_map(|w| match w {
            Widget::GameReminders(data) => Some(data),
            _ => None,
        })
    }

    pub fn game_reminders_mut(&mut self) -> Option<&mut GameReminders> {
        self.widgets.iter_mut().find_map(|w| match w {
            Widget::GameReminders(data) => Some(data),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(now: i64) -> Clock<'static> {
        Clock { now, local_offset: &|_| 0 }
    }

    fn game() -> Game {
        Game {
            name: "G".into(),
            reminders: vec![
                Reminder::new("Energy", Schedule::Energy { cap: 240, minutes: 6, stored_cap: 480, stored_minutes: 12 }),
                Reminder {
                    goal: Some(Goal { target: 4, unit: String::new() }),
                    ..Reminder::new("Daily", Schedule::Daily)
                },
            ],
            ..Game::default()
        }
    }

    #[test]
    fn completing_spends_energy_and_keeps_the_stored_overflow() {
        let mut data = GameReminders::default();
        let id = data.add_game(game(), 0);
        // 240 points take a day; two more hours store 10.
        let later = 240 * 360 + 7_200;
        assert!(data.toggle_complete(&id, "r-1", &clock(later)));
        let r = data.reminder(&id, "r-1").unwrap();
        assert_eq!((r.energy, r.stored, r.energy_at), (0, 10, later));
    }

    #[test]
    fn completing_a_daily_lasts_until_the_reset_and_toggles_back() {
        let mut data = GameReminders::default();
        let id = data.add_game(game(), 0);
        let noon = 12 * 3_600;
        assert!(data.toggle_complete(&id, "r-2", &clock(noon)));
        let view = engine::entries(&data, &clock(noon));
        let daily = view.iter().find(|e| e.reminder.id == "r-2").unwrap();
        assert!(daily.done);
        assert_eq!(daily.progress, 4);
        let next_day = engine::entries(&data, &clock(noon + 86_400));
        let daily = next_day.iter().find(|e| e.reminder.id == "r-2").unwrap();
        assert!(!daily.done);
        assert_eq!(daily.progress, 0);
        assert!(data.toggle_complete(&id, "r-2", &clock(noon)));
        assert_eq!(data.reminder(&id, "r-2").unwrap().done_for, None);
    }

    #[test]
    fn reminders_save_duplicate_move_and_remove() {
        let mut data = GameReminders::default();
        let id = data.add_game(game(), 5);
        assert_eq!(data.save_reminder(&id, Reminder::new("  ", Schedule::Daily)), None);
        assert_eq!(data.save_reminder(&id, Reminder::new("New", Schedule::Daily)).as_deref(), Some("r-3"));
        assert_eq!(data.duplicate_reminder(&id, "r-1").as_deref(), Some("r-4"));
        assert!(data.move_reminder(&id, "r-4", 0));
        let ids: Vec<_> = data.game(&id).unwrap().reminders.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["r-4", "r-1", "r-2", "r-3"]);
        assert!(data.remove_reminder(&id, "r-4"));
        assert!(data.remove_game(&id));
        assert!(!data.remove_game(&id));
    }

    #[test]
    fn a_bad_reminder_is_skipped_without_losing_the_rest() {
        let json = r#"{ "kind": "gameReminders", "games": [ { "id": "game-1", "name": "G", "reminders": [
            { "id": "r-1", "name": "Ok", "schedule": { "type": "daily" } },
            { "id": "r-2", "name": "From the future", "schedule": { "type": "lunar" } }
        ] } ] }"#;
        let Widget::GameReminders(data) = serde_json::from_str::<Widget>(json).unwrap() else { panic!("kind") };
        assert_eq!(data.games[0].reminders.len(), 1);
        assert_eq!(data.rotate_seconds, 8);
        let back = serde_json::to_value(Widget::GameReminders(data)).unwrap();
        assert_eq!(back["kind"], "gameReminders");
        assert_eq!(back["games"][0]["reminders"][0]["schedule"]["type"], "daily");
    }
}
