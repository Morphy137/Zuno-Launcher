//! The dock well (who waits for me, how CI is doing) and the preview that opens under it. The dock
//! places both (`dock::github`).

use std::rc::Rc;

use zuno_core::{
    github::model::{CheckState, Ci, Pr, Review},
    net::time::unix_now,
    tokens::sizes,
    widgets::{WidgetKind, github::DockShows},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{plural, t, t_with},
    style::Feedback as _,
    theme::hsla,
};

use super::{
    feed::{self, Target},
    parts,
};
use crate::{
    state::Store,
    widgets::kinds::netui::{self, Figure, Look, Stack, avatar, avatar_stack, icon},
};

pub const PREVIEW_W: f32 = sizes::preview::NARROW;
const PAD: f32 = sizes::WELL_PAD_X;
const GAP: f32 = sizes::WELL_GAP_TIGHT;
const MARK: f32 = 16.0;
const AVATAR: f32 = 20.0;
const AVATAR_STEP: f32 = 14.0;
const BARS_W: f32 = 36.0;
const BUTTON: f32 = 20.0;
/// The reviews column (`3 to review`, `#123 · #456`) and the CI column (bars, `2 failing`).
const LEFT_W: f32 = 74.0;
const RIGHT_W: f32 = 48.0;
/// Reviewers' avatars the well shows at most.
const AVATARS: usize = 2;

/// The well's width for what it shows (a setting); CI-only mode includes the re-run button slot
/// only while a check is failing so passing states never leave a trailing void.
pub fn width(dock: DockShows, has_failing: bool) -> f32 {
    let reviews = PAD + MARK + GAP + AVATAR + AVATAR_STEP * (AVATARS - 1) as f32 + GAP + LEFT_W;
    let ci_button = if has_failing { GAP + BUTTON } else { 0.0 };
    match dock {
        DockShows::Reviews => reviews + PAD,
        DockShows::Ci => PAD + MARK + GAP + RIGHT_W + ci_button + PAD,
        _ => reviews + GAP + 1.0 + GAP + RIGHT_W + GAP + BUTTON + PAD,
    }
}
/// Rows a preview section shows at most.
const ROWS: usize = 3;

/// The well exists while the widget is enabled in the dock.
pub fn shows(cx: &App) -> bool {
    Store::of(cx).config.widget_in_dock(WidgetKind::Github)
}

/// What the well says, computed once so that measuring and drawing agree.
pub struct Summary {
    /// The well's width, from the settings.
    width: f32,
    avatars: Vec<String>,
    /// Bold line and the small one under it.
    left: Option<(SharedString, SharedString)>,
    /// Text under the CI bars and whether something fails.
    right: Option<(SharedString, bool)>,
    /// `(failing, running, passing)` of my pull requests.
    ci: (usize, usize, usize),
    failing: Option<(String, String)>,
    /// The data is old.
    stale: bool,
}

pub fn summary(cx: &App) -> Summary {
    let dock = Store::of(cx).config.github().map(|s| s.dock).unwrap_or_default();
    let Some(data) = feed::data(cx) else {
        let sub = feed::problem(cx).map_or_else(|| t(cx, "widgets.github.loading"), |_| t(cx, "widgets.github.signIn"));
        return Summary {
            width: width(dock, false),
            avatars: Vec::new(),
            left: Some((t(cx, "widgets.kind.github"), sub)),
            right: None,
            ci: (0, 0, 0),
            failing: None,
            stale: feed::problem(cx).is_some(),
        };
    };
    let snapshot = &data.snapshot;
    let (passing, running, failing) = snapshot.ci_counts();
    let reviews = dock != DockShows::Ci;
    let ci = dock != DockShows::Reviews && passing + running + failing > 0;
    let numbers: Vec<String> = snapshot.reviews.iter().take(2).map(|p| format!("#{}", p.number)).collect();
    let left = reviews.then(|| {
        (
            plural(cx, "widgets.github.toReview", snapshot.reviews.len() as u64, &[]),
            if numbers.is_empty() {
                t_with(cx, "widgets.github.summaryOpen", &[("count", &snapshot.mine.len())])
            } else {
                numbers.join(" · ").into()
            },
        )
    });
    let right = ci.then(|| {
        let (key, count) = if failing > 0 {
            ("widgets.github.failing", failing)
        } else if running > 0 {
            ("widgets.github.running", running)
        } else {
            ("widgets.github.passing", passing)
        };
        (plural(cx, key, count as u64, &[]), failing > 0)
    });
    let failing_pr = ci
        .then(|| snapshot.mine.iter().find(|p| p.ci == Ci::Failing))
        .flatten()
        .map(|p| (p.repo.clone(), p.branch.clone()));
    Summary {
        width: width(dock, failing_pr.is_some()),
        avatars: if reviews { snapshot.reviews.iter().take(2).map(|p| p.author.clone()).collect() } else { Vec::new() },
        left,
        right,
        ci: (failing, running, passing),
        failing: failing_pr,
        stale: feed::stale(cx).is_some(),
    }
}

impl Summary {
    pub fn width(&self) -> f32 {
        self.width
    }

    /// The re-run button's rectangle inside the well (`x, y, w, h`): at its right end.
    pub fn button(&self, height: f32) -> Option<(f32, f32, f32, f32)> {
        self.failing.as_ref().map(|_| (self.width - PAD - BUTTON, (height - BUTTON) / 2.0, BUTTON, BUTTON))
    }

    /// What the re-run button starts again.
    pub fn rerun_target(&self) -> Option<Target> {
        self.failing.clone().map(|(repo, branch)| Target::Branch { repo, branch })
    }
}

/// The inside of the well.
pub fn well(theme: Theme, height: f32, summary: &Summary, button_hot: bool) -> Div {
    let look = Look::of(theme);
    let mut row = div()
        .absolute()
        .left_0()
        .top_0()
        .w(look.px(summary.width))
        .h(look.px(height))
        .pl(look.px(PAD))
        .pr(look.px(PAD))
        .flex()
        .items_center()
        .gap(look.px(GAP))
        .child(
            div().relative().flex_none().size(look.px(MARK)).child(icon(&look, "github", MARK, look.primary())).when(
                summary.stale,
                |el| {
                    let ring = hsla(look.theme.tokens().colors.well);
                    let dot = parts::warning_dot(&look, 9.0, ring);
                    el.child(dot.absolute().right(look.px(-3.0)).bottom(look.px(-3.0)))
                },
            ),
        );
    let line = |id: &'static str, text: &SharedString, size: f32, color| Figure {
        id: id.into(),
        look: look.clone(),
        text: text.clone(),
        size,
        color,
        weight: if size > 9.0 { look.semibold() } else { look.theme.regular() },
    };
    if !summary.avatars.is_empty() {
        row = row.child(avatar_stack(
            &look,
            &summary.avatars,
            AVATAR,
            AVATAR_STEP,
            hsla(look.theme.tokens().colors.well),
        ));
    }
    if let Some((big, small)) = &summary.left {
        row = row.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(div().h(look.px(13.0)).child(line("github-well-reviews", big, 11.0, look.primary())))
                .child(div().h(look.px(11.0)).child(line("github-well-numbers", small, 9.0, look.tertiary()))),
        );
    }
    if let Some((text, failing)) = &summary.right {
        if summary.left.is_some() {
            row = row.child(div().flex_none().w(look.px(1.0)).h(look.px(height - 14.0)).bg(look.ink(0.1)));
        }
        let (bad, run, pass) = summary.ci;
        let colors: Vec<_> = [(bad, look.bad()), (run, look.warn()), (pass, look.ok())]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(_, c)| c)
            .collect();
        let color = if *failing { look.bad_text() } else { look.secondary() };
        row = row.child(
            div()
                .when(summary.left.is_none(), |el| el.flex_1().min_w_0())
                .when(summary.left.is_some(), |el| el.flex_none().w(look.px(RIGHT_W)))
                .flex()
                .flex_col()
                .gap(look.px(3.0))
                .child(div().w(look.px(BARS_W)).child(netui::bars(&look, &colors, 3.0, 2.0, 1.5)))
                .child(
                    div()
                        .h(look.px(11.0 + netui::TAIL))
                        .mb(look.px(-netui::TAIL))
                        .overflow_hidden()
                        .child(Figure { weight: look.semibold(), ..line("github-well-ci", text, 9.0, color) }),
                ),
        );
    }
    if summary.failing.is_some() {
        row = row.child(
            div()
                .flex_none()
                .size(look.px(BUTTON))
                .rounded_full()
                .bg(look.bad().opacity(if button_hot { 0.2 } else { 0.1 }))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(&look, "rerun", 13.0, look.bad_text())),
        );
    }
    row
}

fn section(look: &Look, title: SharedString, count: usize) -> Div {
    div()
        .flex()
        .items_center()
        .gap(look.px(6.0))
        .child(look.text(title, 10.0, look.secondary()).font_weight(look.semibold()))
        .child(look.text(count.to_string(), 10.0, look.tertiary()))
        .child(div().flex_1().h(look.px(1.0)).bg(look.ink(0.06)))
}

fn two_lines(look: &Look, title: &str, sub: String) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(look.clipped(title.to_string(), 11.0, look.primary()).font_weight(look.semibold()))
        .child(look.clipped(sub, 9.0, look.tertiary()))
}

/// What the line under a pull request of mine says.
fn state_line(cx: &App, pr: &Pr) -> SharedString {
    let named =
        |state: CheckState| pr.checks.iter().find(|c| c.state == state).map(|c| c.name.clone()).unwrap_or_default();
    match pr.ci {
        Ci::Failing => t_with(cx, "widgets.github.preview.failed", &[("name", &named(CheckState::Failed))]),
        Ci::Running => t_with(cx, "widgets.github.preview.running", &[("name", &named(CheckState::Running))]),
        Ci::Passing if pr.review == Review::Ready => t(cx, "widgets.github.preview.ready"),
        Ci::Passing => t(cx, "widgets.github.preview.passed"),
        Ci::None => t(cx, "widgets.github.preview.none"),
    }
}

/// Height of a pull request in the preview (design px).
const ROW: f32 = 32.0;

fn review_row(look: &Look, pr: &Pr, window: &mut Window, cx: &mut App) -> AnyElement {
    let url = pr.url.clone();
    let row = div()
        .flex()
        .items_center()
        .gap(look.px(8.0))
        .h(look.px(ROW - 2.0))
        .px(look.px(4.0))
        .child(avatar(look, &pr.author, 22.0))
        .child(two_lines(look, &pr.title, format!("{} · {}", pr.reference(), parts::age(cx, unix_now(), pr.updated))))
        .child(parts::squares(look, pr.additions, pr.deletions, 5.0))
        .child(Glyph::new("arrowUpRight").size(12.0 * look.scale()).color(look.info()));
    let id = SharedString::from(format!("github-preview-review:{}", pr.id));
    let radius = look.theme.radius_control();
    netui::control(row, id, look, radius, pr.title.clone(), move |_| netui::open(url.clone()), window, cx)
        .into_any_element()
}

fn my_row(look: &Look, pr: &Pr, window: &mut Window, cx: &mut App) -> AnyElement {
    let url = pr.url.clone();
    let action_url = pr.url.clone();
    let ready = pr.ci == Ci::Passing && pr.review == Review::Ready;
    let target = (pr.ci == Ci::Failing).then(|| Target::Branch { repo: pr.repo.clone(), branch: pr.branch.clone() });
    let glyph = if target.is_some() {
        icon(look, "rerun", 13.0, look.bad_text())
    } else if ready {
        icon(look, "merge", 13.0, look.ok_text())
    } else {
        Glyph::new("arrowUpRight").size(12.0 * look.scale()).color(look.secondary()).into_any_element()
    };
    let action = div()
        .id(SharedString::from(format!("github-preview-action:{}", pr.id)))
        .flex_none()
        .size(look.px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(look.px(4.0))
        .pressable(&look.theme)
        .child(glyph)
        // The row under it must not press or open too.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            match &target {
                Some(target) => feed::rerun(target.clone(), cx),
                // Merging stays on the page: it shows the checks and the merge options.
                None => netui::open(action_url.clone()),
            }
        });
    let mark = parts::LiveMark {
        id: SharedString::from(format!("github-preview-mark:{}", pr.id)).into(),
        look: look.clone(),
        state: parts::state_of(pr.ci),
        size: 16.0,
    };
    let row = div()
        .flex()
        .items_center()
        .gap(look.px(8.0))
        .h(look.px(ROW - 2.0))
        .px(look.px(4.0))
        .child(div().flex_none().w(look.px(22.0)).flex().justify_center().child(mark))
        .child(two_lines(
            look,
            &pr.title,
            format!("{} · {}", state_line(cx, pr), parts::age(cx, unix_now(), pr.updated)),
        ))
        .child(parts::dashes(look, &pr.checks, 46.0))
        .child(action);
    let id = SharedString::from(format!("github-preview-mine:{}", pr.id));
    let radius = look.theme.radius_control();
    netui::control(row, id, look, radius, pr.title.clone(), move |_| netui::open(url.clone()), window, cx)
        .into_any_element()
}

type DrawRow = fn(&Look, &Pr, &mut Window, &mut App) -> AnyElement;

fn list(look: &Look, id: &'static str, title: SharedString, prs: &[Pr], draw: DrawRow) -> Div {
    let row_look = look.clone();
    div().flex().flex_col().gap(look.px(3.0)).child(section(look, title, prs.len())).child(
        div().mx(look.px(-4.0)).child(Stack {
            id: id.into(),
            look: look.clone(),
            items: prs.iter().take(ROWS).map(|pr| (pr.id.clone(), pr.clone())).collect(),
            height: ROW,
            draw: Rc::new(move |pr: &Pr, window, cx| draw(&row_look, pr, window, cx)),
        }),
    )
}

/// The preview's content; nothing while there is neither data to list nor a problem to tell.
pub fn preview(theme: &Theme, cx: &App) -> Option<AnyElement> {
    let look = Look::of(theme.clone());
    let data = feed::data(cx);
    let problem = feed::problem(cx);
    let (reviews, mine): (&[Pr], &[Pr]) = data.as_ref().map_or((&[], &[]), |d| (&d.snapshot.reviews, &d.snapshot.mine));
    if reviews.is_empty() && mine.is_empty() && problem.is_none() {
        return None;
    }
    let mut body = div().flex().flex_col().gap(look.px(10.0));
    if let Some(problem) = problem {
        let row = div().flex().items_center().gap(look.px(8.0)).h(look.px(24.0));
        body = body.child(if data.is_some() {
            row.justify_between()
                .child(parts::Subtitle {
                    id: "github-preview-stale",
                    look: look.clone(),
                    usual: SharedString::default(),
                })
                .child(parts::Refresh { id: "github-preview-retry", look: look.clone(), named: true })
        } else {
            row.h_auto().child(look.text(parts::problem_text(&problem, cx), 11.0, look.secondary()).whitespace_normal())
        });
    }
    if !reviews.is_empty() {
        let title = t(cx, "widgets.github.waitingForYou");
        body = body.child(list(&look, "github-preview-reviews", title, reviews, review_row));
    }
    if !mine.is_empty() {
        body = body.child(list(&look, "github-preview-mine", t(cx, "widgets.github.yourPrs"), mine, my_row));
    }
    Some(body.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_well_widths_and_ci_passing_balance() {
        assert_eq!(width(DockShows::Reviews, false), 152.0);
        assert_eq!(width(DockShows::Ci, false), 86.0);
        assert_eq!(width(DockShows::Ci, true), 112.0);
        assert_eq!(width(DockShows::ReviewsCi, false), 239.0);
        assert_eq!(width(DockShows::ReviewsCi, true), 239.0);
    }
}
