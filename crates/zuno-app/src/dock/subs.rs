//! The dock side of Subscriptions: the well's content and the calendar that opens under it while
//! the pointer is on either. The look lives in `widgets::kinds::subscriptions::dock`.

use std::rc::Rc;

use zuno_core::{config::PreviewMode, dock::view::DockView};
use zuno_shell::gpui::{
    App, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, Window, div, point, px,
    size,
};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
    theme::hsla,
};

use super::{
    Dock,
    flyout::{self, Card, Kind},
};
use crate::widgets::kinds::subscriptions::dock as calendar;

pub(super) const TIMER_SUBS: usize = 21;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = super::tokens::LEAVE_GRACE_MS;

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    /// The calendar day under the pointer.
    day: Option<u32>,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

/// The well's width in unscaled px, for the row layout: the same whatever the next charge says.
pub(super) fn width(dock: &DockView) -> Option<f32> {
    dock.subscriptions.as_ref().map(|data| calendar::width(data))
}

impl Dock {
    /// The well's content.
    pub(super) fn subs_well(&mut self, theme: &Theme, window: &mut Window, cx: &mut App) -> Option<calendar::Well> {
        let data = self.view.subscriptions.as_deref().or(self.parting.subscriptions.as_deref())?;
        Some(calendar::well(theme, data, window, cx))
    }

    pub(super) fn open_subs(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_SUBS);
        if !self.subs.open {
            self.subs.open = true;
            cx.notify();
        }
    }

    /// The pointer left the well: the preview waits a moment for it.
    pub(super) fn leave_subs(&mut self) {
        if self.subs.open {
            self.notch.set_timer(TIMER_SUBS, GRACE_MS);
        }
    }

    pub(super) fn close_subs(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_SUBS);
        if std::mem::take(&mut self.subs).open {
            cx.notify();
        }
    }

    pub(super) fn subs_pointer(&mut self, at: Point<Pixels>) {
        if self.subs.area.is_some_and(|area| area.contains(&at)) {
            self.notch.kill_timer(TIMER_SUBS);
        }
    }

    pub(super) fn subs_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview_mode(cx) == PreviewMode::Click {
            return;
        }
        let at = self.on_screen(window.mouse_position());
        let on_it = window.is_window_hovered() && self.subs.area.is_some_and(|area| area.contains(&at));
        if on_it {
            self.notch.set_timer(TIMER_SUBS, GRACE_MS);
        } else {
            self.close_subs(cx);
        }
    }

    /// The calendar under the well centred on `anchor_x`, and the window region it needs.
    pub(super) fn render_subs(
        &mut self,
        anchor_x: f32,
        bottom: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::Subs) {
            return None;
        }
        let data = self.view.subscriptions.as_deref()?;
        let dock = cx.entity().downgrade();
        let on_day: calendar::DayHover = Rc::new(move |day, inside, _, cx| {
            let _ = dock.update(cx, |dock, cx| {
                if inside {
                    dock.subs.day = Some(day);
                } else if dock.subs.day == Some(day) {
                    dock.subs.day = None;
                }
                cx.notify();
            });
        });
        let body = calendar::preview(theme, data, self.subs.day, &on_day, window, cx);
        let c = &theme.tokens().colors;
        let z = theme.tokens().ui_scale;
        let width = calendar::PREVIEW_W * z;
        let at = flyout::slot(anchor_x, width, bottom, self.screen_width(window), z);
        let state = bounds_state(&"subs-preview".into(), window, cx);
        let height = state.read(cx).map(|b| b.size.height);
        if height.is_none() {
            window.request_animation_frame();
        }
        let height = height.unwrap_or_else(|| theme.px(calendar::preview_height(data)));
        let card = div()
            .w(px(width))
            .p(theme.px(calendar::PREVIEW_PAD))
            .font_family(theme.font_family())
            .text_color(hsla(c.text_primary))
            .child(body);
        let bounds = Bounds::new(at, size(px(width), height));
        self.subs.area = Some(Bounds::new(point(at.x, px(bottom)), size(px(width), bounds.bottom() - px(bottom))));
        Some(Card::new(measured(card, &state).into_any_element(), bounds, theme))
    }
}
