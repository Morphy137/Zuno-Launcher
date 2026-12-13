//! The dock side of the GitHub and Service status widgets: their wells and the preview that opens
//! under one while the pointer is on it or on the preview. The looks live in
//! `widgets::kinds::{github, service_status}::dock`.

use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Point, SharedString, Styled as _,
    Window, div, point, px, size,
};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
    theme::hsla,
};

#[cfg_attr(not(any(feature = "github", feature = "service-status")), allow(unused_imports))]
use super::{Control, Dock, Mode, flyout::Kind, layout, view::text_width};
use crate::hub::ui::NavTargets;
#[cfg(feature = "github")]
use crate::widgets::kinds::github::{self, dock as github_dock};
#[cfg(feature = "service-status")]
use crate::widgets::kinds::service_status::dock as status_dock;

pub(super) const TIMER_NET: usize = 31;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = 250;
/// Below the dock body.
const GAP: f32 = 12.0;
/// Room the window region keeps around the preview for its shadow.
const SHADOW: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    Github,
    Status,
}

#[derive(Default)]
pub(super) struct State {
    pub open: Option<Which>,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

pub(super) fn owner(control: Control) -> Option<Which> {
    match control {
        Control::Github | Control::GithubRerun => Some(Which::Github),
        Control::Status => Some(Which::Status),
        _ => None,
    }
}

/// A well ready to be placed: its content, spoken name and button (`x, y, w, h` from the well).
pub(super) struct Well {
    pub content: AnyElement,
    pub label: SharedString,
    pub button: Option<(f32, f32, f32, f32)>,
}

#[cfg(feature = "github")]
fn github_measured(summary: &github_dock::Summary, window: &Window, cx: &App) -> Vec<f32> {
    summary.measurements().iter().map(|(text, size, bold)| text_width(text, *size, *bold, window, cx)).collect()
}

/// The GitHub well's width in unscaled px, for the row layout.
pub(super) fn github_width(window: &Window, cx: &App) -> Option<f32> {
    #[cfg(feature = "github")]
    if github_dock::shows(cx) {
        let summary = github_dock::summary(cx);
        return Some(summary.width(&github_measured(&summary, window, cx)).0);
    }
    let _ = (window, cx);
    None
}

pub(super) fn status_width(window: &Window, cx: &App) -> Option<f32> {
    #[cfg(feature = "service-status")]
    if let Some(overview) = status_dock::shows(cx) {
        let widest = status_dock::measurements(&overview, cx)
            .into_iter()
            .map(|(text, size, bold)| text_width(&text, size, bold, window, cx))
            .fold(0.0, f32::max);
        return Some(status_dock::width(widest));
    }
    let _ = (window, cx);
    None
}

impl Dock {
    pub(super) fn net_well(&mut self, which: Which, theme: &Theme, window: &mut Window, cx: &mut App) -> Option<Well> {
        match which {
            #[cfg(feature = "github")]
            Which::Github => {
                if !github_dock::shows(cx) {
                    return None;
                }
                let summary = github_dock::summary(cx);
                let measured = github_measured(&summary, window, cx);
                let hot = self.pointer_on == Some(Control::GithubRerun);
                Some(Well {
                    content: github_dock::well(theme.clone(), layout::WELL_H, &summary, &measured, hot)
                        .into_any_element(),
                    label: zuno_ui::i18n::t(cx, "widgets.kind.github"),
                    button: summary.button(&measured, layout::WELL_H),
                })
            }
            #[cfg(feature = "service-status")]
            Which::Status => {
                let overview = status_dock::shows(cx)?;
                Some(Well {
                    content: status_dock::well(theme.clone(), layout::WELL_H, &overview, cx).into_any_element(),
                    label: zuno_ui::i18n::t(cx, "widgets.kind.serviceStatus"),
                    button: None,
                })
            }
            #[allow(unreachable_patterns)]
            _ => {
                let _ = (theme, window, cx);
                None
            }
        }
    }

    /// The well was clicked: the pull requests, or the page of what is wrong.
    pub(super) fn net_click(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            #[cfg(feature = "github")]
            Control::Github => crate::widgets::kinds::netui::open("https://github.com/pulls"),
            #[cfg(feature = "github")]
            Control::GithubRerun => {
                if let Some(target) = github_dock::summary(cx).rerun_target() {
                    github::feed::rerun(target, cx);
                }
            }
            #[cfg(feature = "service-status")]
            Control::Status => {
                if let Some(row) = status_dock::shows(cx).and_then(|o| o.worst().cloned()) {
                    let link = row.incident.map(|i| i.link).filter(|l| !l.is_empty()).unwrap_or(row.link);
                    crate::widgets::kinds::netui::open(link);
                }
            }
            _ => {
                let _ = cx;
            }
        }
    }

    pub(super) fn open_net(&mut self, which: Which, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_NET);
        if self.net.open != Some(which) {
            self.net = State { open: Some(which), area: None };
            cx.notify();
        }
    }

    /// The pointer left the well: the preview waits a moment for it.
    pub(super) fn leave_net(&mut self) {
        if self.net.open.is_some() {
            self.notch.set_timer(TIMER_NET, GRACE_MS);
        }
    }

    pub(super) fn close_net(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_NET);
        if std::mem::take(&mut self.net).open.is_some() {
            cx.notify();
        }
    }

    pub(super) fn net_pointer(&mut self, at: Point<Pixels>) {
        if self.net.area.is_some_and(|area| area.contains(&at)) {
            self.notch.kill_timer(TIMER_NET);
        }
    }

    pub(super) fn net_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let at = window.mouse_position();
        if window.is_window_hovered() && self.net.area.is_some_and(|area| area.contains(&at)) {
            self.notch.set_timer(TIMER_NET, GRACE_MS);
        } else {
            self.close_net(cx);
        }
    }

    /// The open preview under its well (`anchor_x` is the well's centre), and the window region
    /// it needs.
    pub(super) fn render_net(
        &mut self,
        which: Which,
        anchor_x: f32,
        bottom: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        if self.mode != Mode::Expanded || !self.flyouts.shows(Kind::Net(which)) {
            return None;
        }
        let nav = cx.default_global::<NavTargets>().0.len();
        let content: Option<(AnyElement, f32)> = match which {
            #[cfg(feature = "github")]
            Which::Github => github_dock::preview(theme, cx).map(|body| (body, github_dock::PREVIEW_W)),
            #[cfg(feature = "service-status")]
            Which::Status => status_dock::shows(cx)
                .map(|overview| (status_dock::preview(theme, &overview, cx), status_dock::PREVIEW_W)),
            #[allow(unreachable_patterns)]
            _ => None,
        };
        cx.default_global::<NavTargets>().0.truncate(nav);
        let (body, width) = content?;
        let c = &theme.tokens().colors;
        let (width, top) = (theme.px(width), px(bottom) + theme.px(GAP));
        let margin = theme.px(8.0);
        let left = (px(anchor_x) - width / 2.0).min(window.viewport_size().width - width - margin).max(margin);
        let key = match which {
            Which::Github => "github-preview",
            Which::Status => "status-preview",
        };
        let state = bounds_state(&key.into(), window, cx);
        let height = state.read(cx).map(|b| b.size.height);
        if height.is_none() {
            window.request_animation_frame();
        }
        let height = height.unwrap_or_else(|| theme.px(220.0));
        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.popup_shadows(10.0, 28.0, c.shadow_popup));
        let card = div()
            .w(width)
            .p(theme.px(12.0))
            .rounded(theme.px(10.0))
            .bg(hsla(c.card_solid))
            .shadow(shadows)
            .font_family(theme.font_family())
            .text_color(hsla(c.text_primary))
            .child(body);
        let element = div().absolute().left(left).top(top).child(measured(card, &state)).into_any_element();
        let pad = theme.px(SHADOW);
        let area = Bounds::new(point(left, px(bottom)), size(width, top - px(bottom) + height));
        self.net.area = Some(area);
        let region = Bounds::new(point(left - pad, px(bottom)), size(width + pad * 2.0, area.size.height + pad));
        Some((element, region))
    }
}
