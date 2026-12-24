//! The Focus widget, UI-agnostic: its settings as stored in the config, the Pomodoro state
//! machine, which sky scene the time of day picks and the "quiet while focusing" hook other
//! widgets read.

use std::{
    sync::atomic::{AtomicU8, Ordering},
    time::{Duration, Instant},
};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[cfg(windows)]
pub mod native;
pub mod saved;
pub mod sun;

/// Minutes of the day (0..1440), serialized as `HH:MM`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Clock(u16);

pub const DAY_MINUTES: u16 = 24 * 60;

impl Clock {
    pub const fn new(hour: u16, minute: u16) -> Self {
        Self((hour % 24) * 60 + minute % 60)
    }

    pub fn from_minutes(minutes: i32) -> Self {
        Self(minutes.rem_euclid(i32::from(DAY_MINUTES)) as u16)
    }

    pub fn minutes(self) -> u16 {
        self.0
    }

    /// `H:MM`, `HH:MM` or a bare hour.
    pub fn parse(text: &str) -> Option<Self> {
        let (hour, minute) = text.trim().split_once(':').unwrap_or((text.trim(), "0"));
        let (hour, minute) = (hour.trim().parse::<u16>().ok()?, minute.trim().parse::<u16>().ok()?);
        (hour < 24 && minute < 60).then(|| Self::new(hour, minute))
    }
}

impl std::fmt::Display for Clock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl Serialize for Clock {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Clock {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Clock::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("invalid time {text}")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Scene {
    Day,
    Afternoon,
    Night,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SceneChoice {
    /// Follow the time of day.
    #[default]
    Auto,
    Day,
    Afternoon,
    Night,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EndSound {
    #[default]
    Chime,
    System,
    None,
}

/// What the + button can add, seconds.
pub const EXTENSIONS: [u32; 3] = [30, 60, 300];

pub const MAX_FOCUS_MIN: u32 = 180;
pub const MAX_BREAK_MIN: u32 = 60;
/// More session dots than this would not fit under the time.
pub const MAX_SESSIONS: u32 = 8;
pub const MAX_LABEL: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FocusSettings {
    pub focus_min: u32,
    pub short_break_min: u32,
    pub long_break_min: u32,
    /// A long break follows every this many focus sessions.
    pub long_break_every: u32,
    pub extend_secs: u32,
    /// Empty: the localized default.
    pub label: String,
    pub scene: SceneChoice,
    pub end_sound: EndSound,
    /// Show a Windows notification when a phase ends.
    pub end_notice: bool,
    pub auto_breaks: bool,
    pub auto_focus: bool,
    pub day_start: Clock,
    pub afternoon_start: Clock,
    pub night_start: Clock,
    /// Take the scene ranges from sunrise and sunset at this PC's location.
    pub use_sun: bool,
    pub animate: bool,
    pub hide_discord_previews: bool,
    pub lower_music: bool,
    pub dock_timer: bool,
}

impl Default for FocusSettings {
    fn default() -> Self {
        Self {
            focus_min: 25,
            short_break_min: 5,
            long_break_min: 15,
            long_break_every: 4,
            extend_secs: 30,
            label: String::new(),
            scene: SceneChoice::Auto,
            end_sound: EndSound::Chime,
            end_notice: true,
            auto_breaks: true,
            auto_focus: false,
            day_start: Clock::new(6, 0),
            afternoon_start: Clock::new(16, 0),
            night_start: Clock::new(19, 0),
            use_sun: false,
            animate: true,
            hide_discord_previews: true,
            lower_music: false,
            dock_timer: true,
        }
    }
}

/// The three scene boundaries of a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ranges {
    pub day: Clock,
    pub afternoon: Clock,
    pub night: Clock,
}

impl Ranges {
    pub fn scene_at(&self, now: Clock) -> Scene {
        // A range may wrap past midnight; one that starts where it ends is empty.
        let within = |from: Clock, to: Clock| {
            if from <= to { from <= now && now < to } else { now >= from || now < to }
        };
        if within(self.day, self.afternoon) {
            Scene::Day
        } else if within(self.afternoon, self.night) {
            Scene::Afternoon
        } else {
            Scene::Night
        }
    }

    /// Minutes from `now` to the next boundary (1..=1440).
    pub fn minutes_to_next(&self, now: Clock) -> u16 {
        [self.day, self.afternoon, self.night]
            .into_iter()
            .map(|b| match (b.0 + DAY_MINUTES - now.0) % DAY_MINUTES {
                0 => DAY_MINUTES,
                wait => wait,
            })
            .min()
            .unwrap_or(DAY_MINUTES)
    }
}

impl FocusSettings {
    /// Keeps hand-edited values usable.
    pub fn normalized(mut self) -> Self {
        self.focus_min = self.focus_min.clamp(1, MAX_FOCUS_MIN);
        self.short_break_min = self.short_break_min.clamp(1, MAX_BREAK_MIN);
        self.long_break_min = self.long_break_min.clamp(1, MAX_BREAK_MIN);
        self.long_break_every = self.long_break_every.clamp(1, MAX_SESSIONS);
        if !EXTENSIONS.contains(&self.extend_secs) {
            self.extend_secs = EXTENSIONS[0];
        }
        if self.label.chars().count() > MAX_LABEL {
            self.label = self.label.chars().take(MAX_LABEL).collect();
        }
        self
    }

    pub fn minutes(&self, phase: Phase) -> u32 {
        match phase {
            Phase::Focus => self.focus_min,
            Phase::ShortBreak => self.short_break_min,
            Phase::LongBreak => self.long_break_min,
        }
    }

    fn length(&self, phase: Phase) -> Duration {
        Duration::from_secs(u64::from(self.minutes(phase)) * 60)
    }

    /// The ranges the user typed.
    pub fn ranges(&self) -> Ranges {
        Ranges { day: self.day_start, afternoon: self.afternoon_start, night: self.night_start }
    }

    /// The scene to show at `now`; `ranges` are the typed ones or the ones from the sun.
    pub fn scene(&self, ranges: Ranges, now: Clock) -> Scene {
        match self.scene {
            SceneChoice::Auto => ranges.scene_at(now),
            SceneChoice::Day => Scene::Day,
            SceneChoice::Afternoon => Scene::Afternoon,
            SceneChoice::Night => Scene::Night,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Focus,
    ShortBreak,
    LongBreak,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    /// Not started: the phase shows its full length.
    Idle,
    Running {
        until: Instant,
    },
    Paused {
        left: Duration,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dot {
    Done,
    Current,
    Todo,
}

/// The Pomodoro timer. Time comes in from the caller, so nothing here ticks on its own.
#[derive(Clone, Debug)]
pub struct Timer {
    phase: Phase,
    status: Status,
    /// Length of the current phase, extensions included.
    total: Duration,
    /// Focus sessions finished since the last long break.
    done: u32,
}

impl Timer {
    pub fn new(settings: &FocusSettings) -> Self {
        Self { phase: Phase::Focus, status: Status::Idle, total: settings.length(Phase::Focus), done: 0 }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn total(&self) -> Duration {
        self.total
    }

    pub fn is_running(&self) -> bool {
        matches!(self.status, Status::Running { .. })
    }

    /// A phase is under way, running or paused.
    pub fn in_session(&self) -> bool {
        self.status != Status::Idle
    }

    /// A focus phase is counting down: the time to keep things quiet.
    pub fn focusing(&self) -> bool {
        self.phase == Phase::Focus && self.is_running()
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        match self.status {
            Status::Idle => self.total,
            Status::Running { until } => until.saturating_duration_since(now),
            Status::Paused { left } => left,
        }
    }

    /// Whole seconds left, as shown (a started second counts until it ends).
    pub fn seconds_left(&self, now: Instant) -> u64 {
        self.remaining(now).as_millis().div_ceil(1000) as u64
    }

    /// Time until the shown second changes.
    pub fn until_next_second(&self, now: Instant) -> Duration {
        let left = self.remaining(now);
        match left.subsec_nanos() {
            0 => left.min(Duration::from_secs(1)),
            nanos => Duration::from_nanos(u64::from(nanos)),
        }
    }

    /// Elapsed part of the phase, 0..=1.
    pub fn progress(&self, now: Instant) -> f32 {
        let total = self.total.as_secs_f32().max(1.0);
        (1.0 - self.remaining(now).as_secs_f32() / total).clamp(0.0, 1.0)
    }

    /// Starts an idle phase or resumes a paused one.
    pub fn start(&mut self, now: Instant) {
        if !self.is_running() {
            self.status = Status::Running { until: now + self.remaining(now) };
        }
    }

    pub fn pause(&mut self, now: Instant) {
        if self.is_running() {
            self.status = Status::Paused { left: self.remaining(now) };
        }
    }

    pub fn toggle(&mut self, now: Instant) {
        if self.is_running() { self.pause(now) } else { self.start(now) }
    }

    /// Ends the session: back to a focus phase that has not started.
    pub fn stop(&mut self, settings: &FocusSettings) {
        if self.phase == Phase::LongBreak {
            self.done = 0;
        }
        self.enter(Phase::Focus, settings);
    }

    /// Adds time to a session under way.
    pub fn extend(&mut self, by: Duration) {
        self.status = match self.status {
            Status::Idle => return,
            Status::Running { until } => Status::Running { until: until + by },
            Status::Paused { left } => Status::Paused { left: left + by },
        };
        self.total += by;
    }

    /// New settings: a phase that has not started takes its new length.
    pub fn apply(&mut self, settings: &FocusSettings) {
        if self.status == Status::Idle {
            self.total = settings.length(self.phase);
        }
    }

    /// Ends the phase once its time is up; returns the phase that ended.
    pub fn tick(&mut self, now: Instant, settings: &FocusSettings) -> Option<Phase> {
        if !self.is_running() || !self.remaining(now).is_zero() {
            return None;
        }
        Some(self.finish(now, settings))
    }

    /// Ends the current phase at `now` and moves on to the next one; returns the phase that ended.
    fn finish(&mut self, now: Instant, settings: &FocusSettings) -> Phase {
        let ended = self.phase;
        if ended == Phase::Focus {
            self.done += 1;
        } else if ended == Phase::LongBreak {
            self.done = 0;
        }
        let next = match ended {
            Phase::Focus if self.done >= settings.long_break_every => Phase::LongBreak,
            Phase::Focus => Phase::ShortBreak,
            _ => Phase::Focus,
        };
        self.enter(next, settings);
        let auto = if next == Phase::Focus { settings.auto_focus } else { settings.auto_breaks };
        if auto {
            self.start(now);
        }
        ended
    }

    fn enter(&mut self, phase: Phase, settings: &FocusSettings) {
        self.phase = phase;
        self.status = Status::Idle;
        self.total = settings.length(phase);
    }

    /// What comes after the current phase.
    pub fn next_phase(&self, settings: &FocusSettings) -> Phase {
        match self.phase {
            Phase::Focus if self.done + 1 >= settings.long_break_every => Phase::LongBreak,
            Phase::Focus => Phase::ShortBreak,
            _ => Phase::Focus,
        }
    }

    /// One dot per session of the cycle.
    pub fn dots(&self, settings: &FocusSettings) -> Vec<Dot> {
        (0..settings.long_break_every)
            .map(|i| match i {
                i if i < self.done => Dot::Done,
                i if i == self.done => Dot::Current,
                _ => Dot::Todo,
            })
            .collect()
    }
}

/// `m:ss` (`mm:ss` from ten minutes), as the countdown shows it.
pub fn clock_text(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

// ---- Quiet hook ---------------------------------------------------------------------------------

/// What other widgets should hold back right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quiet {
    /// A focus phase is counting down.
    pub focusing: bool,
    /// Message previews (Discord and the like) should stay hidden.
    pub hide_discord_previews: bool,
}

static QUIET: AtomicU8 = AtomicU8::new(0);

/// The current quiet state, readable from anywhere. The app signals every change.
pub fn quiet() -> Quiet {
    let bits = QUIET.load(Ordering::Relaxed);
    Quiet { focusing: bits & 1 != 0, hide_discord_previews: bits & 2 != 0 }
}

pub fn set_quiet(quiet: Quiet) {
    QUIET.store(u8::from(quiet.focusing) | u8::from(quiet.hide_discord_previews) << 1, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, seconds: u64) -> Instant {
        start + Duration::from_secs(seconds)
    }

    #[test]
    fn a_cycle_ends_in_a_long_break() {
        let settings = FocusSettings { long_break_every: 2, auto_focus: true, ..Default::default() };
        let mut now = Instant::now();
        let mut timer = Timer::new(&settings);
        timer.start(now);
        let mut seen = Vec::new();
        for _ in 0..4 {
            now += timer.remaining(now);
            seen.push(timer.tick(now, &settings).unwrap());
            assert!(timer.is_running());
        }
        assert_eq!(seen, [Phase::Focus, Phase::ShortBreak, Phase::Focus, Phase::LongBreak]);
        assert_eq!(timer.dots(&settings), [Dot::Current, Dot::Todo]);
    }

    #[test]
    fn pause_keeps_the_time_and_extend_adds_to_it() {
        let settings = FocusSettings::default();
        let start = Instant::now();
        let mut timer = Timer::new(&settings);
        timer.extend(Duration::from_secs(30));
        assert_eq!(timer.total(), Duration::from_secs(1500), "an idle timer is not extended");
        timer.start(start);
        timer.pause(after(start, 608));
        assert_eq!(timer.seconds_left(after(start, 900)), 892);
        assert_eq!(clock_text(892), "14:52");
        timer.extend(Duration::from_secs(30));
        timer.start(after(start, 900));
        assert_eq!(timer.seconds_left(after(start, 901)), 921);
        assert_eq!(timer.total(), Duration::from_secs(1530));
        assert!(timer.tick(after(start, 901), &settings).is_none());
    }

    #[test]
    fn stop_returns_to_an_idle_focus_phase_and_keeps_the_dots() {
        let settings = FocusSettings { auto_breaks: false, ..Default::default() };
        let start = Instant::now();
        let mut timer = Timer::new(&settings);
        timer.start(start);
        assert_eq!(timer.next_phase(&settings), Phase::ShortBreak);
        assert_eq!(timer.tick(after(start, 1500), &settings), Some(Phase::Focus));
        assert_eq!((timer.phase(), timer.in_session()), (Phase::ShortBreak, false));
        timer.stop(&settings);
        assert_eq!(timer.phase(), Phase::Focus);
        assert_eq!(timer.dots(&settings), [Dot::Done, Dot::Current, Dot::Todo, Dot::Todo]);
    }

    #[test]
    fn the_shown_second_changes_on_time() {
        let settings = FocusSettings::default();
        let start = Instant::now();
        let mut timer = Timer::new(&settings);
        timer.start(start);
        let now = start + Duration::from_millis(2_250);
        assert_eq!(timer.seconds_left(now), 1498);
        assert_eq!(timer.until_next_second(now), Duration::from_millis(750));
    }

    #[test]
    fn scenes_follow_the_ranges_around_midnight() {
        let ranges = FocusSettings::default().ranges();
        let at = |h, m| ranges.scene_at(Clock::new(h, m));
        assert_eq!(at(6, 0), Scene::Day);
        assert_eq!(at(15, 59), Scene::Day);
        assert_eq!(at(16, 0), Scene::Afternoon);
        assert_eq!(at(19, 0), Scene::Night);
        assert_eq!(at(2, 30), Scene::Night);
        assert_eq!(ranges.minutes_to_next(Clock::new(15, 0)), 60);
        assert_eq!(ranges.minutes_to_next(Clock::new(19, 0)), 11 * 60);
        let forced = FocusSettings { scene: SceneChoice::Night, ..Default::default() };
        assert_eq!(forced.scene(ranges, Clock::new(9, 0)), Scene::Night);
    }

    #[test]
    fn settings_round_trip_and_clamp_hand_edits() {
        let settings: FocusSettings =
            serde_json::from_str(r#"{ "focusMin": 900, "extendSecs": 45, "dayStart": "7:30" }"#).unwrap();
        let settings = settings.normalized();
        assert_eq!((settings.focus_min, settings.extend_secs), (MAX_FOCUS_MIN, 30));
        assert_eq!(settings.day_start.to_string(), "07:30");
        assert!(serde_json::to_string(&settings).unwrap().contains(r#""dayStart":"07:30""#));
        assert!(Clock::parse("24:00").is_none());
        assert_eq!(Clock::parse("18"), Some(Clock::new(18, 0)));
    }
}
