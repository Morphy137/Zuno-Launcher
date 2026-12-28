//! Motion from the theme's tokens: durations and cubic-bezier easings (enter, exit, standard,
//! spring, bounce). With motion off every duration is zero, so values jump to their target.
//!
//! [`animate`] is the one primitive components use: a value per element id that eases towards
//! its target and requests frames only while it moves, so idle windows stay at zero CPU.

use std::time::{Duration, Instant};

use zuno_core::tokens::{CubicBezier, DurationToken, EasingToken, Motion};
use zuno_shell::gpui::{App, ElementId, EntityId, Global, Window};

use crate::theme::Theme;

/// A duration and an easing curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub duration: Duration,
    pub easing: CubicBezier,
}

impl Transition {
    pub const INSTANT: Self = Self { duration: Duration::ZERO, easing: CubicBezier::LINEAR };

    /// Zero-length when motion is off.
    pub fn of(motion: &Motion, duration: DurationToken, easing: EasingToken) -> Self {
        Self { duration: motion.duration(duration), easing: motion.easing(easing) }
    }

    /// The theme's `duration` with `easing`.
    pub fn token(cx: &App, duration: DurationToken, easing: EasingToken) -> Self {
        Self::of(&Theme::of(cx).tokens().motion, duration, easing)
    }

    /// Something appearing: fast, enter curve.
    pub fn enter(cx: &App) -> Self {
        Self::token(cx, DurationToken::Fast, EasingToken::Enter)
    }

    /// Something leaving: faster, exit curve.
    pub fn exit(cx: &App) -> Self {
        Self::token(cx, DurationToken::Faster, EasingToken::Exit)
    }

    /// Hover and colour changes: faster, standard curve.
    pub fn hover(cx: &App) -> Self {
        Self::token(cx, DurationToken::Faster, EasingToken::Standard)
    }

    /// Movement that may overshoot a little (knobs, chevrons): fast, spring curve.
    pub fn spring(cx: &App) -> Self {
        Self::token(cx, DurationToken::Fast, EasingToken::Spring)
    }

    /// Data moving to a new value (bars, rings, figures, rows changing place): normal, enter curve.
    pub fn data(cx: &App) -> Self {
        Self::token(cx, DurationToken::Normal, EasingToken::Enter)
    }

    /// Expanding panels (sections): normal, bounce curve.
    pub fn bounce(cx: &App) -> Self {
        Self::token(cx, DurationToken::Normal, EasingToken::Bounce)
    }

    /// Eased progress after `elapsed` (overshoot curves go past 1 before settling at 1).
    pub fn progress(&self, elapsed: Duration) -> f32 {
        if self.duration.is_zero() || elapsed >= self.duration {
            return 1.0;
        }
        self.easing.ease(elapsed.as_secs_f32() / self.duration.as_secs_f32())
    }
}

/// A value moving from `from` to `to` over `transition`, started at `start`.
#[derive(Clone, Copy, Debug)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start: Instant,
    pub transition: Transition,
}

impl Tween {
    /// At rest at `value`.
    pub fn settled(value: f32) -> Self {
        Self { from: value, to: value, start: Instant::now(), transition: Transition::INSTANT }
    }

    pub fn value_at(&self, now: Instant) -> f32 {
        let t = self.transition.progress(now.saturating_duration_since(self.start));
        lerp(self.from, self.to, t)
    }

    pub fn is_running(&self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.start) < self.transition.duration
    }

    /// The place it goes to moved to `target`, and everything with it: nothing starts over.
    pub fn shift(&mut self, target: f32) {
        self.from += target - self.to;
        self.to = target;
    }

    /// Heads for `target` from wherever it is now, so an interrupted move never jumps.
    pub fn retarget(&mut self, target: f32, transition: Transition, now: Instant) {
        if target == self.to && (!transition.duration.is_zero() || self.transition.duration.is_zero()) {
            return;
        }
        self.from = self.value_at(now);
        self.to = target;
        self.start = now;
        self.transition = transition;
    }
}

pub fn lerp(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// The current value of an eased number keyed by `id`, heading for `target`. A change of target
/// starts a transition from the current value; a frame is requested only while it runs. The first
/// render starts at `initial` (pass `target` to start at rest).
pub fn animate_from(
    id: impl Into<ElementId>,
    initial: f32,
    target: f32,
    transition: Transition,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let state = window.use_keyed_state(id.into(), cx, |_, _| Tween::settled(initial));
    let now = Instant::now();
    let (value, running) = state.update(cx, |tween, _| {
        tween.retarget(target, transition, now);
        (tween.value_at(now), tween.is_running(now))
    });
    if running {
        frame(window, cx);
    }
    value
}

/// [`animate_from`] starting at rest on `target`.
pub fn animate(
    id: impl Into<ElementId>,
    target: f32,
    transition: Transition,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    animate_from(id, target, target, transition, window, cx)
}

/// What to draw while one thing replaces another ([`swap`]).
#[derive(Clone, Debug)]
pub struct Swap<T> {
    pub value: T,
    /// 0 when gone, 1 at rest.
    pub opacity: f32,
    /// The value drawn is the old one, on its way out.
    pub leaving: bool,
}

struct SwapState<K, T> {
    key: K,
    value: T,
    opacity: Tween,
}

impl<K: PartialEq, T: Clone> SwapState<K, T> {
    fn step(&mut self, key: K, value: T, out: Transition, into: Transition, now: Instant) -> Swap<T> {
        if key == self.key {
            self.value = value;
            self.opacity.retarget(1.0, into, now);
            return Swap { value: self.value.clone(), opacity: self.opacity.value_at(now), leaving: false };
        }
        self.opacity.retarget(0.0, out, now);
        if self.opacity.is_running(now) {
            return Swap { value: self.value.clone(), opacity: self.opacity.value_at(now), leaving: true };
        }
        self.key = key;
        self.value = value.clone();
        self.opacity = Tween::settled(0.0);
        self.opacity.retarget(1.0, into, now);
        Swap { value, opacity: self.opacity.value_at(now), leaving: false }
    }
}

/// Replaces what `id` shows without a hard cut: when `key` changes, the old value fades out and
/// the new one fades in. A new `value` under the same key shows at once. Draw the returned value
/// at the returned opacity (and, for a slide, offset it by `1 - opacity`).
pub fn swap<K: PartialEq + 'static, T: Clone + 'static>(
    id: impl Into<ElementId>,
    key: K,
    value: T,
    window: &mut Window,
    cx: &mut App,
) -> Swap<T> {
    let (out, into) = (Transition::exit(cx), Transition::enter(cx));
    // The initial state needs the key and the value, which the step below needs as well.
    let mut given = Some((key, value));
    let state = window.use_keyed_state(id.into(), cx, |_, _| None::<SwapState<K, T>>);
    let now = Instant::now();
    let (drawn, running) = state.update(cx, |state, _| {
        let (key, value) = given.take().expect("used once");
        match state {
            Some(state) => {
                let drawn = state.step(key, value, out, into, now);
                (drawn, state.opacity.is_running(now))
            }
            None => {
                let drawn = Swap { value: value.clone(), opacity: 1.0, leaving: false };
                *state = Some(SwapState { key, value, opacity: Tween::settled(1.0) });
                (drawn, false)
            }
        }
    });
    if running {
        frame(window, cx);
    }
    drawn
}

/// One entry of a list whose entries come, go and change place ([`rows`]).
#[derive(Clone, Debug)]
pub struct Row<T> {
    pub item: T,
    /// Eased position in the list, in rows: draw it at `place * row_height` from the top.
    pub place: f32,
    /// 0 when gone, 1 at rest.
    pub opacity: f32,
    /// No longer in the list: it fades out where it was and takes no input.
    pub leaving: bool,
}

struct Kept<K, T> {
    key: K,
    item: T,
    place: Tween,
    opacity: Tween,
    leaving: bool,
}

struct Rows<K, T>(Vec<Kept<K, T>>);

impl<K: PartialEq, T: Clone> Rows<K, T> {
    fn step(
        &mut self,
        items: Vec<(K, T)>,
        moves: Transition,
        out: Transition,
        into: Transition,
        now: Instant,
    ) -> (Vec<Row<T>>, bool) {
        for kept in &mut self.0 {
            kept.leaving = true;
        }
        for (index, (key, item)) in items.into_iter().enumerate() {
            let index = index as f32;
            match self.0.iter_mut().find(|k| k.key == key) {
                Some(kept) => {
                    kept.item = item;
                    kept.leaving = false;
                    kept.place.retarget(index, moves, now);
                    kept.opacity.retarget(1.0, into, now);
                }
                None => {
                    let mut opacity = Tween::settled(0.0);
                    opacity.retarget(1.0, into, now);
                    self.0.push(Kept { key, item, place: Tween::settled(index), opacity, leaving: false });
                }
            }
        }
        for kept in self.0.iter_mut().filter(|k| k.leaving) {
            kept.opacity.retarget(0.0, out, now);
        }
        self.0.retain(|k| !k.leaving || k.opacity.is_running(now));
        let running = self.0.iter().any(|k| k.place.is_running(now) || k.opacity.is_running(now));
        let mut rows: Vec<Row<T>> = self
            .0
            .iter()
            .map(|k| Row {
                item: k.item.clone(),
                place: k.place.value_at(now),
                opacity: k.opacity.value_at(now),
                leaving: k.leaving,
            })
            .collect();
        // Leaving rows first, so they are drawn under the ones that take their place.
        rows.sort_by(|a, b| b.leaving.cmp(&a.leaving).then(a.place.total_cmp(&b.place)));
        (rows, running)
    }
}

/// A list of equal rows whose entries fade in and out and slide to their new place, keyed by
/// `K`. The first render is at rest. Draw each row absolutely at `place * row_height` in a box
/// whose height does not depend on the entries.
pub fn rows<K: PartialEq + 'static, T: Clone + 'static>(
    id: impl Into<ElementId>,
    items: Vec<(K, T)>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<Row<T>> {
    let (moves, out, into) = (Transition::data(cx), Transition::exit(cx), Transition::enter(cx));
    let state = window.use_keyed_state(id.into(), cx, |_, _| None::<Rows<K, T>>);
    let now = Instant::now();
    let (rows, running) = state.update(cx, |state, _| {
        let first = state.is_none();
        let into = if first { Transition::INSTANT } else { into };
        state.get_or_insert_with(|| Rows(Vec::new())).step(items, moves, out, into, now)
    });
    if running {
        frame(window, cx);
    }
    rows
}

/// Nobody is following what draws now: its transitions run at about [`CALM_FRAME`].
struct Calm(bool);

impl Global for Calm {}

/// The least time between two frames of a calm transition: 30 to 45 a second whatever the screen
/// can do, enough for the short fades of readings and rotations.
const CALM_FRAME: Duration = Duration::from_millis(22);

/// Whether what draws from now on may skip frames of a fast screen, as nobody is touching it.
pub fn set_calm(calm: bool, cx: &mut App) {
    cx.set_global(Calm(calm));
}

/// Draws the current view again, for a transition that is still running.
pub fn frame(window: &Window, cx: &App) {
    if cx.try_global::<Calm>().is_some_and(|calm| calm.0) {
        wait_frame(window, window.current_view(), Instant::now());
    } else {
        window.request_animation_frame();
    }
}

fn wait_frame(window: &Window, view: EntityId, drawn: Instant) {
    window.on_next_frame(move |window, cx| {
        if drawn.elapsed() >= CALM_FRAME {
            cx.notify(view);
        } else {
            wait_frame(window, view, drawn);
        }
    });
}

/// Child id `name` under `id`, for the several pieces of state one component keeps.
pub fn child_id(id: &ElementId, name: &'static str) -> ElementId {
    ElementId::NamedChild(std::sync::Arc::new(id.clone()), name.into())
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        config::{Appearance, MotionPref},
        theme::Theme as Palette,
        tokens::ResolvedTheme,
    };

    use super::*;

    fn motion(pref: MotionPref) -> Motion {
        let prefs = Appearance { motion: pref, ..Appearance::default() };
        ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true).motion
    }

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn progress_follows_the_curve_and_ends_at_one() {
        let t = Transition::of(&motion(MotionPref::Full), DurationToken::Fast, EasingToken::Enter);
        assert_eq!(t.duration, MS(190));
        assert_eq!(t.progress(Duration::ZERO), 0.0);
        // The enter curve is front-loaded: well past half way at a quarter of the time.
        assert!(t.progress(MS(48)) > 0.5);
        assert_eq!(t.progress(MS(190)), 1.0);
        assert_eq!(t.progress(MS(5000)), 1.0);
        let mut last = 0.0;
        for ms in (0..=190).step_by(10) {
            let p = t.progress(MS(ms));
            assert!(p >= last, "monotonic at {ms} ms");
            last = p;
        }
    }

    #[test]
    fn spring_overshoots_then_settles() {
        let t = Transition::of(&motion(MotionPref::Full), DurationToken::Fast, EasingToken::Spring);
        let peak = (0..190).map(|ms| t.progress(MS(ms))).fold(0.0f32, f32::max);
        assert!(peak > 1.0, "spring overshoots ({peak})");
        assert_eq!(t.progress(t.duration), 1.0);
    }

    #[test]
    fn motion_off_is_instant() {
        let m = motion(MotionPref::Off);
        for token in [DurationToken::Faster, DurationToken::Fast, DurationToken::Normal, DurationToken::Slow] {
            let t = Transition::of(&m, token, EasingToken::Enter);
            assert_eq!(t.duration, Duration::ZERO);
            assert_eq!(t.progress(Duration::ZERO), 1.0);
        }
        let mut tween = Tween::settled(0.0);
        let now = Instant::now();
        tween.retarget(1.0, Transition::of(&m, DurationToken::Slow, EasingToken::Enter), now);
        assert_eq!(tween.value_at(now), 1.0);
        assert!(!tween.is_running(now));
    }

    #[test]
    fn disabling_motion_settles_an_active_tween_with_the_same_target() {
        let start = Instant::now();
        let mut tween = Tween::settled(0.0);
        let full = Transition::of(&motion(MotionPref::Full), DurationToken::Slow, EasingToken::Enter);
        tween.retarget(1.0, full, start);
        let now = start + MS(20);
        assert!(tween.is_running(now));

        let off = Transition::of(&motion(MotionPref::Off), DurationToken::Slow, EasingToken::Enter);
        tween.retarget(1.0, off, now);
        assert_eq!(tween.value_at(now), 1.0);
        assert!(!tween.is_running(now));
    }

    #[test]
    fn reduced_motion_shortens_and_drops_overshoot() {
        for easing in [EasingToken::Spring, EasingToken::Bounce] {
            let full = Transition::of(&motion(MotionPref::Full), DurationToken::Normal, easing);
            let reduced = Transition::of(&motion(MotionPref::Reduced), DurationToken::Normal, easing);
            assert!(reduced.duration < full.duration);
            let peak = (0..300).map(|ms| reduced.progress(MS(ms))).fold(0.0f32, f32::max);
            assert!(peak <= 1.0 + 1e-4, "{easing:?} overshot under reduced motion ({peak})");
        }
    }

    #[test]
    fn retarget_continues_from_the_current_value() {
        let t = Transition { duration: MS(100), easing: CubicBezier::LINEAR };
        let start = Instant::now();
        let mut tween = Tween::settled(0.0);
        tween.retarget(1.0, t, start);
        assert!(tween.is_running(start + MS(50)));
        assert!((tween.value_at(start + MS(50)) - 0.5).abs() < 1e-3);
        // Reversed half way: it heads back from 0.5, not from 1.
        tween.retarget(0.0, t, start + MS(50));
        assert!((tween.value_at(start + MS(50)) - 0.5).abs() < 1e-3);
        assert!((tween.value_at(start + MS(100)) - 0.25).abs() < 1e-3);
        assert_eq!(tween.value_at(start + MS(150)), 0.0);
        assert!(!tween.is_running(start + MS(150)));
        // Same target: nothing restarts.
        let before = tween.start;
        tween.retarget(0.0, t, start + MS(400));
        assert_eq!(tween.start, before);
    }

    #[test]
    fn swapping_shows_the_old_value_until_it_is_gone() {
        let t = Transition { duration: MS(100), easing: CubicBezier::LINEAR };
        let start = Instant::now();
        let mut state = SwapState { key: 1, value: "one", opacity: Tween::settled(1.0) };
        let mut at = |key, value, ms| state.step(key, value, t, t, start + MS(ms));
        // The same key: a new value shows at once.
        let live = at(1, "uno", 0);
        assert_eq!((live.value, live.opacity, live.leaving), ("uno", 1.0, false));
        assert!(at(2, "two", 0).leaving);
        let half = at(2, "two", 50);
        assert!(half.value == "uno" && half.leaving && (half.opacity - 0.5).abs() < 1e-3);
        // Back before it left: it returns from where it was.
        let back = at(1, "uno", 50);
        assert!(!back.leaving && (back.opacity - 0.5).abs() < 1e-3);
        assert_eq!(at(1, "uno", 150).opacity, 1.0);
        at(2, "two", 200);
        let new = at(2, "two", 300);
        assert!(new.value == "two" && !new.leaving && new.opacity == 0.0);
        assert_eq!(at(2, "two", 400).opacity, 1.0);
        // Motion off: the new value at once.
        let instant = state.step(3, "three", Transition::INSTANT, Transition::INSTANT, start + MS(500));
        assert_eq!((instant.value, instant.opacity), ("three", 1.0));
    }

    #[test]
    fn rows_fade_and_slide_to_their_place() {
        let t = Transition { duration: MS(100), easing: CubicBezier::LINEAR };
        let start = Instant::now();
        let list = |keys: &[u32]| keys.iter().map(|&k| (k, k)).collect::<Vec<_>>();
        let mut rows = Rows(Vec::new());
        let (first, running) = rows.step(list(&[1, 2, 3]), t, t, Transition::INSTANT, start);
        assert!(!running && first.iter().all(|r| r.opacity == 1.0 && !r.leaving));
        // 1 goes, 4 comes first: 2 and 3 keep their places meanwhile.
        rows.step(list(&[4, 2, 3]), t, t, t, start);
        let (mid, running) = rows.step(list(&[4, 2, 3]), t, t, t, start + MS(50));
        assert!(running && mid.len() == 4 && mid[0].leaving && mid[0].item == 1);
        assert!((mid.iter().find(|r| r.item == 4).unwrap().opacity - 0.5).abs() < 1e-3);
        let (rest, running) = rows.step(list(&[4, 2, 3]), t, t, t, start + MS(100));
        assert!(!running && rest.iter().map(|r| r.item).eq([4, 2, 3]));
        // Changing places slides.
        rows.step(list(&[3, 4, 2]), t, t, t, start + MS(200));
        let (slide, _) = rows.step(list(&[3, 4, 2]), t, t, t, start + MS(250));
        assert!((slide.iter().find(|r| r.item == 3).unwrap().place - 1.0).abs() < 1e-3);
        // Motion off: straight to the new list.
        let i = Transition::INSTANT;
        let (off, running) = rows.step(list(&[2]), i, i, i, start + MS(400));
        assert!(!running && off.len() == 1 && off[0].place == 0.0);
    }

    #[test]
    fn lerp_and_child_ids() {
        assert_eq!(lerp(10.0, 20.0, 0.25), 12.5);
        assert_eq!(lerp(0.0, 1.0, 1.2), 1.2);
        let id: ElementId = "tile".into();
        assert_ne!(child_id(&id, "hover"), child_id(&id, "press"));
        assert_eq!(child_id(&id, "hover"), child_id(&id, "hover"));
    }
}
