//! The dock side of Subscriptions: the well's content and the calendar that opens under it while
//! the pointer is on either. The look lives in `widgets::kinds::subscriptions::dock`.

use std::rc::Rc;

use zuno_core::dock::view::DockView;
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
    Control, Dock, Mode,
    flyout::{self, Card, Kind},
    view::text_width,
};
use crate::widgets::kinds::subscriptions::dock as calendar;

pub(super) const TIMER_SUBS: usize = 21;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = 250;

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    /// The calendar day under the pointer.
    day: Option<u32>,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

pub(super) fn owns(control: Control) -> bool {
    control == Control::Renewal
}

/// The well's width in unscaled px, for the row layout.
pub(super) fn width(dock: &DockView, window: &Window, cx: &App) -> Option<f32> {
    let data = dock.subscriptions.as_deref()?;
    let measure = |text: &str, size: f32, semibold: bool| text_width(text, size, semibold, window, cx);
    Some(calendar::width(data, &measure, cx))
}

impl Dock {
    /// The well's content.
    pub(super) fn subs_well(&mut self, theme: &Theme, window: &mut Window, cx: &mut App) -> Option<calendar::Well> {
        let data = self.view.subscriptions.as_deref()?;
        let measure = |text: &str, size: f32, semibold: bool| text_width(text, size, semibold, window, cx);
        // `width` measures through the window and the text system only.
        let measured: Vec<_> = calendar::measurements(data, cx)
            .into_iter()
            .map(|(text, size, semibold)| (measure(&text, size, semibold), text, size))
            .collect();
        let lookup = |text: &str, size: f32, _: bool| {
            measured.iter().find(|(_, t, s)| t == text && *s == size).map_or(0.0, |(w, ..)| *w)
        };
        Some(calendar::well(theme, data, &lookup, cx))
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
        if !self.flyouts.shows(Kind::Subs) || self.mode != Mode::Expanded {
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
        let body = calendar::preview(theme, data, self.subs.day, &on_day, cx);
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
        Some(Card::new(measured(card, &state).into_any_element(), bounds, hsla(c.card_solid), theme))
    }
}
