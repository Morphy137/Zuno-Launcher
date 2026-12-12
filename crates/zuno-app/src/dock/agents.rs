//! The dock side of Agents: the well with Allow and Deny, and the preview that opens under it while
//! the pointer is on either. The look lives in `widgets::kinds::agents::dock`.

use zuno_core::agents::protocol::Decision;
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, IntoElement, ParentElement as _, Pixels, Point, Styled as _, Window, div, point,
    px, size,
};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
};

use super::{Control, Dock, Mode, view::text_width};
use crate::widgets::kinds::agents::{dock as look, feed};

/// The well's content, its accessible label and its Allow / Deny left edges.
type Well = (zuno_shell::gpui::Div, zuno_shell::gpui::SharedString, Option<(f32, f32)>);

pub(super) const TIMER_AGENTS: usize = 21;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = 250;
/// Below the dock body.
const GAP: f32 = 8.0;
/// Room the window region keeps around the preview for its shadow.
const SHADOW: f32 = 28.0;

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

pub(super) fn owns(control: Control) -> bool {
    matches!(control, Control::Agents | Control::AgentsAllow | Control::AgentsDeny)
}

/// The well's width in unscaled px, for the row layout.
pub(super) fn width(window: &Window, cx: &App) -> Option<f32> {
    let session = look::followed(cx)?;
    let measure = |text: &str, size: f32, semibold: bool| text_width(text, size, semibold, window, cx);
    Some(look::width(&session, &measure, cx))
}

impl Dock {
    /// The well's content, its label and its Allow / Deny hit boxes (`x` from the well, unscaled).
    pub(super) fn agents_well(
        &self,
        theme: &Theme,
        height: f32,
        cx: &App,
    ) -> Option<Well> {
        let session = look::followed(cx)?;
        let total = feed::sessions(cx).map_or(0, |s| s.all().len());
        let hot = match self.pointer_on {
            Some(Control::AgentsAllow) => Some(0),
            Some(Control::AgentsDeny) => Some(1),
            _ => None,
        };
        let well = look::well(theme.clone(), &session, total, height, hot, cx);
        Some((well, look::label(&session, cx), look::buttons(&session)))
    }

    pub(super) fn agents_click(&mut self, control: Control, cx: &mut Context<Self>) {
        let Some(id) = feed::sessions(cx).and_then(|s| s.first_request()).map(|(_, r)| r.id) else { return };
        let decision = if control == Control::AgentsAllow { Decision::Allow } else { Decision::Deny };
        feed::answer(id, decision, cx);
    }

    pub(super) fn open_agents(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_AGENTS);
        if !self.agents.open {
            self.agents.open = true;
            cx.notify();
        }
    }

    /// The pointer left the well: the preview waits a moment for it.
    pub(super) fn leave_agents(&mut self) {
        if self.agents.open {
            self.notch.set_timer(TIMER_AGENTS, GRACE_MS);
        }
    }

    pub(super) fn close_agents(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_AGENTS);
        if std::mem::take(&mut self.agents).open {
            cx.notify();
        }
    }

    pub(super) fn agents_pointer(&mut self, at: Point<Pixels>) {
        if self.agents.area.is_some_and(|area| area.contains(&at)) {
            self.notch.kill_timer(TIMER_AGENTS);
        }
    }

    pub(super) fn agents_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        let on_it = window.is_window_hovered() && self.agents.area.is_some_and(|area| area.contains(&at));
        if on_it {
            self.notch.set_timer(TIMER_AGENTS, GRACE_MS);
        } else {
            self.close_agents(cx);
        }
    }

    /// The preview under the well centred on `anchor_x`, and the window region it needs.
    pub(super) fn render_agents(
        &mut self,
        anchor_x: f32,
        bottom: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        if !self.agents.open || self.mode != Mode::Expanded {
            return None;
        }
        let card = look::preview(theme.clone(), cx)?;
        let request = feed::sessions(cx).is_some_and(|s| s.first_request().is_some());
        let width = theme.px(if request { look::REQUEST_WIDTH } else { look::LIST_WIDTH });
        let top = px(bottom) + theme.px(GAP);
        let margin = theme.px(8.0);
        let left = (px(anchor_x) - width / 2.0).min(window.viewport_size().width - width - margin).max(margin);
        let state = bounds_state(&"agents-preview".into(), window, cx);
        let height = state.read(cx).map(|b| b.size.height);
        if height.is_none() {
            window.request_animation_frame();
        }
        let height = height.unwrap_or_else(|| theme.px(220.0));
        let element = div().absolute().left(left).top(top).child(measured(card, &state)).into_any_element();
        let pad = theme.px(SHADOW);
        let area = Bounds::new(point(left, px(bottom)), size(width, top - px(bottom) + height));
        self.agents.area = Some(area);
        let region = Bounds::new(point(left - pad, px(bottom)), size(width + pad * 2.0, area.size.height + pad));
        Some((element, region))
    }
}
