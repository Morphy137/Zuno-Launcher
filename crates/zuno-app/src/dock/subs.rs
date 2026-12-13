//! The dock side of Subscriptions: the well's content and the calendar that opens under it while
//! the pointer is on either. The look lives in `widgets::kinds::subscriptions::dock`.

use std::rc::Rc;

use zuno_core::dock::view::DockView;
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, Window, div,
    point, px, size,
};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
    theme::hsla,
};

use super::{Control, Dock, Mode, flyout::Kind, view::text_width};
use crate::widgets::kinds::subscriptions::dock as calendar;

pub(super) const TIMER_SUBS: usize = 21;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = 250;
/// Below the dock body.
const GAP: f32 = 12.0;
/// Room the window region keeps around the preview for its shadow.
const SHADOW: f32 = 28.0;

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

/// Page px the dock window needs for the calendar under a body of `body` px.
pub(super) fn window_height(body: f32, cx: &App) -> f32 {
    let Some((entries, options)) = crate::state::Store::of(cx).config.subscriptions() else { return 0.0 };
    let data = zuno_core::widgets::subs::Data::build(entries, options, &[], zuno_core::widgets::today());
    body + GAP + calendar::preview_height(&data) + 2.0 * SHADOW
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
        let at = window.mouse_position();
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
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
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
        let (width, top) = (theme.px(calendar::PREVIEW_W), px(bottom) + theme.px(GAP));
        let margin = theme.px(8.0);
        let left = (px(anchor_x) - width / 2.0).min(window.viewport_size().width - width - margin).max(margin);
        let state = bounds_state(&"subs-preview".into(), window, cx);
        let height = state.read(cx).map(|b| b.size.height);
        if height.is_none() {
            window.request_animation_frame();
        }
        let height = height.unwrap_or_else(|| theme.px(calendar::preview_height(data)));
        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.popup_shadows(10.0, 28.0, c.shadow_popup));
        let card = div()
            .w(width)
            .p(theme.px(calendar::PREVIEW_PAD))
            .rounded(theme.px(10.0))
            .bg(hsla(c.card_solid))
            .shadow(shadows)
            .font_family(theme.font_family())
            .text_color(hsla(c.text_primary))
            .child(body);
        let element = div().absolute().left(left).top(top).child(measured(card, &state)).into_any_element();
        let pad = theme.px(SHADOW);
        let area = Bounds::new(point(left, px(bottom)), size(width, top - px(bottom) + height));
        self.subs.area = Some(area);
        let region = Bounds::new(point(left - pad, px(bottom)), size(width + pad * 2.0, area.size.height + pad));
        Some((element, region))
    }
}
