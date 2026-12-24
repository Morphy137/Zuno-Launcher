//! The dock side of the GitHub widget: its well and the preview that opens under it while the
//! pointer is on either. The looks live in `widgets::kinds::github::dock`.

use zuno_core::config::PreviewMode;
#[cfg_attr(not(feature = "github"), allow(unused_imports))]
use zuno_core::tokens::sizes::WELL_HEIGHT;
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Point, SharedString, Styled as _,
    Window, div, point, px, size,
};
use zuno_ui::{
    Theme,
    style::{bounds_state, measured},
    theme::hsla,
};

#[cfg_attr(not(feature = "github"), allow(unused_imports))]
use super::{
    Control, Dock,
    flyout::{self, Card, Kind},
};
use crate::hub::ui::NavTargets;
#[cfg(feature = "github")]
use crate::widgets::kinds::github::{self, dock as github_dock};

pub(super) const TIMER_GITHUB: usize = 31;
/// Time to travel from the well into the preview.
const GRACE_MS: u32 = super::tokens::LEAVE_GRACE_MS;

#[derive(Default)]
pub(super) struct State {
    pub open: bool,
    /// The preview and the way to it, window px.
    area: Option<Bounds<Pixels>>,
}

/// A well ready to be placed: its content, spoken name and button (`x, y, w, h` from the well).
pub(super) struct Well {
    pub content: AnyElement,
    pub label: SharedString,
    pub button: Option<(f32, f32, f32, f32)>,
}

/// The GitHub well's width in unscaled px, for the row layout: fixed by its settings.
pub(super) fn width(cx: &App) -> Option<f32> {
    #[cfg(feature = "github")]
    if github_dock::shows(cx) {
        return Some(github_dock::summary(cx).width());
    }
    let _ = cx;
    None
}

impl Dock {
    pub(super) fn github_well(&self, theme: &Theme, cx: &App) -> Option<Well> {
        #[cfg(feature = "github")]
        if github_dock::shows(cx) {
            let summary = github_dock::summary(cx);
            let hot = self.pointer_on == Some(Control::GithubRerun);
            return Some(Well {
                content: github_dock::well(theme.clone(), WELL_HEIGHT, &summary, hot).into_any_element(),
                label: zuno_ui::i18n::t(cx, "widgets.kind.github"),
                button: summary.button(WELL_HEIGHT),
            });
        }
        let _ = (theme, cx);
        None
    }

    /// The well was clicked: the pull requests, or its re-run button.
    pub(super) fn github_click(&mut self, control: Control, cx: &mut Context<Self>) {
        match control {
            #[cfg(feature = "github")]
            Control::Github => crate::widgets::kinds::netui::open("https://github.com/pulls"),
            #[cfg(feature = "github")]
            Control::GithubRerun => {
                if let Some(target) = github_dock::summary(cx).rerun_target() {
                    github::feed::rerun(target, cx);
                }
            }
            _ => {
                let _ = cx;
            }
        }
    }

    pub(super) fn open_github(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_GITHUB);
        if !self.github.open {
            self.github = State { open: true, area: None };
            cx.notify();
        }
    }

    /// The pointer left the well: the preview waits a moment for it.
    pub(super) fn leave_github(&mut self) {
        if self.github.open {
            self.notch.set_timer(TIMER_GITHUB, GRACE_MS);
        }
    }

    pub(super) fn close_github(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_GITHUB);
        if std::mem::take(&mut self.github).open {
            cx.notify();
        }
    }

    pub(super) fn github_pointer(&mut self, at: Point<Pixels>) {
        if self.github.area.is_some_and(|area| area.contains(&at)) {
            self.notch.kill_timer(TIMER_GITHUB);
        }
    }

    pub(super) fn github_timer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview_mode(cx) == PreviewMode::Click {
            return;
        }
        let at = self.on_screen(window.mouse_position());
        if window.is_window_hovered() && self.github.area.is_some_and(|area| area.contains(&at)) {
            self.notch.set_timer(TIMER_GITHUB, GRACE_MS);
        } else {
            self.close_github(cx);
        }
    }

    /// The open preview under its well (`anchor_x` is the well's centre), and the window region
    /// it needs.
    pub(super) fn render_github(
        &mut self,
        anchor_x: f32,
        bottom: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::Github) {
            return None;
        }
        let nav = cx.default_global::<NavTargets>().0.len();
        #[cfg(feature = "github")]
        let content = github_dock::preview(theme, cx).map(|body| (body, github_dock::PREVIEW_W));
        #[cfg(not(feature = "github"))]
        let content: Option<(AnyElement, f32)> = None;
        cx.default_global::<NavTargets>().0.truncate(nav);
        let (body, width) = content?;
        let c = &theme.tokens().colors;
        let z = theme.tokens().ui_scale;
        let width = width * z;
        let at = flyout::slot(anchor_x, width, bottom, self.screen_width(window), z);
        let state = bounds_state(&"github-preview".into(), window, cx);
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
            .child(body);
        let bounds = Bounds::new(at, size(px(width), height));
        self.github.area = Some(Bounds::new(point(at.x, px(bottom)), size(px(width), bounds.bottom() - px(bottom))));
        Some(Card::new(measured(card, &state).into_any_element(), bounds, theme))
    }
}
