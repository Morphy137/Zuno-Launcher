//! The dock side of Game reminders: the well's content and the preview that opens under it while
//! the pointer is on either. The look lives in `widgets::kinds::game_reminders::dock`.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use zuno_core::{config::PreviewMode, tokens::Motion, widgets::WidgetKind};
use zuno_shell::gpui::{
    App, Bounds, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Point,
    Styled as _, Window, div, point, px, size,
};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
    theme::hsla,
};

use super::{
    Control, Dock, Mode,
    flyout::{self, Card, Kind},
    motion::{self, MotionExt as _},
};
use crate::{
    hub::ui::NavTargets,
    widgets::kinds::game_reminders::{
        self as games,
        dock::{WellKey, WellSnapshot},
    },
};

pub(super) const TIMER_GAMES: usize = 17;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = super::tokens::LEAVE_GRACE_MS;

pub(super) struct State {
    pub open: bool,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
    current_key: Option<WellKey>,
    current_snapshot: Option<WellSnapshot>,
    outgoing: Option<WellSnapshot>,
    progress: motion::Value,
    /// How far the complete button of the current item has filled.
    checked: motion::Value,
}

impl Default for State {
    fn default() -> Self {
        Self {
            open: false,
            area: None,
            current_key: None,
            current_snapshot: None,
            outgoing: None,
            progress: motion::Value::new(1.0),
            checked: motion::Value::new(0.0),
        }
    }
}

impl State {
    pub(super) fn reset_transition(&mut self) {
        self.current_key = None;
        self.current_snapshot = None;
        self.outgoing = None;
        self.progress.set(1.0);
    }

    pub(super) fn transition_running(&self, now: Instant) -> bool {
        self.outgoing.is_some() && self.progress.running(now) || self.checked.running(now)
    }

    /// Fills or empties the complete button when the item in the well is completed or reopened; a
    /// new item starts as it is.
    fn sync_check(&mut self, key: &WellKey, done: bool, motion: &Motion, now: Instant) -> f32 {
        let target = f32::from(u8::from(done));
        let duration = motion.duration_fast();
        if self.current_key.as_ref() != Some(key) || duration.is_zero() {
            self.checked.set(target);
        } else {
            self.checked.go(target, motion::Curve::new(Duration::ZERO, duration, motion.spring), now);
        }
        self.checked.at(now)
    }

    /// Updates transition tracking for the well's current item, returning `(outgoing, progress)`
    /// only while a swap transition is actively running.
    fn sync_well(
        &mut self,
        expanded: bool,
        key: WellKey,
        snapshot: WellSnapshot,
        motion: &Motion,
        now: Instant,
    ) -> Option<(&WellSnapshot, f32)> {
        if !expanded {
            self.reset_transition();
            return None;
        }
        match &self.current_key {
            None => {
                self.current_key = Some(key);
                self.current_snapshot = Some(snapshot);
                self.outgoing = None;
                self.progress.set(1.0);
            }
            Some(prev) if *prev == key => {
                self.current_snapshot = Some(snapshot);
                if !self.progress.running(now) {
                    self.outgoing = None;
                }
            }
            Some(_) => {
                let duration = motion.duration_normal();
                self.current_key = Some(key);
                if duration.is_zero() {
                    self.current_snapshot = Some(snapshot);
                    self.outgoing = None;
                    self.progress.set(1.0);
                } else {
                    self.outgoing = self.current_snapshot.replace(snapshot);
                    self.progress.set(0.0);
                    self.progress.go(1.0, motion::Curve::new(Duration::ZERO, duration, motion.enter), now);
                }
            }
        }
        if self.outgoing.is_some() && self.progress.running(now) {
            let p = self.progress.at(now);
            self.outgoing.as_ref().map(|prev| (prev, p))
        } else {
            self.outgoing = None;
            None
        }
    }
}

pub(super) fn owns(control: Control) -> bool {
    matches!(control, Control::Games | Control::GamesDone)
}

/// The well's width in unscaled px, for the row layout: fixed, whatever reminder it shows.
pub(super) fn width(dock: &zuno_core::dock::view::DockView) -> Option<f32> {
    dock.games.as_ref().map(|_| games::dock::WIDTH)
}

impl Dock {
    /// The well's content and its complete button (`x, y, w, h` from the well, unscaled).
    pub(super) fn games_well(&mut self, theme: &Theme, now: Instant, cx: &mut App) -> Option<games::dock::Well> {
        let Some(data) = self.view.games.as_ref().or(self.parting.games.as_ref()) else {
            self.games.reset_transition();
            return None;
        };
        let hovered = self.games.open || self.pointer_on.is_some_and(owns);
        let check_hot = self.pointer_on == Some(Control::GamesDone);
        let well = games::dock::inspect(data, hovered, cx);
        let expanded = self.mode == Mode::Expanded;
        let checked = self.games.sync_check(&well.key, well.snapshot.done, &theme.tokens().motion, now);
        let outgoing = self.games.sync_well(expanded, well.key, well.snapshot.clone(), &theme.tokens().motion, now);
        let content = games::dock::render_well(theme, &well.snapshot, outgoing, check_hot, checked);
        Some(games::dock::Well { content, check: well.check, label: well.label })
    }

    pub(super) fn open_games(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_GAMES);
        if !self.games.open {
            self.games.open = true;
            cx.notify();
        }
    }

    /// The pointer left the well: the preview waits a moment for it.
    pub(super) fn leave_games(&mut self) {
        if self.games.open {
            self.notch.set_timer(TIMER_GAMES, GRACE_MS);
        }
    }

    pub(super) fn close_games(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_GAMES);
        self.games.area = None;
        if std::mem::replace(&mut self.games.open, false) {
            cx.notify();
        }
    }

    pub(super) fn games_pointer(&mut self, at: Point<Pixels>) {
        if self.games.area.is_some_and(|area| area.contains(&at)) {
            self.notch.kill_timer(TIMER_GAMES);
        }
    }

    pub(super) fn games_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview_mode(cx) == PreviewMode::Click {
            return;
        }
        let at = self.on_screen(window.mouse_position());
        let on_it = window.is_window_hovered() && self.games.area.is_some_and(|area| area.contains(&at));
        if on_it {
            self.notch.set_timer(TIMER_GAMES, GRACE_MS);
        } else {
            self.close_games(cx);
        }
    }

    pub(super) fn games_done(&mut self, cx: &mut Context<Self>) {
        let Some(data) = self.view.games.as_ref() else { return };
        let now = games::Now::of(data, "dock", true, cx);
        if let Some(entry) = now.current() {
            let (game, reminder) = (entry.game.id.clone(), entry.reminder.id.clone());
            games::toggle_complete(cx, &game, &reminder);
        }
    }

    /// The preview under the well centred on `anchor_x`, and the window region it needs.
    pub(super) fn render_games(
        &mut self,
        anchor_x: f32,
        bottom: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::Games) {
            return None;
        }
        let nav = cx.default_global::<NavTargets>().0.len();
        let data = self.view.games.as_ref()?;
        let view = cx.entity().downgrade();
        let on_menu: crate::widgets::TargetMenuAction = Rc::new(move |_, target, _, cx| {
            let _ = view.update(cx, |dock, cx| dock.open_well_menu(WidgetKind::GameReminders, target, anchor_x, cx));
        });
        let body = games::dock::preview(theme, data, &on_menu, window, cx);
        cx.default_global::<NavTargets>().0.truncate(nav);
        let body = body?;
        let c = &theme.tokens().colors;
        let z = theme.tokens().ui_scale;
        let width = games::dock::PREVIEW_W * z;
        let at = flyout::slot(anchor_x, width, bottom, self.screen_width(window), z);
        let state = bounds_state(&"games-preview".into(), window, cx);
        let height = state.read(cx).map(|b| b.size.height);
        if height.is_none() {
            window.request_animation_frame();
        }
        let height = height.unwrap_or_else(|| theme.px(super::tokens::FALLBACK_PREVIEW_H));
        let card = div()
            .w(px(width))
            .p(theme.px(zuno_core::tokens::sizes::preview::PAD))
            .font_family(theme.font_family())
            .text_color(hsla(c.text_primary))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_well_menu(WidgetKind::GameReminders, None, anchor_x, cx);
                }),
            )
            .child(body);
        let bounds = Bounds::new(at, size(px(width), height));
        self.games.area = Some(Bounds::new(point(at.x, px(bottom)), size(px(width), bounds.bottom() - px(bottom))));
        Some(Card::new(measured(card, &state).into_any_element(), bounds, theme))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::kinds::game_reminders::dock::WellIcon;
    use zuno_core::tokens::CubicBezier;

    fn motion(normal_ms: u64) -> Motion {
        Motion {
            faster: Duration::from_millis(normal_ms / 2),
            fast: Duration::from_millis(normal_ms),
            normal: Duration::from_millis(normal_ms),
            slow: Duration::from_millis(normal_ms),
            enter: CubicBezier::new(0.22, 0.9, 0.32, 1.0),
            exit: CubicBezier::new(0.55, 0.0, 0.8, 0.4),
            standard: CubicBezier::new(0.33, 0.0, 0.67, 1.0),
            spring: CubicBezier::new(0.22, 1.15, 0.36, 1.0),
            bounce: CubicBezier::new(0.22, 1.22, 0.36, 1.0),
            enabled: normal_ms > 0,
        }
    }

    fn snap(top: &str, bottom: &str) -> WellSnapshot {
        WellSnapshot {
            icon: WellIcon::Initials("G".into()),
            top: top.to_string().into(),
            bottom: bottom.to_string().into(),
            done: false,
            energy: false,
            has_check: true,
        }
    }

    #[test]
    fn transition_lifecycle_starts_on_key_change_and_clears_when_settled() {
        let mut state = State::default();
        let m = motion(280);
        let t0 = Instant::now();
        let k1 = WellKey::Reminder("g1".into(), "r1".into());
        let k2 = WellKey::Reminder("g1".into(), "r2".into());

        // Initial reveal records the current item without animating.
        assert!(state.sync_well(true, k1.clone(), snap("Resin", "120/200"), &m, t0).is_none());
        assert!(!state.transition_running(t0));

        // Value update with the same key does not animate.
        let t1 = t0 + Duration::from_millis(50);
        assert!(state.sync_well(true, k1.clone(), snap("Resin", "121/200"), &m, t1).is_none());
        assert!(!state.transition_running(t1));

        // Swapping to a new reminder captures the latest snapshot as outgoing and runs.
        let t2 = t1 + Duration::from_millis(50);
        let (out, p0) = state.sync_well(true, k2.clone(), snap("Dailies", "3h 10m"), &m, t2).unwrap();
        assert_eq!(out.top.as_ref(), "Resin");
        assert_eq!(out.bottom.as_ref(), "121/200");
        assert_eq!(p0, 0.0);
        assert!(state.transition_running(t2));

        // Mid-transition keeps outgoing alive and advances progress.
        let mid = t2 + Duration::from_millis(140);
        let (_, p_mid) = state.sync_well(true, k2.clone(), snap("Dailies", "3h 10m"), &m, mid).unwrap();
        assert!(p_mid > 0.0 && p_mid < 1.0);
        assert!(state.transition_running(mid));

        // Once duration elapses, outgoing is dropped and no more frames are requested.
        let end = t2 + Duration::from_millis(280);
        assert!(state.sync_well(true, k2, snap("Dailies", "3h 10m"), &m, end).is_none());
        assert!(!state.transition_running(end));
        assert!(state.outgoing.is_none());
    }

    #[test]
    fn motion_off_completes_swap_immediately() {
        let mut state = State::default();
        let m = motion(0);
        let now = Instant::now();
        let k1 = WellKey::Reminder("g1".into(), "r1".into());
        let k2 = WellKey::Resting("g1".into());

        assert!(state.sync_well(true, k1, snap("Resin", "160/160"), &m, now).is_none());
        assert!(state.sync_well(true, k2, snap("Game", "All done"), &m, now).is_none());
        assert!(!state.transition_running(now));
        assert!(state.outgoing.is_none());
    }

    #[test]
    fn collapse_resets_state_so_next_reveal_never_animates_stale_swap() {
        let mut state = State::default();
        let m = motion(280);
        let t0 = Instant::now();
        let k1 = WellKey::Reminder("g1".into(), "r1".into());
        let k2 = WellKey::Reminder("g2".into(), "r9".into());

        assert!(state.sync_well(true, k1, snap("Resin", "120/200"), &m, t0).is_none());
        // Collapse clears current key and any outgoing layer.
        assert!(state.sync_well(false, k2.clone(), snap("Stamina", "200/240"), &m, t0).is_none());
        assert!(!state.transition_running(t0));
        assert!(state.current_key.is_none());

        // Subsequent reveal with a different key does not trigger a stale transition.
        let t1 = t0 + Duration::from_secs(10);
        assert!(state.sync_well(true, k2, snap("Stamina", "200/240"), &m, t1).is_none());
        assert!(!state.transition_running(t1));
    }
}
