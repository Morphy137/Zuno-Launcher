//! The Focus session across restarts: phase, time left, round and whether it runs, kept on the wall
//! clock next to the caches (local to the PC, never in the config or an export).

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::{FocusSettings, Phase, Status, Timer};

/// Finished rounds count towards the long break for this long after the timer last moved.
const FRESH: Duration = Duration::from_secs(8 * 3600);
/// Longest time left a file may ask for: the longest phase with plenty of extensions.
const LONGEST_MS: u64 = 24 * 3_600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "status")]
enum State {
    /// Between phases.
    Idle,
    /// Ends at `until`, Unix ms.
    #[serde(rename_all = "camelCase")]
    Running { until: u64 },
    #[serde(rename_all = "camelCase")]
    Paused { left: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    phase: Phase,
    #[serde(flatten)]
    state: State,
    /// Length of the phase with its extensions, ms.
    total: u64,
    /// Rounds finished since the last long break.
    done: u32,
    /// Unix ms.
    saved_at: u64,
}

/// The focus sessions finished today.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Today {
    /// `Date::ordinal`.
    day: i64,
    pub sessions: u32,
    pub minutes: u32,
}

impl Today {
    fn file() -> Option<PathBuf> {
        crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("focus-today.json"))
    }

    pub fn load() -> Self {
        let read = || serde_json::from_slice(&std::fs::read(Self::file()?).ok()?).ok();
        read().unwrap_or_default()
    }

    /// Itself on `day`, empty on another one.
    pub fn on(self, day: i64) -> Self {
        if self.day == day { self } else { Self { day, ..Self::default() } }
    }

    /// One more session of `length`, finished on `day`.
    pub fn with(self, day: i64, length: Duration) -> Self {
        let today = self.on(day);
        let minutes = (length.as_secs() / 60) as u32;
        Self { sessions: today.sessions + 1, minutes: today.minutes.saturating_add(minutes), ..today }
    }

    pub fn store(&self) {
        if let (Some(file), Ok(json)) = (Self::file(), serde_json::to_vec(self)) {
            write(&file, &json);
        }
    }
}

/// Milliseconds of the wall clock.
pub fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn file() -> Option<PathBuf> {
    crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("focus-session.json"))
}

impl Session {
    /// `None` when there is nothing to come back to: no phase under way and no finished round.
    pub fn of(timer: &Timer, now: Instant, wall: u64) -> Option<Self> {
        let state = match timer.status {
            Status::Idle if timer.phase == Phase::Focus && timer.done == 0 => return None,
            Status::Idle => State::Idle,
            Status::Running { until } => {
                State::Running { until: wall + until.saturating_duration_since(now).as_millis() as u64 }
            }
            Status::Paused { left } => State::Paused { left: left.as_millis() as u64 },
        };
        Some(Self {
            phase: timer.phase,
            state,
            total: timer.total.as_millis() as u64,
            done: timer.done,
            saved_at: wall,
        })
    }

    /// The timer this session continues as. A phase that ended while Zuno was closed ends silently:
    /// the next one goes on from that moment when it starts by itself and still has time left;
    /// otherwise it waits to be started. More than one phase is never made up for.
    pub fn restore(&self, settings: &FocusSettings, now: Instant, wall: u64) -> Timer {
        let mut timer = Timer::new(settings);
        timer.done = self.done.min(settings.long_break_every);
        timer.enter(self.phase, settings);
        let stale = |since: u64| wall.saturating_sub(since) > FRESH.as_millis() as u64;
        match self.state {
            State::Paused { left } => {
                timer.total = Duration::from_millis(self.total.clamp(1, LONGEST_MS));
                timer.status = Status::Paused { left: Duration::from_millis(left).min(timer.total) };
            }
            State::Running { until } if until > wall => {
                timer.total = Duration::from_millis(self.total.clamp(1, LONGEST_MS));
                // A clock set back never makes the phase longer than it is.
                let left = Duration::from_millis(until - wall).min(timer.total);
                timer.status = Status::Running { until: now + left };
            }
            State::Running { until } if !stale(until) => {
                let ago = Duration::from_millis(wall - until);
                timer.finish(now, settings);
                if let Status::Running { until } = &mut timer.status {
                    match until.checked_sub(ago).filter(|until| *until > now) {
                        Some(earlier) => *until = earlier,
                        None => timer.stop(settings),
                    }
                }
            }
            State::Idle if !stale(self.saved_at) => {}
            _ => timer = Timer::new(settings),
        }
        timer
    }

    pub fn load() -> Option<Self> {
        serde_json::from_slice(&std::fs::read(file()?).ok()?).ok()
    }
}

/// Keeps `session` for the next start, or forgets the last one.
pub fn store(session: Option<&Session>) {
    let Some(file) = file() else { return };
    let Some(json) = session.and_then(|s| serde_json::to_vec(s).ok()) else {
        let _ = std::fs::remove_file(file);
        return;
    };
    write(&file, &json);
}

fn write(file: &Path, json: &[u8]) {
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = crate::fsutil::write_atomic(file, json);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60_000;
    const WALL: u64 = 1_800_000_000_000;

    fn round_trip(session: &Session) -> Session {
        serde_json::from_slice(&serde_json::to_vec(session).unwrap()).unwrap()
    }

    fn running(settings: &FocusSettings, now: Instant) -> Session {
        let mut timer = Timer::new(settings);
        timer.start(now);
        round_trip(&Session::of(&timer, now, WALL).unwrap())
    }

    #[test]
    fn nothing_under_way_is_nothing_to_keep() {
        let timer = Timer::new(&FocusSettings::default());
        assert_eq!(Session::of(&timer, Instant::now(), WALL), None);
    }

    #[test]
    fn a_running_phase_goes_on_by_the_wall_clock() {
        let (settings, now) = (FocusSettings::default(), Instant::now());
        let timer = running(&settings, now).restore(&settings, now, WALL + 10 * MIN);
        assert!(timer.is_running());
        assert_eq!((timer.phase(), timer.seconds_left(now)), (Phase::Focus, 15 * 60));
        // The clock went back an hour: never more than the whole phase.
        let back = running(&settings, now).restore(&settings, now, WALL - 60 * MIN);
        assert_eq!(back.seconds_left(now), 25 * 60);
    }

    #[test]
    fn a_paused_phase_keeps_its_time_and_extensions() {
        let (settings, now) = (FocusSettings::default(), Instant::now());
        let mut timer = Timer::new(&settings);
        timer.start(now);
        timer.extend(Duration::from_secs(300));
        timer.pause(now + Duration::from_secs(600));
        let session = round_trip(&Session::of(&timer, now, WALL).unwrap());
        let back = session.restore(&settings, now, WALL + 48 * 60 * MIN);
        assert!(back.in_session() && !back.is_running());
        assert_eq!((back.seconds_left(now), back.total().as_secs()), (20 * 60, 30 * 60));
    }

    #[test]
    fn a_phase_that_ended_meanwhile_moves_on_once() {
        let now = Instant::now();
        let settings = FocusSettings { auto_focus: true, ..Default::default() };
        // Two minutes into the break that starts by itself.
        let soon = running(&settings, now).restore(&settings, now, WALL + 27 * MIN);
        assert_eq!((soon.phase(), soon.is_running(), soon.seconds_left(now)), (Phase::ShortBreak, true, 3 * 60));
        // That break is over as well: the round counts and the next focus waits.
        let later = running(&settings, now).restore(&settings, now, WALL + 90 * MIN);
        assert_eq!((later.phase(), later.in_session(), later.done), (Phase::Focus, false, 1));
        // Breaks started by hand wait too.
        let manual = FocusSettings { auto_breaks: false, ..Default::default() };
        let waits = running(&manual, now).restore(&manual, now, WALL + 27 * MIN);
        assert_eq!((waits.phase(), waits.in_session()), (Phase::ShortBreak, false));
    }

    #[test]
    fn today_counts_only_its_own_sessions() {
        let today = Today::default().with(100, Duration::from_secs(25 * 60)).with(100, Duration::from_secs(30 * 60));
        assert_eq!((today.sessions, today.minutes), (2, 55));
        assert_eq!(today.on(101), Today { day: 101, ..Today::default() });
        assert_eq!(today.with(101, Duration::from_secs(25 * 60)).sessions, 1);
    }

    #[test]
    fn rounds_of_another_day_are_forgotten() {
        let (settings, now) = (FocusSettings::default(), Instant::now());
        let old = running(&settings, now).restore(&settings, now, WALL + 24 * 60 * MIN);
        assert_eq!((old.phase(), old.in_session(), old.done), (Phase::Focus, false, 0));
        let idle = Session { phase: Phase::Focus, state: State::Idle, total: 0, done: 2, saved_at: WALL };
        assert_eq!(idle.restore(&settings, now, WALL + 60 * MIN).done, 2);
        assert_eq!(idle.restore(&settings, now, WALL + 24 * 60 * MIN).done, 0);
    }
}
