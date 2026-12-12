//! GitHub: pull requests, CI and the contribution graph of the user's account. Everything beyond
//! the [`SPEC`] needs the `github` feature; nothing runs until the widget is placed.

#[cfg(feature = "github")]
mod card;
#[cfg(feature = "github")]
pub mod dock;
#[cfg(feature = "github")]
pub mod feed;
#[cfg(feature = "github")]
mod panel;
#[cfg(feature = "github")]
pub mod settings;

#[cfg(feature = "github")]
pub use self::{
    card::desktop_card,
    panel::{hint, panel_card, rail},
};
use super::super::Spec;

// The solar set has no GitHub mark; the picker shows a code glyph.
pub const SPEC: Spec = Spec { key: "github", label: "widgets.kind.github", glyph: "script" };

/// Drawing pieces of the surfaces.
#[cfg(feature = "github")]
pub(crate) mod parts {
    use zuno_core::github::model::{Block, Check, CheckState, Ci, Pr, Review, diff_blocks};
    use zuno_shell::gpui::{AnyElement, App, Div, IntoElement as _, ParentElement as _, SharedString, Styled as _, div};
    use zuno_ui::i18n::{plural, t, t_with};

    use crate::widgets::kinds::netui::{self, Look, icon};

    /// "3h", "40m", "1d": a compact age.
    pub fn age(cx: &App, now: i64, at: i64) -> SharedString {
        let secs = (now - at).max(0);
        let (key, count) = match secs {
            s if s < 60 => ("now", 0),
            s if s < 3600 => ("m", s / 60),
            s if s < 86_400 => ("h", s / 3600),
            s => ("d", s / 86_400),
        };
        t_with(cx, &format!("widgets.github.age.{key}"), &[("count", &count)])
    }

    /// "1m 12s", "24s", "2m 03s" or a dash.
    pub fn duration(secs: Option<u64>) -> String {
        match secs {
            None => "—".into(),
            Some(s) if s < 60 => format!("{s}s"),
            Some(s) => format!("{}m {:02}s", s / 60, s % 60),
        }
    }

    pub fn state_color(look: &Look, state: CheckState) -> zuno_shell::gpui::Hsla {
        match state {
            CheckState::Passed => look.ok(),
            CheckState::Failed => look.bad(),
            CheckState::Running => look.warn(),
            CheckState::Pending | CheckState::Skipped => look.ink(0.28),
        }
    }

    pub fn ci_color(look: &Look, ci: Ci) -> zuno_shell::gpui::Hsla {
        match ci {
            Ci::Passing => look.ok(),
            Ci::Failing => look.bad(),
            Ci::Running => look.warn(),
            Ci::None => look.ink(0.28),
        }
    }

    /// The round state mark: a filled disc with a tick or a cross, a half ring while running, an
    /// empty ring when nothing ran.
    pub fn mark(look: &Look, state: CheckState, size: f32) -> AnyElement {
        match state {
            CheckState::Passed => icon(look, "passed", size, look.ok()),
            CheckState::Failed => icon(look, "failed", size, look.bad()),
            CheckState::Running => spinner(look, size),
            CheckState::Pending | CheckState::Skipped => hollow(look, size, look.ink(0.35)),
        }
    }

    pub fn ci_mark(look: &Look, ci: Ci, size: f32) -> AnyElement {
        mark(
            look,
            match ci {
                Ci::Passing => CheckState::Passed,
                Ci::Failing => CheckState::Failed,
                Ci::Running => CheckState::Running,
                Ci::None => CheckState::Pending,
            },
            size,
        )
    }

    fn spinner(look: &Look, size: f32) -> AnyElement {
        div()
            .flex_none()
            .relative()
            .size(look.px(size))
            .child(netui::ring(look, size, size * 0.16, vec![(0.7, look.warn())], look.warn().opacity(0.25)))
            .into_any_element()
    }

    fn hollow(look: &Look, size: f32, color: zuno_shell::gpui::Hsla) -> AnyElement {
        div()
            .flex_none()
            .relative()
            .size(look.px(size))
            .child(netui::ring(look, size, size * 0.12, Vec::new(), color))
            .child(
                div()
                    .absolute()
                    .left(look.px(size * 0.3))
                    .top(look.px(size * 0.47))
                    .w(look.px(size * 0.4))
                    .h(look.px(size * 0.06))
                    .rounded_full()
                    .bg(color),
            )
            .into_any_element()
    }

    /// One dash per check, coloured by its state (the pull request's pipeline at a glance).
    pub fn dashes(look: &Look, checks: &[Check], width: f32) -> Div {
        let colors: Vec<_> = if checks.is_empty() {
            vec![look.ink(0.12); 4]
        } else {
            checks.iter().map(|c| state_color(look, c.state)).collect()
        };
        div().flex_none().w(look.px(width)).child(netui::bars(look, &colors, 3.0, 2.0, 1.5))
    }

    /// GitHub's five squares of a diff.
    pub fn squares(look: &Look, additions: u32, deletions: u32, size: f32) -> Div {
        div().flex_none().flex().gap(look.px(1.0)).children(diff_blocks(additions, deletions).map(|b| {
            div().size(look.px(size)).rounded(look.px(1.0)).bg(match b {
                Block::Add => look.ok(),
                Block::Del => look.bad(),
                Block::Neutral => look.ink(0.15),
            })
        }))
    }

    /// The pipeline: a node per job joined by lines, each with its name and time under it.
    pub fn pipeline(look: &Look, jobs: &[Check], big: bool) -> Div {
        let node = if big { 22.0 } else { 18.0 };
        let (name_size, time_size) = if big { (12.0, 10.0) } else { (11.0, 9.0) };
        let count = jobs.len();
        div().w_full().flex().children(jobs.iter().enumerate().map(|(i, job)| {
            let line = |visible: bool, state: CheckState| {
                div().flex_1().h(look.px(2.0)).rounded_full().when_visible(visible, if state == CheckState::Passed {
                    look.ok().opacity(0.5)
                } else {
                    look.ink(0.14)
                })
            };
            let before = i > 0 && jobs[i - 1].state == CheckState::Passed;
            let after = job.state == CheckState::Passed;
            let color = match job.state {
                CheckState::Failed => look.bad_text(),
                _ => look.secondary(),
            };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(look.px(4.0))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(look.px(4.0))
                        .child(line(i > 0, if before { CheckState::Passed } else { CheckState::Pending }))
                        .child(mark(look, job.state, node))
                        .child(line(i + 1 < count, if after { CheckState::Passed } else { CheckState::Pending })),
                )
                .child(look.clipped(job.name.clone(), name_size, color).font_weight(look.semibold()))
                .child(look.text(duration(job.secs), time_size, look.tertiary()))
        }))
    }

    trait Visible {
        fn when_visible(self, visible: bool, color: zuno_shell::gpui::Hsla) -> Self;
    }

    impl Visible for Div {
        fn when_visible(self, visible: bool, color: zuno_shell::gpui::Hsla) -> Self {
            if visible { self.bg(color) } else { self }
        }
    }

    /// What a pull request of the user's says about review: label and colour.
    pub fn review_text(cx: &App, look: &Look, pr: &Pr) -> (SharedString, zuno_shell::gpui::Hsla, &'static str) {
        match pr.review {
            Review::Waiting => (t(cx, "widgets.github.review.waiting"), look.tertiary(), "eye"),
            Review::Partial { approved, total } => (
                t_with(cx, "widgets.github.review.partial", &[("approved", &approved), ("total", &total)]),
                look.secondary(),
                "users",
            ),
            Review::Approved => (t(cx, "widgets.github.review.approved"), look.ok_text(), "passed"),
            Review::ChangesRequested => (t(cx, "widgets.github.review.changes"), look.bad_text(), "edit"),
            Review::Ready => (t(cx, "widgets.github.review.ready"), look.ok_text(), "passed"),
        }
    }

    pub fn waiting_text(cx: &App, count: usize) -> SharedString {
        plural(cx, "widgets.github.waiting", count as u64, &[])
    }
}
