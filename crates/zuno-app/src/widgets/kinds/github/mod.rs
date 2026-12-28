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
    use std::sync::Arc;

    use zuno_core::{
        github::{
            api::pages,
            model::{Block, Check, CheckState, Ci, Pr, Review, Run, diff_blocks, shown_jobs},
        },
        net::time::unix_now,
        widgets::{GithubSettings, WidgetKind},
    };
    use zuno_shell::gpui::{
        self, AnyElement, App, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
        RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
        prelude::FluentBuilder as _, relative, rgb,
    };
    use zuno_ui::{
        components::{Glyph, Tooltip},
        i18n::{plural, t, t_with},
        motion::{Transition, animate, swap},
        style::mix,
    };

    use super::feed::{self, Data, Problem, Target};
    use crate::{
        app::{HubRequest, Input, Inputs},
        widgets::kinds::netui::{self, Figure, Look, Turning, control, icon},
    };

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

    /// [`mark`] that shrinks and grows into its new state.
    #[derive(IntoElement)]
    pub struct LiveMark {
        pub id: ElementId,
        pub look: Look,
        pub state: CheckState,
        pub size: f32,
    }

    impl RenderOnce for LiveMark {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let shown = swap(self.id, self.state, self.state, window, cx);
            let size = self.size * (0.6 + 0.4 * shown.opacity);
            div()
                .flex_none()
                .size(self.look.px(self.size))
                .flex()
                .items_center()
                .justify_center()
                .opacity(shown.opacity)
                .child(mark(&self.look, shown.value, size))
        }
    }

    pub fn state_of(ci: Ci) -> CheckState {
        match ci {
            Ci::Passing => CheckState::Passed,
            Ci::Failing => CheckState::Failed,
            Ci::Running => CheckState::Running,
            Ci::None => CheckState::Pending,
        }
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

    /// The pipeline: a node per job joined by lines, each with its name and time under it. A step
    /// that ends turns into its new state and its line fills; another run fades in.
    #[derive(IntoElement)]
    pub struct Pipeline {
        pub id: &'static str,
        pub look: Look,
        pub run: Run,
        pub big: bool,
    }

    impl RenderOnce for Pipeline {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let look = &self.look;
            let shown = swap(self.id, self.run.id, self.run, window, cx);
            let (node, max) = if self.big { (22.0, 7) } else { (18.0, 5) };
            let (name_size, time_size) = if self.big { (12.0, 10.0) } else { (11.0, 9.0) };
            let (jobs, hidden) = shown_jobs(&shown.value.jobs, max);
            let count = jobs.len() + usize::from(hidden > 0);
            // Half a line on each side of a node, filled once the step before it passed.
            let mut line = |at: usize, side: &'static str, visible: bool, passed: bool| {
                let id = SharedString::from(format!("{}:{at}:{side}", self.id));
                let full = animate(id, f32::from(u8::from(passed)), Transition::data(cx), window, cx);
                div().flex_1().h(look.px(2.0)).rounded_full().overflow_hidden().when(visible, |el| {
                    el.bg(look.ink(0.14)).child(div().h_full().w(relative(full)).bg(look.ok().opacity(0.6)))
                })
            };
            let passed = |at: usize| jobs.get(at).is_some_and(|j| j.state == CheckState::Passed);
            let mut nodes = Vec::with_capacity(count);
            for at in 0..count {
                let before = line(at, "in", at > 0, at > 0 && passed(at - 1));
                let after = line(at, "out", at + 1 < count, passed(at));
                let job = jobs.get(at);
                let circle = match job {
                    Some(job) => LiveMark {
                        id: SharedString::from(format!("{}:{at}", self.id)).into(),
                        look: look.clone(),
                        state: job.state,
                        size: node,
                    }
                    .into_any_element(),
                    None => div()
                        .flex_none()
                        .h(look.px(node))
                        .min_w(look.px(node))
                        .px(look.px(3.0))
                        .rounded_full()
                        .bg(look.ink(0.1))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(look.text(format!("+{hidden}"), 9.0, look.secondary()).font_weight(look.bold()))
                        .into_any_element(),
                };
                let color = match job.map(|j| j.state) {
                    Some(CheckState::Failed) => look.bad_text(),
                    _ => look.secondary(),
                };
                let (name, time) = job.map_or(("…".into(), String::new()), |j| (j.name.clone(), duration(j.secs)));
                nodes.push(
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
                                .child(before)
                                .child(circle)
                                .child(after),
                        )
                        .child(look.clipped(name, name_size, color).max_w_full().font_weight(look.semibold()))
                        .child(look.text(time, time_size, look.tertiary()).h(look.px((time_size * 1.3).round()))),
                );
            }
            div().w_full().flex().opacity(shown.opacity).children(nodes)
        }
    }

    /// What broke in the latest run, with a button that runs it again. It opens and closes with
    /// the failure, and with it the room above it.
    #[derive(IntoElement)]
    pub struct Failure {
        pub id: &'static str,
        pub look: Look,
        pub run: Option<Run>,
        /// A pill beside other text instead of a row of its own.
        pub inline: bool,
    }

    impl RenderOnce for Failure {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let height = if self.inline { 22.0 } else { 24.0 };
            let look = &self.look;
            let text = self.run.as_ref().and_then(|run| {
                let job = run.jobs.iter().find(|j| j.state == CheckState::Failed)?;
                // The step that broke, else the job.
                let name = if job.detail.is_empty() { &job.name } else { &job.detail };
                Some(t_with(cx, "widgets.github.preview.failed", &[("name", name)]))
            });
            let open = f32::from(u8::from(text.is_some()));
            let open = animate(SharedString::from(format!("{}:open", self.id)), open, Transition::data(cx), window, cx);
            let shown = swap(self.id, text.clone(), text, window, cx);
            let again = t(cx, "widgets.github.rerun");
            let button = control(
                div().flex_none().size(look.px(20.0)).flex().items_center().justify_center(),
                SharedString::from(format!("{}:rerun", self.id)),
                look,
                look.px(10.0),
                again.clone(),
                |cx| feed::rerun(Target::Latest, cx),
                window,
                cx,
            )
            .tooltip(Tooltip::text(again))
            .child(icon(look, "rerun", 12.0, look.bad_text()));
            let row = div().flex_none().h(look.px(height * open)).overflow_hidden();
            let row = if self.inline { row.max_w(look.px(200.0)) } else { row.w_full().mt(look.px(8.0 * open)) };
            row.children(shown.value.map(|text| {
                div()
                    .h(look.px(height))
                    .pl(look.px(8.0))
                    .pr(look.px(2.0))
                    .rounded(look.px(look.theme.corners(6.0)))
                    .bg(look.bad().opacity(0.1))
                    .opacity(shown.opacity)
                    .flex()
                    .items_center()
                    .gap(look.px(6.0))
                    .child(Glyph::new("warningLine").size(13.0 * look.scale()).color(look.bad_text()))
                    .child(look.clipped(text, 11.0, look.bad_text()).flex_1())
                    .child(button)
            }))
        }
    }

    /// How [`Counters`] draws its numbers.
    #[derive(Clone, Copy, PartialEq)]
    pub enum Tiles {
        /// A tile with its name.
        Named,
        /// A tile with its icon, for a narrow card.
        Bare,
        /// One low pill.
        Pill,
    }

    /// The four numbers, each opening its list on GitHub: to review, my pull requests, CI failing
    /// and (when wanted) issues assigned.
    #[derive(IntoElement)]
    pub struct Counters {
        pub id: &'static str,
        pub look: Look,
        pub data: Arc<Data>,
        pub settings: GithubSettings,
        pub tiles: Tiles,
    }

    impl RenderOnce for Counters {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let look = &self.look;
            let snapshot = &self.data.snapshot;
            let (_, _, failing) = snapshot.ci_counts();
            let pages = pages(&self.settings);
            let mut tiles = vec![
                ("eye", look.info(), snapshot.reviews.len(), "review", pages.reviews),
                ("merge", rgb(0x8250DF).into(), snapshot.mine.len(), "mine", pages.mine),
                ("failed", look.bad(), failing, "failing", pages.failing),
            ];
            if self.settings.show_issues {
                tiles.push(("issue", look.info(), snapshot.issues as usize, "issues", pages.issues));
            }
            let named = self.tiles == Tiles::Named;
            let (gap, pad, glyph_size, figure_size) = match self.tiles {
                Tiles::Named => (8.0, 10.0, 14.0, 20.0),
                Tiles::Bare => (6.0, 8.0, 14.0, 16.0),
                Tiles::Pill => (5.0, 4.0, 12.0, 12.0),
            };
            let radius =
                if self.tiles == Tiles::Pill { look.theme.radius_control() } else { look.px(look.theme.corners(8.0)) };
            let mut row = div().flex_none().w_full().flex().gap(look.px(gap));
            for (glyph, color, value, key, page) in tiles {
                let name = t(cx, &format!("widgets.github.kpi.{key}"));
                let id = SharedString::from(format!("{}:{key}", self.id));
                // Something to look at lights its tile up.
                let lit = f32::from(u8::from(value > 0));
                let lit = animate(SharedString::from(format!("{id}:lit")), lit, Transition::data(cx), window, cx);
                let figure = Figure {
                    id: SharedString::from(format!("{id}:figure")).into(),
                    look: look.clone(),
                    text: value.to_string().into(),
                    size: figure_size,
                    color: mix(look.tertiary(), look.primary(), lit),
                    weight: look.bold(),
                };
                let content = div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(look.px(2.0))
                    .when(!named, |el| el.items_center())
                    .p(look.px(pad))
                    .bg(mix(look.ink(0.04), color.opacity(0.11), lit))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(look.px(if named { 6.0 } else { 4.0 }))
                            .when(!named, |el| {
                                el.child(icon(
                                    look,
                                    glyph,
                                    glyph_size,
                                    mix(look.tertiary(), mix(color, look.primary(), 0.3), lit),
                                ))
                            })
                            .child(figure),
                    )
                    .when(named, |el| el.child(look.clipped(name.clone(), 11.0, look.secondary())));
                let label = format!("{name}: {value}");
                let tile = control(content, id, look, radius, label, move |_| netui::open(page.clone()), window, cx);
                row = row.child(tile.when(!named, |el| el.tooltip(Tooltip::text(name))));
            }
            row
        }
    }

    /// The GitHub mark inside a ring of the CI states of my pull requests (red, amber, green), whose
    /// parts move to their new shares.
    #[derive(IntoElement)]
    pub struct CiRing {
        pub id: &'static str,
        pub look: Look,
        /// `(passing, running, failing)`.
        pub counts: (usize, usize, usize),
        pub size: f32,
        pub width: f32,
        pub mark: f32,
    }

    impl RenderOnce for CiRing {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let look = &self.look;
            let (pass, run, fail) = self.counts;
            let total = (pass + run + fail).max(1) as f32;
            let mut share = |name: &str, count: usize| {
                let id = SharedString::from(format!("{}:{name}", self.id));
                animate(id, count as f32 / total, Transition::data(cx), window, cx)
            };
            let parts = vec![
                (share("fail", fail), look.bad()),
                (share("run", run), look.warn()),
                (share("pass", pass), look.ok()),
            ];
            div()
                .relative()
                .flex_none()
                .size(look.px(self.size))
                .flex()
                .items_center()
                .justify_center()
                .child(netui::ring(look, self.size, self.width, parts, look.ink(0.08)))
                .child(icon(look, "github", self.mark, look.primary()))
        }
    }

    /// Why the last refresh failed, in two words and in a sentence.
    pub fn problem_key(problem: &Problem) -> &'static str {
        match problem {
            Problem::NoToken => "noToken",
            Problem::Unauthorized => "unauthorized",
            Problem::Forbidden => "forbidden",
            Problem::Limited => "limited",
            Problem::Offline => "offline",
            Problem::Other(_) => "other",
        }
    }

    pub fn problem_text(problem: &Problem, cx: &App) -> SharedString {
        t(cx, &format!("widgets.github.problem.{}", problem_key(problem)))
    }

    /// The sign of old data on an icon, cut out of what is behind it by `ring`.
    pub fn warning_dot(look: &Look, size: f32, ring: Hsla) -> Div {
        div().size(look.px(size)).rounded_full().border_2().border_color(ring).bg(look.warn())
    }

    /// Asking again would not help: the account needs the user.
    fn needs_account(problem: &Problem) -> bool {
        matches!(problem, Problem::NoToken | Problem::Unauthorized | Problem::Forbidden)
    }

    /// Tries again, or opens the account settings when only the user can fix it.
    pub fn retry(problem: &Problem, cx: &mut App) {
        if needs_account(problem) {
            cx.global::<Inputs>().send(Input::Hub(HubRequest::WidgetSettings(WidgetKind::Github)));
        } else {
            feed::refresh_now(cx);
        }
    }

    pub fn retry_label(problem: &Problem, cx: &App) -> SharedString {
        t(cx, if needs_account(problem) { "widgets.github.account" } else { "widgets.github.retry" })
    }

    /// The small line under a title: `usual`, or in amber that the data is old, how old and why.
    /// One fades into the other.
    #[derive(IntoElement)]
    pub struct Subtitle {
        pub id: &'static str,
        pub look: Look,
        pub usual: SharedString,
    }

    impl RenderOnce for Subtitle {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let look = &self.look;
            let stale = feed::stale(cx).map(|(problem, fetched)| {
                let why = t(cx, &format!("widgets.github.stale.{}", problem_key(&problem)));
                let line = if unix_now() - fetched < 60 {
                    why
                } else {
                    let when = age(cx, unix_now(), fetched);
                    t_with(cx, "widgets.github.stale", &[("why", &why), ("when", &when)])
                };
                (line, problem_text(&problem, cx))
            });
            let key = feed::stale(cx).map(|(problem, _)| problem_key(&problem));
            let shown = swap(self.id, key, stale, window, cx);
            let row = div().id(self.id).flex().items_center().gap(look.px(4.0)).min_w_0().opacity(shown.opacity);
            match shown.value {
                None => row.child(look.clipped(self.usual, 10.0, look.tertiary())),
                Some((line, full)) => row
                    .child(Glyph::new("warningLine").size(11.0 * look.scale()).color(look.warn_text()))
                    .child(look.clipped(line, 10.0, look.warn_text()).font_weight(look.semibold()))
                    .tooltip(Tooltip::text(full)),
            }
        }
    }

    /// The refresh control: arrows that turn while it works. With old data it is an amber button
    /// that tries again (with its name when `named`).
    #[derive(IntoElement)]
    pub struct Refresh {
        pub id: &'static str,
        pub look: Look,
        pub named: bool,
    }

    impl RenderOnce for Refresh {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            let look = &self.look;
            let problem = feed::problem(cx).filter(|_| feed::data(cx).is_some());
            let busy = feed::busy(cx);
            let shown = swap(self.id, problem.as_ref().map(problem_key), problem.clone(), window, cx);
            let label = problem.as_ref().map_or_else(|| t(cx, "widgets.github.refresh"), |p| retry_label(p, cx));
            let (color, text) = match &shown.value {
                Some(problem) => (look.warn_text(), self.named.then(|| retry_label(problem, cx))),
                None => (look.tertiary(), None),
            };
            let pill = shown.value.is_some();
            let el = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(look.px(5.0))
                .h(look.px(24.0))
                .px(look.px(if text.is_some() { 9.0 } else { 4.5 }))
                .when(pill, |el| el.bg(look.warn().opacity(0.14)))
                .opacity(shown.opacity)
                .child(Turning {
                    id: SharedString::from(format!("{}:turn", self.id)).into(),
                    look: look.clone(),
                    glyph: "rerun",
                    size: 15.0,
                    color,
                    turning: busy,
                })
                .children(text.map(|text| look.text(text, 11.0, color).font_weight(look.semibold())));
            let act = move |cx: &mut App| match &problem {
                Some(problem) => retry(problem, cx),
                None => feed::refresh_now(cx),
            };
            control(
                el,
                SharedString::from(format!("{}:go", self.id)),
                look,
                look.theme.radius_control(),
                label,
                act,
                window,
                cx,
            )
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
