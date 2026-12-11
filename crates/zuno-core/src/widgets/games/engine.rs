//! What shows, in which order, and when something is next due. Pure: everything derives from the
//! stored model and a [`Clock`], so a surface recomputes when it shows and sleeps until
//! [`next_change`].

use super::{Clock, Game, GameReminders, Order, Reminder, Schedule};

/// Energy refilled up to now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Energy {
    pub value: u32,
    pub cap: u32,
    pub stored: u32,
    /// When it reached (or reaches) the cap.
    pub full_at: i64,
}

impl Energy {
    pub fn full(&self) -> bool {
        self.value >= self.cap
    }

    pub fn fraction(&self) -> f32 {
        (self.value as f32 / self.cap.max(1) as f32).min(1.0)
    }
}

pub fn energy(reminder: &Reminder, now: i64) -> Option<Energy> {
    let Schedule::Energy { cap, minutes, stored_cap, stored_minutes } = reminder.schedule else { return None };
    let step = i64::from(minutes.max(1)) * 60;
    let at = reminder.energy_at;
    let full_at = at + i64::from(cap.saturating_sub(reminder.energy)) * step;
    let elapsed = (now - at).max(0) / step;
    let value = if reminder.energy >= cap {
        reminder.energy
    } else {
        (i64::from(reminder.energy) + elapsed).min(i64::from(cap)) as u32
    };
    let overflow = if stored_cap == 0 || stored_minutes == 0 {
        0
    } else {
        (now - full_at.max(at)).max(0) / (i64::from(stored_minutes) * 60)
    };
    let stored = (i64::from(reminder.stored) + overflow).min(i64::from(stored_cap.max(reminder.stored))) as u32;
    Some(Energy { value, cap, stored, full_at })
}

/// The instant the reminder's current cycle ends (energy: when it is full).
pub fn due(game: &Game, reminder: &Reminder, clock: &Clock) -> i64 {
    let (region, minute) = (game.region, game.daily_reset);
    match reminder.schedule {
        Schedule::Energy { .. } => energy(reminder, clock.now).map_or(clock.now, |e| e.full_at),
        Schedule::Daily => clock.next_daily(region, minute),
        Schedule::Weekly { day } => clock.next_weekly(region, day.unwrap_or(game.weekly_day), minute),
        Schedule::Every { days, next } => clock.next_every(region, next, days, minute),
        Schedule::Monthly { ends } | Schedule::Event { ends, .. } => clock.at(region, ends.ordinal(), minute),
    }
}

/// An event that has not started or is over does not show.
fn running(game: &Game, reminder: &Reminder, clock: &Clock) -> bool {
    match reminder.schedule {
        Schedule::Event { starts, ends } => {
            clock.at(game.region, ends.ordinal(), game.daily_reset) > clock.now
                && starts.is_none_or(|s| clock.at(game.region, s.ordinal(), game.daily_reset) <= clock.now)
        }
        _ => true,
    }
}

/// One enabled reminder as it stands now.
#[derive(Clone, Copy, Debug)]
pub struct Entry<'a> {
    pub game: &'a Game,
    pub reminder: &'a Reminder,
    pub due: i64,
    /// Seconds left, 0 once due.
    pub remaining: i64,
    pub done: bool,
    /// Progress towards the goal in the current cycle.
    pub progress: u32,
    pub energy: Option<Energy>,
}

/// Which part of the agenda a reminder falls in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Span {
    Today,
    Week,
    Later,
}

impl Entry<'_> {
    pub fn span(&self) -> Span {
        match self.remaining {
            r if r < 86_400 => Span::Today,
            r if r < 7 * 86_400 => Span::Week,
            _ => Span::Later,
        }
    }
}

/// Every enabled reminder, in the configured order: most urgent first (open before completed,
/// then today / this week / later, priority and time left), or as listed in Settings.
pub fn entries<'a>(data: &'a GameReminders, clock: &Clock) -> Vec<Entry<'a>> {
    let mut out: Vec<Entry<'a>> = data
        .games
        .iter()
        .flat_map(|game| game.reminders.iter().map(move |reminder| (game, reminder)))
        .filter(|(game, r)| r.enabled && running(game, r, clock))
        .map(|(game, reminder)| {
            let due = due(game, reminder, clock);
            let energy = energy(reminder, clock.now);
            Entry {
                game,
                reminder,
                due,
                remaining: (due - clock.now).max(0),
                done: energy.is_none() && reminder.done_for == Some(due),
                progress: if reminder.progress_for == Some(due) { reminder.progress } else { 0 },
                energy,
            }
        })
        .collect();
    if data.order == Order::Urgent {
        out.sort_by_key(|e| (e.done, e.span(), e.reminder.priority, e.remaining));
    }
    out
}

/// The reminders the widget rotates through.
pub fn rotation<'a>(data: &GameReminders, entries: &[Entry<'a>]) -> Vec<Entry<'a>> {
    entries.iter().filter(|e| e.reminder.in_rotation && !(data.skip_completed && e.done)).copied().collect()
}

/// Which rotation entry shows at `now`: the same on every surface, with no state to keep.
pub fn rotation_index(len: usize, now: i64, seconds: u32) -> usize {
    if len == 0 { 0 } else { (now.div_euclid(i64::from(seconds.max(1))) as usize) % len }
}

/// A notification that is due now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub game: String,
    pub game_name: String,
    pub reminder: String,
    pub name: String,
    pub due: i64,
}

/// Once past its due instant for this long, an alert is not worth showing.
const STALE: i64 = 86_400;

/// Notifications that should show now, and the next instant one will.
pub fn alerts(data: &GameReminders, clock: &Clock) -> (Vec<Alert>, Option<i64>) {
    let mut now_due = Vec::new();
    let mut next: Option<i64> = None;
    let mut wake = |at: i64| next = Some(next.map_or(at, |n| n.min(at)));
    for entry in entries(data, clock) {
        let Some(notify) = entry.reminder.notify else { continue };
        let fire = entry.due - notify.when.lead_seconds();
        let announced = entry.reminder.notified_for == Some(entry.due);
        let wanted = !(notify.only_if_open && entry.done);
        if fire > clock.now {
            wake(fire);
        } else if !announced && wanted && clock.now - entry.due < STALE {
            now_due.push(Alert {
                game: entry.game.id.clone(),
                game_name: entry.game.name.clone(),
                reminder: entry.reminder.id.clone(),
                name: entry.reminder.name.clone(),
                due: entry.due,
            });
        }
        // A repeating reminder gets its next cycle once this one ends.
        if entry.due > clock.now && fire <= clock.now {
            wake(entry.due + 1);
        }
    }
    (now_due, next)
}

/// Seconds until a countdown (shown to the minute) or the rotation next changes.
pub fn next_change(entries: &[Entry<'_>], now: i64, rotate_seconds: Option<u32>) -> Option<i64> {
    let countdown = entries
        .iter()
        .filter(|e| e.remaining > 0)
        .map(|e| match (e.due - now).rem_euclid(60) {
            0 => 60,
            left => left,
        })
        .min();
    let rotate = rotate_seconds.map(|s| {
        let s = i64::from(s.max(1));
        s - now.rem_euclid(s)
    });
    [countdown, rotate].into_iter().flatten().min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::{
        Date,
        games::{Notify, NotifyWhen, Priority},
    };

    fn clock(now: i64) -> Clock<'static> {
        Clock { now, local_offset: &|_| 0 }
    }

    fn energy_reminder(value: u32, stored: u32, at: i64) -> Reminder {
        Reminder {
            energy: value,
            stored,
            energy_at: at,
            ..Reminder::new("E", Schedule::Energy { cap: 240, minutes: 6, stored_cap: 480, stored_minutes: 12 })
        }
    }

    #[test]
    fn energy_refills_then_stores_overflow_up_to_its_caps() {
        let r = energy_reminder(200, 0, 1_000);
        let full_at = 1_000 + 40 * 360;
        assert_eq!(energy(&r, 1_000), Some(Energy { value: 200, cap: 240, stored: 0, full_at }));
        assert_eq!(energy(&r, 1_000 + 359).unwrap().value, 200);
        assert_eq!(energy(&r, 1_000 + 360).unwrap().value, 201);
        let at_full = energy(&r, full_at).unwrap();
        assert!(at_full.full());
        assert_eq!(at_full.stored, 0);
        assert_eq!(energy(&r, full_at + 3 * 720).unwrap().stored, 3);
        assert_eq!(energy(&r, full_at + 10_000 * 720).unwrap().stored, 480);
        // A clock set back never drains it.
        assert_eq!(energy(&r, 0).unwrap().value, 200);
        // Over the cap (refill items) stays as entered.
        assert_eq!(energy(&energy_reminder(300, 5, 0), 9_999_999).unwrap().value, 300);
        assert_eq!(energy(&Reminder::new("D", Schedule::Daily), 0), None);
    }

    fn data() -> GameReminders {
        let day = |name: &str| Date::parse(name).unwrap();
        let mut data = GameReminders::default();
        let game = Game {
            name: "G".into(),
            reminders: vec![
                Reminder::new("Weekly", Schedule::Weekly { day: None }),
                Reminder::new("Daily", Schedule::Daily),
                energy_reminder(240, 0, 0),
                Reminder::new("Over", Schedule::Event { starts: None, ends: day("1970-01-01") }),
                Reminder { enabled: false, ..Reminder::new("Off", Schedule::Daily) },
            ],
            ..Game::default()
        };
        let id = data.add_game(game, 0);
        // `add_game` stamps the energy; this one was filled long ago.
        data.game_mut(&id).unwrap().reminders[2].energy = 240;
        data
    }

    fn names(entries: &[Entry<'_>]) -> Vec<String> {
        entries.iter().map(|e| e.reminder.name.clone()).collect()
    }

    #[test]
    fn urgent_first_skips_disabled_and_finished_and_sinks_completed() {
        let mut data = data();
        let now = 10 * 86_400;
        assert_eq!(names(&entries(&data, &clock(now))), ["E", "Daily", "Weekly"]);
        assert!(data.toggle_complete("game-1", "r-2", &clock(now)));
        let list = entries(&data, &clock(now));
        assert_eq!(names(&list), ["E", "Weekly", "Daily"]);
        assert_eq!(names(&rotation(&data, &list)), ["E", "Weekly"]);
        let keep = GameReminders { skip_completed: false, ..data.clone() };
        assert_eq!(rotation(&keep, &entries(&keep, &clock(now))).len(), 3);
        data.order = Order::Manual;
        assert_eq!(names(&entries(&data, &clock(now))), ["Weekly", "Daily", "E"]);
    }

    #[test]
    fn priority_orders_reminders_due_in_the_same_span() {
        let mut data = GameReminders::default();
        let mut low = Reminder::new("Low", Schedule::Daily);
        low.priority = Priority::Low;
        let game = Game {
            name: "G".into(),
            reminders: vec![low, Reminder::new("Normal", Schedule::Daily)],
            ..Game::default()
        };
        data.add_game(game, 0);
        assert_eq!(names(&entries(&data, &clock(0))), ["Normal", "Low"]);
    }

    #[test]
    fn rotation_advances_on_the_clock() {
        assert_eq!(rotation_index(0, 100, 8), 0);
        assert_eq!(rotation_index(3, 0, 8), 0);
        assert_eq!(rotation_index(3, 8, 8), 1);
        assert_eq!(rotation_index(3, 24, 8), 0);
    }

    #[test]
    fn alerts_fire_once_per_cycle_and_say_when_to_wake() {
        let mut data = data();
        let notify = Some(Notify { when: NotifyWhen::HourBefore, only_if_open: true });
        data.game_mut("game-1").unwrap().reminders[1].notify = notify;
        // The day resets at 04:00; an hour before that is 03:00.
        let (alerts_now, next) = alerts(&data, &clock(3_600));
        assert!(alerts_now.is_empty());
        assert_eq!(next, Some(3 * 3_600));
        let (alerts_now, next) = alerts(&data, &clock(3 * 3_600));
        assert_eq!(alerts_now.len(), 1);
        assert_eq!(next, Some(4 * 3_600 + 1));
        assert!(data.mark_notified("game-1", "r-2", alerts_now[0].due));
        assert!(alerts(&data, &clock(3 * 3_600)).0.is_empty());
        // Completed reminders stay quiet when asked to.
        assert!(data.toggle_complete("game-1", "r-2", &clock(86_400 + 3 * 3_600)));
        assert!(alerts(&data, &clock(86_400 + 3 * 3_600)).0.is_empty());
    }

    #[test]
    fn the_next_change_is_the_nearest_minute_or_rotation_step() {
        let data = data();
        let list = entries(&data, &clock(86_400 + 30));
        assert_eq!(next_change(&list, 86_400 + 30, None), Some(30));
        assert_eq!(next_change(&list, 86_400 + 30, Some(8)), Some(2));
        assert_eq!(next_change(&[], 5, None), None);
    }
}
