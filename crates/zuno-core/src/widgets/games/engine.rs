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
    let full_at = at.saturating_add(i64::from(cap.saturating_sub(reminder.energy)).saturating_mul(step));
    let elapsed = now.saturating_sub(at).max(0) / step;
    let value = if reminder.energy >= cap {
        reminder.energy
    } else {
        (i64::from(reminder.energy) + elapsed).min(i64::from(cap)) as u32
    };
    let overflow = if stored_cap == 0 || stored_minutes == 0 {
        0
    } else {
        now.saturating_sub(full_at.max(at)).max(0) / (i64::from(stored_minutes) * 60)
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

/// Whether the current cycle is completed. Completing energy means it was spent, so it stays
/// completed until it is full again.
pub fn done(game: &Game, reminder: &Reminder, clock: &Clock) -> bool {
    reminder.done_for == Some(due(game, reminder, clock)) && energy(reminder, clock.now).is_none_or(|e| !e.full())
}

/// The end of the cycle that just passed, for the schedules that repeat.
fn previous_due(game: &Game, reminder: &Reminder, clock: &Clock) -> Option<i64> {
    let (region, minute) = (game.region, game.daily_reset);
    match reminder.schedule {
        Schedule::Daily => Some(clock.prev_daily(region, minute)),
        Schedule::Weekly { day } => Some(clock.prev_weekly(region, day.unwrap_or(game.weekly_day), minute)),
        Schedule::Every { days, next } => clock.prev_every(region, next, days, minute),
        Schedule::Energy { .. } | Schedule::Monthly { .. } | Schedule::Event { .. } => None,
    }
}

/// An event that has not started yet does not show or notify.
fn started(game: &Game, reminder: &Reminder, clock: &Clock) -> bool {
    match reminder.schedule {
        Schedule::Event { starts, .. } => {
            starts.is_none_or(|s| clock.at(game.region, s.ordinal(), game.daily_reset) <= clock.now)
        }
        _ => true,
    }
}

/// An event that has not started or is over does not show.
fn running(game: &Game, reminder: &Reminder, clock: &Clock) -> bool {
    match reminder.schedule {
        Schedule::Event { ends, .. } => {
            clock.at(game.region, ends.ordinal(), game.daily_reset) > clock.now && started(game, reminder, clock)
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
                done: done(game, reminder, clock),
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

/// The reminder a surface shows: the rotation's, else the first open one. `None` once there is
/// nothing left to show.
pub fn current<'e, 'a>(entries: &'e [Entry<'a>], rotation: &'e [Entry<'a>], index: usize) -> Option<&'e Entry<'a>> {
    rotation.get(index).or_else(|| entries.iter().find(|e| !e.done))
}

/// The games of `entries` once every one of their reminders is completed, else none.
pub fn all_done<'a>(entries: &[Entry<'a>]) -> Vec<&'a Game> {
    let mut games: Vec<&'a Game> = Vec::new();
    if entries.iter().all(|e| e.done) {
        for entry in entries {
            if !games.iter().any(|g| g.id == entry.game.id) {
                games.push(entry.game);
            }
        }
    }
    games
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

/// How long after a repeating cycle ended its alert may still show: enough for a timer that fires
/// late, short enough that a reminder just created does not announce a reset from hours ago.
const LATE: i64 = 600;

/// Notifications that should show now, and the next instant one will.
///
/// A repeating reminder's entry already points at the next cycle once the reset passes, so the
/// cycle that just ended is checked too: that is what a "when due" notification announces. Events
/// that ended stay alertable for [`STALE`] although they no longer show.
pub fn alerts(data: &GameReminders, clock: &Clock) -> (Vec<Alert>, Option<i64>) {
    let mut now_due = Vec::new();
    let mut next: Option<i64> = None;
    let mut wake = |at: i64| next = Some(next.map_or(at, |n| n.min(at)));
    for game in &data.games {
        for reminder in &game.reminders {
            let Some(notify) = reminder.notify.filter(|_| reminder.enabled && started(game, reminder, clock)) else {
                continue;
            };
            let current = due(game, reminder, clock);
            let ended = previous_due(game, reminder, clock);
            let mut announce = None;
            for cycle in [Some(current), ended].into_iter().flatten() {
                let fire = cycle.saturating_sub(notify.when.lead_seconds());
                // Cycles are announced in order, so a later one on record covers this one.
                let announced = reminder.notified_for.is_some_and(|n| n >= cycle);
                let done = !reminder.schedule.is_energy() && reminder.done_for == Some(cycle);
                let wanted = !(notify.only_if_open && done);
                let age = clock.now.saturating_sub(cycle);
                let fresh = age < if Some(cycle) == ended { LATE } else { STALE };
                if fire > clock.now {
                    wake(fire);
                } else if !announced && wanted && fresh && announce.is_none() {
                    announce = Some(cycle);
                }
                // The cycle ends: look again to announce it, and for the one that follows.
                if cycle > clock.now && fire <= clock.now {
                    wake(cycle);
                }
            }
            if let Some(cycle) = announce {
                now_due.push(Alert {
                    game: game.id.clone(),
                    game_name: game.name.clone(),
                    reminder: reminder.id.clone(),
                    name: reminder.name.clone(),
                    due: cycle,
                });
            }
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
    fn completing_what_shows_empties_the_queue() {
        let mut data = data();
        let now = 10 * 86_400;
        let mut shown = Vec::new();
        // Press the check on whatever shows until nothing is left, as a surface does.
        for _ in 0..3 {
            let list = entries(&data, &clock(now));
            let queue = rotation(&data, &list);
            assert!(all_done(&list).is_empty());
            let entry = current(&list, &queue, 0).unwrap();
            let (game, id) = (entry.game.id.clone(), entry.reminder.id.clone());
            shown.push(entry.reminder.name.clone());
            assert!(data.toggle_complete(&game, &id, &clock(now)));
        }
        assert_eq!(shown, ["E", "Daily", "Weekly"]);
        let list = entries(&data, &clock(now));
        let queue = rotation(&data, &list);
        assert!(queue.is_empty() && current(&list, &queue, 0).is_none());
        assert_eq!(all_done(&list).iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), ["game-1"]);
    }

    #[test]
    fn spent_energy_is_completed_until_it_is_full_again() {
        let mut data = data();
        let now = 10 * 86_400;
        assert!(data.toggle_complete("game-1", "r-3", &clock(now)));
        let done = |data: &GameReminders, at: i64| {
            entries(data, &clock(at)).iter().find(|e| e.reminder.id == "r-3").unwrap().done
        };
        let full_at = now + 240 * 360;
        assert!(done(&data, now));
        assert!(done(&data, full_at - 1));
        assert!(!done(&data, full_at));
        // Reopening keeps the energy spent.
        assert!(data.toggle_complete("game-1", "r-3", &clock(now + 360)));
        assert!(!done(&data, now + 360));
        assert_eq!(data.reminder("game-1", "r-3").unwrap().energy, 0);
    }

    #[test]
    fn completing_zero_energy_marks_done_and_wakes_for_all_done_rotation() {
        let mut data = GameReminders::default();
        let now = 10 * 86_400;
        let g1 = data
            .add_game(Game { name: "G1".into(), reminders: vec![energy_reminder(0, 0, now)], ..Game::default() }, now);
        let g2 = data.add_game(
            Game { name: "G2".into(), reminders: vec![Reminder::new("Daily", Schedule::Daily)], ..Game::default() },
            now,
        );
        assert!(data.toggle_complete(&g1, "r-1", &clock(now)));
        let list = entries(&data, &clock(now));
        assert!(list.iter().find(|e| e.game.id == g1).unwrap().done);
        let queue = rotation(&data, &list);
        assert_eq!(queue.iter().map(|e| e.game.id.as_str()).collect::<Vec<_>>(), [g2.as_str()]);

        assert!(data.toggle_complete(&g2, "r-1", &clock(now)));
        let list = entries(&data, &clock(now + 3));
        let queue = rotation(&data, &list);
        assert!(queue.is_empty() && current(&list, &queue, 0).is_none());
        assert_eq!(all_done(&list).iter().map(|g| g.id.as_str()).collect::<Vec<_>>(), [g2.as_str(), g1.as_str()]);
        assert_eq!(next_change(&list, now + 3, Some(data.rotate_seconds)), Some(5));
    }

    #[test]
    fn a_completed_reminder_left_in_rotation_still_shows() {
        let mut data = one(Schedule::Daily, NotifyWhen::Due);
        data.skip_completed = false;
        assert!(data.toggle_complete("game-1", "r-1", &clock(0)));
        let list = entries(&data, &clock(0));
        let queue = rotation(&data, &list);
        assert!(current(&list, &queue, 0).unwrap().done);
        data.skip_completed = true;
        let list = entries(&data, &clock(0));
        let queue = rotation(&data, &list);
        assert!(current(&list, &queue, 0).is_none());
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
        assert_eq!(next, Some(4 * 3_600));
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

    /// Plays the notification loop: sync, announce, sleep until the next wake. Returns
    /// `(when it showed, the cycle end it announced)`.
    fn play(data: &mut GameReminders, from: i64, to: i64) -> Vec<(i64, i64)> {
        let (mut now, mut shown) = (from, Vec::new());
        for _ in 0..200 {
            let (due_now, next) = alerts(data, &clock(now));
            for alert in due_now {
                data.mark_notified(&alert.game, &alert.reminder, alert.due);
                shown.push((now, alert.due));
            }
            match next {
                Some(at) if at <= to => now = at.max(now + 1),
                _ => break,
            }
        }
        shown
    }

    fn one(schedule: Schedule, when: NotifyWhen) -> GameReminders {
        let mut data = GameReminders::default();
        let notify = Some(Notify { when, only_if_open: false });
        data.add_game(
            Game {
                name: "G".into(),
                reminders: vec![Reminder { notify, ..Reminder::new("R", schedule) }],
                ..Game::default()
            },
            0,
        );
        data
    }

    #[test]
    fn every_repeating_schedule_announces_each_cycle_end_at_the_lead() {
        const D: i64 = 86_400;
        let day = |text: &str| Date::parse(text).unwrap();
        // Resets at 04:00 UTC; 1970-01-05 is a Monday.
        let schedules = [
            (Schedule::Daily, 4 * 3_600 + D, D),
            (Schedule::Weekly { day: None }, 4 * 3_600 + 4 * D, 7 * D),
            (Schedule::Every { days: 3, next: day("1970-01-02") }, 4 * 3_600 + D, 3 * D),
        ];
        for (schedule, first_due, period) in schedules {
            for when in [NotifyWhen::Due, NotifyWhen::HourBefore, NotifyWhen::DayBefore] {
                let mut data = one(schedule.clone(), when);
                let from = first_due + 3_600;
                let to = from + 4 * period;
                let shown = play(&mut data, from, to);
                let lead = when.lead_seconds();
                for n in 1..=4 {
                    let cycle = first_due + n * period;
                    let hits: Vec<_> = shown.iter().filter(|(_, due)| *due == cycle).collect();
                    assert_eq!(hits.len(), 1, "{schedule:?} {when:?} cycle {n}: {shown:?}");
                    // Announced on time, unless the cycle was already inside its lead when the loop began.
                    assert_eq!(hits[0].0, (cycle - lead).max(from), "{schedule:?} {when:?} cycle {n}");
                }
                assert_eq!(shown.iter().filter(|(_, due)| *due <= first_due).count(), 0, "no stale resets: {shown:?}");
            }
        }
    }

    #[test]
    fn when_due_fires_at_the_reset_instead_of_moving_to_the_next_cycle() {
        let mut data = one(Schedule::Daily, NotifyWhen::Due);
        // 04:00 on day 1.
        let reset = 86_400 + 4 * 3_600;
        let (before, next) = alerts(&data, &clock(reset - 1));
        assert!(before.is_empty());
        assert_eq!(next, Some(reset));
        let (at, next) = alerts(&data, &clock(reset));
        assert_eq!(at.iter().map(|a| a.due).collect::<Vec<_>>(), [reset]);
        assert_eq!(next, Some(reset + 86_400));
        assert!(data.mark_notified("game-1", "r-1", reset));
        assert!(alerts(&data, &clock(reset + 5)).0.is_empty());
        // Hours later nothing is announced for a reset that long passed.
        assert!(one(Schedule::Daily, NotifyWhen::Due).game("game-1").is_some());
        assert!(alerts(&one(Schedule::Daily, NotifyWhen::Due), &clock(reset + 7_200)).0.is_empty());
    }

    #[test]
    fn an_ended_event_is_still_announced_within_the_stale_window() {
        let ends = Date::parse("1970-01-03").unwrap();
        let end = 2 * 86_400 + 4 * 3_600;
        for (when, lead) in [(NotifyWhen::Due, 0), (NotifyWhen::HourBefore, 3_600), (NotifyWhen::DayBefore, 86_400)] {
            let mut data = one(Schedule::Event { starts: None, ends }, when);
            let shown = play(&mut data, 0, end + 10);
            assert_eq!(shown, [(end - lead, end)], "{when:?}");
            // Past the end it no longer shows, yet an unannounced alert still comes within a day.
            let fresh = one(Schedule::Event { starts: None, ends }, when);
            assert_eq!(alerts(&fresh, &clock(end + 60)).0.len(), 1, "{when:?}");
            assert!(alerts(&fresh, &clock(end + 86_400)).0.is_empty(), "{when:?} stale");
            assert!(entries(&fresh, &clock(end + 60)).is_empty());
        }
        let not_started =
            one(Schedule::Event { starts: Some(Date::parse("1970-01-02").unwrap()), ends }, NotifyWhen::Due);
        assert!(alerts(&not_started, &clock(3_600)).0.is_empty());
    }

    #[test]
    fn a_new_reminder_does_not_announce_an_old_reset() {
        let data = one(Schedule::Weekly { day: None }, NotifyWhen::Due);
        assert!(alerts(&data, &clock(3 * 86_400)).0.is_empty());
    }

    #[test]
    fn energy_math_saturates_instead_of_overflowing() {
        let schedule =
            Schedule::Energy { cap: u32::MAX, minutes: u32::MAX, stored_cap: u32::MAX, stored_minutes: u32::MAX };
        let r = Reminder { energy_at: i64::MAX / 2, ..Reminder::new("E", schedule) };
        let e = energy(&r, i64::MIN).unwrap();
        assert_eq!(e.full_at, i64::MAX);
        let r = Reminder { energy_at: i64::MIN, ..r };
        assert!(energy(&r, i64::MAX).is_some());
    }
}
