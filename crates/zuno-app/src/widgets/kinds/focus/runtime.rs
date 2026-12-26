//! The running Focus widget: one timer shared by the panel, the desktop card and the dock. It
//! exists only while the widget is added. A one-second task runs only while the timer counts down;
//! otherwise the only wake-up is a one-shot at the next scene change.

use std::time::{Duration, Instant};

use zuno_core::{
    focus::{
        self, Dot, FocusSettings, Phase, Quiet, Ranges, Scene, SceneChoice, Timer,
        native::{self, Ducker},
        saved::{self, Session, Today},
        sun,
    },
    widgets::{self, Date, WidgetKind},
};
use zuno_shell::gpui::{App, BorrowAppContext as _, Global, Task};
use zuno_ui::i18n::t;

use crate::{
    app::{Input, Inputs},
    state::Store,
    toast,
};

struct Runtime {
    settings: FocusSettings,
    timer: Timer,
    tick: Option<Task<()>>,
    /// One-shot to the next scene change.
    scene_clock: Option<Task<()>>,
    /// This PC's position, asked once while "use sunrise and sunset" is on.
    location: Location,
    ducker: Option<Ducker>,
    /// Counts the jumps of the countdown (another phase, stop, added time).
    jumps: u32,
    today: Today,
}

impl Global for Runtime {}

#[derive(Clone, Copy, Debug, Default)]
enum Location {
    #[default]
    Unknown,
    Finding,
    At(f64, f64),
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Toggle,
    Stop,
    Extend,
}

/// Everything a surface draws, taken at render time.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub settings: FocusSettings,
    pub phase: Phase,
    pub running: bool,
    pub in_session: bool,
    pub seconds_left: u64,
    pub total_seconds: u64,
    /// Elapsed part of the phase, 0..=1.
    pub progress: f32,
    pub dots: Vec<Dot>,
    pub next: Phase,
    pub scene: Scene,
    /// Changes when the time jumps instead of counting down, so a surface can animate it.
    pub jumps: u32,
    pub today: Today,
}

impl Snapshot {
    pub fn time(&self) -> String {
        focus::clock_text(self.seconds_left)
    }

    /// Seconds the phase has been counting, for the scene's slow drift.
    pub fn elapsed(&self) -> u64 {
        self.total_seconds.saturating_sub(self.seconds_left)
    }
}

/// Follows the config: creates, updates or drops the runtime.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let Some(settings) = config
        .widget_active(WidgetKind::Focus)
        .then(|| config.focus_settings().cloned().map(FocusSettings::normalized))
        .flatten()
    else {
        if cx.has_global::<Runtime>() {
            // The widget was removed: its session ends with it.
            shutdown(cx);
            saved::store(None);
        }
        return;
    };
    match cx.try_global::<Runtime>() {
        Some(runtime) if runtime.settings == settings => return,
        Some(_) => cx.update_global(|runtime: &mut Runtime, _| {
            let before = runtime.timer.total();
            runtime.timer.apply(&settings);
            runtime.jumps += u32::from(runtime.timer.total() != before);
            runtime.settings = settings;
        }),
        None => {
            // The session a previous run left under way.
            let timer = Session::load().map_or_else(
                || Timer::new(&settings),
                |session| session.restore(&settings, Instant::now(), saved::unix_ms()),
            );
            cx.set_global(Runtime {
                timer,
                settings,
                tick: None,
                scene_clock: None,
                location: Location::Unknown,
                ducker: None,
                jumps: 0,
                today: Today::load(),
            });
            arm_tick(cx);
        }
    }
    locate(cx);
    arm_scene_clock(cx);
    changed(cx);
}

/// Stops everything and gives media apps their volume back (widget removed, or Zuno quitting).
pub fn shutdown(cx: &mut App) {
    if !cx.has_global::<Runtime>() {
        return;
    }
    drop(cx.remove_global::<Runtime>());
    focus::set_quiet(Quiet::default());
    signal(cx);
}

pub fn command(command: Command, cx: &mut App) {
    if !cx.has_global::<Runtime>() {
        return;
    }
    cx.update_global(|runtime: &mut Runtime, _| {
        let now = Instant::now();
        match command {
            Command::Toggle => return runtime.timer.toggle(now),
            Command::Stop => runtime.timer.stop(&runtime.settings),
            Command::Extend => runtime.timer.extend(Duration::from_secs(u64::from(runtime.settings.extend_secs))),
        }
        runtime.jumps += 1;
    });
    arm_tick(cx);
    changed(cx);
}

pub fn snapshot(cx: &App) -> Snapshot {
    let now = Instant::now();
    let (settings, timer, jumps, today) = match cx.try_global::<Runtime>() {
        Some(runtime) => (runtime.settings.clone(), runtime.timer.clone(), runtime.jumps, runtime.today),
        // A card drawn before the first sync (or in a settings preview) shows the resting timer.
        None => {
            let settings = Store::of(cx).config.focus_settings().cloned().unwrap_or_default().normalized();
            let timer = Timer::new(&settings);
            (settings, timer, 0, Today::default())
        }
    };
    let scene = settings.scene(ranges(cx), native::now());
    Snapshot {
        phase: timer.phase(),
        running: timer.is_running(),
        in_session: timer.in_session(),
        seconds_left: timer.seconds_left(now),
        total_seconds: timer.total().as_secs(),
        progress: timer.progress(now),
        dots: timer.dots(&settings),
        next: timer.next_phase(&settings),
        scene,
        settings,
        jumps,
        today: today.on(widgets::today().ordinal()),
    }
}

/// The session the dock shows, if there is one to show.
pub fn session(cx: &App) -> Option<Snapshot> {
    let runtime = cx.try_global::<Runtime>()?;
    let in_dock = Store::of(cx).config.widget_in_dock(WidgetKind::Focus);
    (in_dock && runtime.timer.in_session() && runtime.settings.dock_timer).then(|| snapshot(cx))
}

/// The scene boundaries in force: from the sun when asked and known, else the typed ones.
pub fn ranges(cx: &App) -> Ranges {
    let Some(runtime) = cx.try_global::<Runtime>() else {
        return Store::of(cx).config.focus_settings().map_or_else(|| FocusSettings::default().ranges(), |s| s.ranges());
    };
    let from_sun = match runtime.location {
        Location::At(latitude, longitude) if runtime.settings.use_sun => {
            let today: Date = widgets::today();
            sun::ranges(today, latitude, longitude, native::utc_offset())
        }
        _ => None,
    };
    from_sun.unwrap_or_else(|| runtime.settings.ranges())
}

/// Sunrise and sunset were asked for but Windows would not tell where this PC is.
pub fn location_failed(cx: &App) -> bool {
    cx.try_global::<Runtime>().is_some_and(|r| r.settings.use_sun && matches!(r.location, Location::Unavailable))
}

fn locate(cx: &mut App) {
    let wanted = cx.update_global(|runtime: &mut Runtime, _| {
        if !runtime.settings.use_sun {
            // Asking again after the user turns it back on picks up a changed permission.
            if matches!(runtime.location, Location::Unavailable) {
                runtime.location = Location::Unknown;
            }
            return false;
        }
        let ask = matches!(runtime.location, Location::Unknown);
        if ask {
            runtime.location = Location::Finding;
        }
        ask
    });
    if !wanted {
        return;
    }
    let find = cx.background_executor().spawn(async { native::location() });
    cx.spawn(async move |cx| {
        let found = find.await;
        cx.update(|cx| {
            if !cx.has_global::<Runtime>() {
                return;
            }
            cx.update_global(|runtime: &mut Runtime, _| {
                runtime.location = found.map_or(Location::Unavailable, |(a, b)| Location::At(a, b));
            });
            arm_scene_clock(cx);
            signal(cx);
        });
    })
    .detach();
}

fn arm_scene_clock(cx: &mut App) {
    let ranges = ranges(cx);
    let follows = cx.global::<Runtime>().settings.scene == SceneChoice::Auto;
    let task = follows.then(|| {
        let wait = u64::from(ranges.minutes_to_next(native::now())) * 60;
        let wait = Duration::from_secs(wait.saturating_sub(u64::from(native::second())) + 1);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            cx.update(|cx| {
                if cx.has_global::<Runtime>() {
                    arm_scene_clock(cx);
                    signal(cx);
                }
            });
        })
    });
    cx.update_global(|runtime: &mut Runtime, _| runtime.scene_clock = task);
}

/// (Re)starts the one-second task while the timer runs; drops it otherwise.
fn arm_tick(cx: &mut App) {
    let running = cx.global::<Runtime>().timer.is_running();
    let task = running.then(|| {
        cx.spawn(async move |cx| {
            let next = |cx: &mut App| {
                cx.try_global::<Runtime>()
                    .filter(|r| r.timer.is_running())
                    .map(|r| r.timer.until_next_second(Instant::now()))
            };
            while let Some(wait) = cx.update(next) {
                cx.background_executor().timer(wait).await;
                cx.update(tick);
            }
        })
    });
    cx.update_global(|runtime: &mut Runtime, _| runtime.tick = task);
}

fn tick(cx: &mut App) {
    if !cx.has_global::<Runtime>() {
        return;
    }
    let ended = cx.update_global(|runtime: &mut Runtime, _| {
        let length = runtime.timer.total();
        let ended = runtime.timer.tick(Instant::now(), &runtime.settings);
        if ended == Some(Phase::Focus) {
            runtime.today = runtime.today.with(widgets::today().ordinal(), length);
            runtime.today.store();
        }
        runtime.jumps += u32::from(ended.is_some());
        ended.map(|phase| (phase, runtime.settings.end_sound, runtime.settings.end_notice))
    });
    match ended {
        Some((phase, sound, notice)) => {
            native::play(sound);
            if notice {
                announce(phase, cx);
            }
            changed(cx);
        }
        None => signal(cx),
    }
}

/// A Windows notification that `ended` is over and what comes now. Silent: the end sound is a
/// setting of its own.
fn announce(ended: Phase, cx: &App) {
    let now = snapshot(cx);
    let title = t(cx, if ended == Phase::Focus { "widgets.focus.toast.focus" } else { "widgets.focus.toast.break" });
    if let Err(e) = toast::show_silent(&title, &super::card::phase_line(now.phase, &now.settings, cx)) {
        eprintln!("notification not shown: {e}");
    }
}

/// The timer or the settings changed: keep the session, update what goes quiet, then redraw.
fn changed(cx: &mut App) {
    cx.update_global(|runtime: &mut Runtime, _| {
        let focusing = runtime.timer.focusing();
        let quiet = Quiet { focusing, hide_discord_previews: focusing && runtime.settings.hide_discord_previews };
        focus::set_quiet(quiet);
        saved::store(Session::of(&runtime.timer, Instant::now(), saved::unix_ms()).as_ref());
        if !runtime.settings.lower_music {
            // Dropping it restores whatever it lowered.
            runtime.ducker = None;
        } else if focusing {
            runtime.ducker.get_or_insert_with(Ducker::start).set(true);
        } else if let Some(ducker) = &runtime.ducker {
            ducker.set(false);
        }
    });
    signal(cx);
}

fn signal(cx: &mut App) {
    cx.global::<Inputs>().send(Input::Focus);
}
