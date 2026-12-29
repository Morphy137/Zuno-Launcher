//! The dock side of Agents: the well with Allow and Deny, and the preview that opens under it while
//! the pointer is on either. The look lives in `widgets::kinds::agents::dock`.

use zuno_core::{
    agents::{Agent, protocol::Decision},
    config::PreviewMode,
};
use zuno_shell::gpui::{App, Bounds, Context, IntoElement, Pixels, Point, Window, point, px, size};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
};

use super::{
    Control, Dock,
    flyout::{self, Card, Kind},
};
use crate::widgets::kinds::agents::{dock as look, feed};

/// The well's content, its accessible label and its Allow / Deny left edges.
type Well = (zuno_shell::gpui::Div, zuno_shell::gpui::SharedString, Option<(u64, f32, f32)>);

pub(super) const TIMER_AGENTS: usize = 22;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = super::tokens::LEAVE_GRACE_MS;

#[derive(PartialEq)]
pub(super) enum Alert {
    Request(u64),
    Native(Agent, String),
}

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    revealed: bool,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

/// The well's width in unscaled px, for the row layout: fixed per settings, whatever the session says.
pub(super) fn width(cx: &App) -> Option<f32> {
    look::followed(cx).map(|_| look::width(cx))
}

impl Dock {
    pub(super) fn agent_alert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.suppressed {
            return;
        }
        let alert = look::attention(cx).map(|s| match &s.request {
            Some(r) => Alert::Request(r.id),
            None => Alert::Native(s.agent, s.id.clone()),
        });
        if self.agent_alert == alert {
            return;
        }
        self.agent_alert = alert;
        if self.agent_alert.is_some() {
            self.agents.revealed |= self.mode == super::Mode::Hidden;
            self.reveal(true, window, cx);
            self.open_flyout_kind(Kind::Agents, cx);
        } else if self.agents.open {
            let revealed = self.agents.revealed;
            self.close_agents(cx);
            if revealed && self.auto_hide(cx) && !self.pointer_over_dock() {
                self.collapse(true, window, cx);
            }
        }
    }

    /// The well's content, its label and its Allow / Deny hit boxes (`x` from the well, unscaled).
    pub(super) fn agents_well(&self, theme: &Theme, height: f32, window: &mut Window, cx: &mut App) -> Option<Well> {
        let session = look::followed(cx)?;
        let total = feed::sessions(cx).map_or(0, |s| s.all().len());
        let hot = match self.pointer_on {
            Some(Control::AgentsAllow(_)) => Some(0),
            Some(Control::AgentsDeny(_)) => Some(1),
            _ => None,
        };
        let well = look::well(theme.clone(), &session, total, height, hot, window, cx);
        Some((well, look::label(&session, cx), look::buttons(&session, cx)))
    }

    pub(super) fn agents_click(&mut self, control: Control, cx: &mut Context<Self>) {
        let (id, decision) = match control {
            Control::AgentsAllow(id) => (id, Decision::Allow),
            Control::AgentsDeny(id) => (id, Decision::Deny),
            _ => return,
        };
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
        if self.preview_mode(cx) == PreviewMode::Click {
            return;
        }
        let at = self.on_screen(window.mouse_position());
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
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::Agents) {
            return None;
        }
        let card = look::preview(theme.clone(), window, cx)?;
        let request = feed::sessions(cx).is_some_and(|s| s.first_request().is_some());
        let z = theme.tokens().ui_scale;
        let width = z * if request { look::REQUEST_WIDTH } else { look::LIST_WIDTH };
        let at = flyout::slot(anchor_x, width, bottom, self.screen_width(window), z);
        let state = bounds_state(&"agents-preview".into(), window, cx);
        let height = state.read(cx).map(|b| b.size.height);
        if height.is_none() {
            window.request_animation_frame();
        }
        let height = height.unwrap_or_else(|| theme.px(super::tokens::FALLBACK_PREVIEW_H));
        let bounds = Bounds::new(at, size(px(width), height));
        self.agents.area = Some(Bounds::new(point(at.x, px(bottom)), size(px(width), bounds.bottom() - px(bottom))));
        Some(Card::new(measured(card, &state).into_any_element(), bounds, theme))
    }
}
