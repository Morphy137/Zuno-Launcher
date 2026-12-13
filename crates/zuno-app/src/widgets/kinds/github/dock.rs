//! The dock well (who waits for me, how CI is doing) and the preview that opens under it. The dock
//! places both (`dock::netflyout`).

use zuno_core::{
    github::model::{CheckState, Ci, Pr, Review},
    net::time::unix_now,
    widgets::github::DockShows,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{plural, t, t_with},
    style::Feedback as _,
};

use super::{
    feed::{self, Data, Target},
    parts,
};
use crate::{
    state::Store,
    widgets::kinds::netui::{self, Look, avatar, avatar_stack, icon},
};

pub const PREVIEW_W: f32 = 268.0;
const PAD: f32 = 10.0;
const GAP: f32 = 8.0;
const MARK: f32 = 16.0;
const AVATAR: f32 = 20.0;
const AVATAR_STEP: f32 = 12.0;
const BARS_W: f32 = 40.0;
const BUTTON: f32 = 22.0;
/// Rows a preview section shows at most.
const ROWS: usize = 3;

/// The well exists as long as the widget is placed.
pub fn shows(cx: &App) -> bool {
    Store::of(cx).config.github().is_some()
}

/// What the well says, computed once so that measuring and drawing agree.
pub struct Summary {
    avatars: Vec<String>,
    /// Bold line and the small one under it.
    left: Option<(SharedString, SharedString)>,
    /// Text under the CI bars and whether something fails.
    right: Option<(SharedString, bool)>,
    /// `(failing, running, passing)` of my pull requests.
    ci: (usize, usize, usize),
    failing: Option<(String, String)>,
}

pub fn summary(cx: &App) -> Summary {
    let dock = Store::of(cx).config.github().map(|s| s.dock).unwrap_or_default();
    let Some(data) = feed::data(cx) else {
        let sub = feed::problem(cx).map_or_else(|| t(cx, "widgets.github.loading"), |_| t(cx, "widgets.github.signIn"));
        return Summary {
            avatars: Vec::new(),
            left: Some((t(cx, "widgets.kind.github"), sub)),
            right: None,
            ci: (0, 0, 0),
            failing: None,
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
    Summary {
        avatars: if reviews { snapshot.reviews.iter().take(2).map(|p| p.author.clone()).collect() } else { Vec::new() },
        left,
        right,
        ci: (failing, running, passing),
        failing: ci
            .then(|| snapshot.mine.iter().find(|p| p.ci == Ci::Failing))
            .flatten()
            .map(|p| (p.repo.clone(), p.branch.clone())),
    }
}

impl Summary {
    /// Texts to measure: `(text, size, semibold)`.
    pub fn measurements(&self) -> Vec<(SharedString, f32, bool)> {
        let mut out = Vec::new();
        if let Some((big, small)) = &self.left {
            out.push((big.clone(), 11.0, true));
            out.push((small.clone(), 9.0, false));
        }
        if let Some((text, _)) = &self.right {
            out.push((text.clone(), 9.0, true));
        }
        out
    }

    fn columns(&self, measured: &[f32]) -> (f32, f32) {
        let mut at = measured.iter().copied();
        let mut next = || at.next().unwrap_or(0.0);
        let left = if self.left.is_some() {
            let (big, small) = (next(), next());
            big.max(small).ceil().min(120.0)
        } else {
            0.0
        };
        let right = if self.right.is_some() { next().ceil().max(BARS_W) } else { 0.0 };
        (left, right)
    }

    fn avatars_width(&self) -> f32 {
        match self.avatars.len() {
            0 => 0.0,
            n => AVATAR + AVATAR_STEP * (n - 1) as f32,
        }
    }

    /// The well's width for the measured texts, and where the re-run button sits.
    pub fn width(&self, measured: &[f32]) -> (f32, Option<f32>) {
        let (left, right) = self.columns(measured);
        let mut width = PAD + MARK;
        if !self.avatars.is_empty() {
            width += GAP + self.avatars_width();
        }
        if self.left.is_some() {
            width += GAP + left;
        }
        if self.right.is_some() {
            width += GAP + if self.left.is_some() { 1.0 + GAP } else { 0.0 } + right;
        }
        let button = self.failing.as_ref().map(|_| {
            width += GAP + BUTTON;
            width - BUTTON
        });
        (width + PAD, button)
    }

    /// The re-run button's rectangle inside the well (`x, y, w, h`).
    pub fn button(&self, measured: &[f32], height: f32) -> Option<(f32, f32, f32, f32)> {
        self.width(measured).1.map(|x| (x, (height - BUTTON) / 2.0, BUTTON, BUTTON))
    }

    /// What the re-run button starts again.
    pub fn rerun_target(&self) -> Option<Target> {
        self.failing.clone().map(|(repo, branch)| Target::Branch { repo, branch })
    }
}

/// The inside of the well.
pub fn well(theme: Theme, height: f32, summary: &Summary, measured: &[f32], button_hot: bool) -> Div {
    let look = Look::of(theme);
    let (left_w, right_w) = summary.columns(measured);
    let column = |width: f32| div().flex_none().flex().flex_col().w(look.px(width));
    let mut row = div()
        .absolute()
        .left_0()
        .top_0()
        .h(look.px(height))
        .pl(look.px(PAD))
        .flex()
        .items_center()
        .gap(look.px(GAP))
        .child(icon(&look, "github", MARK, look.primary()));
    if !summary.avatars.is_empty() {
        row = row.child(avatar_stack(&look, &summary.avatars, AVATAR, AVATAR_STEP, look.ink(0.0)));
    }
    if let Some((big, small)) = &summary.left {
        row = row.child(
            column(left_w)
                .child(
                    look.clipped(big.clone(), 11.0, look.primary())
                        .font_weight(look.semibold())
                        .line_height(look.px(13.0)),
                )
                .child(look.clipped(small.clone(), 9.0, look.tertiary()).line_height(look.px(11.0))),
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
            column(right_w)
                .gap(look.px(3.0))
                .child(div().w(look.px(BARS_W)).child(netui::bars(&look, &colors, 3.0, 2.0, 1.5)))
                .child(look.text(text.clone(), 9.0, color).font_weight(look.semibold()).line_height(look.px(11.0))),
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

fn reviews(look: &Look, data: &Data, cx: &App) -> Div {
    let now = unix_now();
    let prs = &data.snapshot.reviews;
    div()
        .flex()
        .flex_col()
        .gap(look.px(2.0))
        .child(section(look, t(cx, "widgets.github.waitingForYou"), prs.len()))
        .children(prs.iter().take(ROWS).enumerate().map(|(i, pr)| {
            let url = pr.url.clone();
            div()
                .id(("github-preview-review", i))
                .flex()
                .items_center()
                .gap(look.px(8.0))
                .mx(look.px(-4.0))
                .px(look.px(4.0))
                .py(look.px(2.0))
                .rounded(look.theme.radius_control())
                .pressable(&look.theme)
                .child(avatar(look, &pr.author, 22.0))
                .child(two_lines(look, &pr.title, format!("{} · {}", pr.reference(), parts::age(cx, now, pr.updated))))
                .child(parts::squares(look, pr.additions, pr.deletions, 5.0))
                .child(Glyph::new("arrowUpRight").size(12.0 * look.scale()).color(look.info()))
                .on_click(move |_, _, _| netui::open(url.clone()))
        }))
}

fn mine(look: &Look, data: &Data, cx: &App) -> Div {
    let now = unix_now();
    let prs = &data.snapshot.mine;
    div().flex().flex_col().gap(look.px(2.0)).child(section(look, t(cx, "widgets.github.yourPrs"), prs.len())).children(
        prs.iter().take(ROWS).enumerate().map(|(i, pr)| {
            let url = pr.url.clone();
            let action_url = pr.url.clone();
            let ready = pr.ci == Ci::Passing && pr.review == Review::Ready;
            let target =
                (pr.ci == Ci::Failing).then(|| Target::Branch { repo: pr.repo.clone(), branch: pr.branch.clone() });
            let glyph = if target.is_some() {
                icon(look, "rerun", 13.0, look.bad_text())
            } else if ready {
                icon(look, "merge", 13.0, look.ok_text())
            } else {
                Glyph::new("arrowUpRight").size(12.0 * look.scale()).color(look.secondary()).into_any_element()
            };
            let action = div()
                .id(("github-preview-action", i))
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
            div()
                .id(("github-preview-mine", i))
                .flex()
                .items_center()
                .gap(look.px(8.0))
                .mx(look.px(-4.0))
                .px(look.px(4.0))
                .py(look.px(2.0))
                .rounded(look.theme.radius_control())
                .pressable(&look.theme)
                .child(
                    div().flex_none().w(look.px(22.0)).flex().justify_center().child(parts::ci_mark(look, pr.ci, 16.0)),
                )
                .child(two_lines(
                    look,
                    &pr.title,
                    format!("{} · {}", state_line(cx, pr), parts::age(cx, now, pr.updated)),
                ))
                .child(parts::dashes(look, &pr.checks, 46.0))
                .child(action)
                .on_click(move |_, _, _| netui::open(url.clone()))
        }),
    )
}

/// The preview's content; nothing while there is no data to list.
pub fn preview(theme: &Theme, cx: &App) -> Option<AnyElement> {
    let data = feed::data(cx)?;
    let look = Look::of(theme.clone());
    let snapshot = &data.snapshot;
    if snapshot.reviews.is_empty() && snapshot.mine.is_empty() {
        return None;
    }
    let mut body = div().flex().flex_col().gap(look.px(10.0));
    if !snapshot.reviews.is_empty() {
        body = body.child(reviews(&look, &data, cx));
    }
    if !snapshot.mine.is_empty() {
        body = body.child(mine(&look, &data, cx));
    }
    Some(body.into_any_element())
}
