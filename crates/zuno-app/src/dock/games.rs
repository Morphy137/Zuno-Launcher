//! The dock side of Game reminders: the well's content and the preview that opens under it while
//! the pointer is on either. The look lives in `widgets::kinds::game_reminders::dock`.

use zuno_shell::gpui::{
    App, Bounds, Context, IntoElement, ParentElement as _, Pixels, Point, Styled as _, Window, div, point, px, size,
};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
    theme::hsla,
};

use super::{
    Control, Dock, Mode,
    flyout::{self, Card, Kind},
    view::text_width,
};
use crate::{hub::ui::NavTargets, widgets::kinds::game_reminders as games};

pub(super) const TIMER_GAMES: usize = 17;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = 250;

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

pub(super) fn owns(control: Control) -> bool {
    matches!(control, Control::Games | Control::GamesDone)
}

/// The well's width in unscaled px, for the row layout.
pub(super) fn width(dock: &zuno_core::dock::view::DockView, window: &Window, cx: &App) -> Option<f32> {
    let data = dock.games.as_ref()?;
    let measure = |text: &str, size: f32, semibold: bool| text_width(text, size, semibold, window, cx);
    Some(games::dock::width(data, &measure, cx))
}

impl Dock {
    /// The well's content and its complete button (`x, y, w, h` from the well, unscaled).
    pub(super) fn games_well(&mut self, theme: &Theme, window: &mut Window, cx: &mut App) -> Option<games::dock::Well> {
        let data = self.view.games.as_ref()?;
        let measure = |text: &str, size: f32, semibold: bool| text_width(text, size, semibold, window, cx);
        // `width` measures through the window and the text system only.
        let measured: Vec<_> = games::dock::measurements(data, cx)
            .into_iter()
            .map(|(text, size, semibold)| (measure(&text, size, semibold), text, size))
            .collect();
        let lookup = |text: &str, size: f32, _: bool| {
            measured.iter().find(|(_, t, s)| t == text && *s == size).map_or(0.0, |(w, ..)| *w)
        };
        let hovered = self.games.open;
        let check_hot = self.pointer_on == Some(Control::GamesDone);
        Some(games::dock::well(theme, data, hovered, check_hot, &lookup, cx))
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
        if std::mem::take(&mut self.games).open {
            cx.notify();
        }
    }

    pub(super) fn games_pointer(&mut self, at: Point<Pixels>) {
        if self.games.area.is_some_and(|area| area.contains(&at)) {
            self.notch.kill_timer(TIMER_GAMES);
        }
    }

    pub(super) fn games_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
        if !self.flyouts.shows(Kind::Games) || self.mode != Mode::Expanded {
            return None;
        }
        let nav = cx.default_global::<NavTargets>().0.len();
        let data = self.view.games.as_ref()?;
        let body = games::dock::preview(theme, data, window, cx);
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
        let height = height.unwrap_or_else(|| theme.px(220.0));
        let card = div()
            .w(px(width))
            .p(theme.px(12.0))
            .font_family(theme.font_family())
            .text_color(hsla(c.text_primary))
            .child(body);
        let bounds = Bounds::new(at, size(px(width), height));
        self.games.area = Some(Bounds::new(point(at.x, px(bottom)), size(px(width), bounds.bottom() - px(bottom))));
        Some(Card::new(measured(card, &state).into_any_element(), bounds, hsla(c.card_solid), theme))
    }
}
