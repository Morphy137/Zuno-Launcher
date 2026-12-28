//! The panel card at its three heights, the small desktop card and the folded panel's icon.
//!
//! Small is the state of the latest run over the counters. Medium adds its pipeline, what broke and
//! who waits, and Large the pull requests and the contribution graph.

use std::{rc::Rc, sync::Arc};

use zuno_core::{
    github::{
        api::{self, pages},
        model::{CheckState, Contributions, Pr, Run},
        streak,
    },
    net::time::unix_now,
    tokens::sizes::RAIL_TILE,
    widgets::{GithubSettings, WidgetSize},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    components::{Glyph, Tooltip},
    i18n::{plural, t, t_with},
    motion::{Transition, animate, swap},
    theme::hsla,
};

use super::{
    card::contributions,
    feed::{self, Data},
    parts::{self, Tiles},
};
use crate::{
    state::Store,
    widgets::kinds::netui::{self, Figure, Look, OnMenu, Stack, avatar, avatar_stack, icon},
};

/// The latest run's title (or the widget's), what it is of and the refresh button.
fn header(look: &Look, data: &Data, run: Option<&Run>, window: &mut Window, cx: &mut App) -> Div {
    let now = unix_now();
    let (title, sub) = match run {
        Some(run) => (
            run.title.clone(),
            format!(
                "{} · {} · {}",
                run.repo.rsplit('/').next().unwrap_or(&run.repo),
                run.workflow,
                parts::age(cx, now, run.created)
            ),
        ),
        None => {
            let (reviews, mine) = (data.snapshot.reviews.len(), data.snapshot.mine.len());
            let sub = t_with(cx, "widgets.github.summary", &[("reviews", &reviews), ("mine", &mine)]);
            (t(cx, "widgets.kind.github").to_string(), sub.to_string())
        }
    };
    let title = swap("github-title", run.map(|r| r.id), title, window, cx);
    let mark = match run {
        Some(run) => parts::LiveMark { id: "github-run-mark".into(), look: look.clone(), state: run.state, size: 20.0 }
            .into_any_element(),
        None => icon(look, "github", 20.0, look.primary()),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .child(mark)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    look.clipped(title.value, 13.0, look.primary()).font_weight(look.semibold()).opacity(title.opacity),
                )
                .child(parts::Subtitle { id: "github-panel-subtitle", look: look.clone(), usual: sub.into() }),
        )
        .child(div().flex_none().mr(look.px(-4.0)).child(parts::Refresh {
            id: "github-refresh",
            look: look.clone(),
            named: false,
        }))
}

/// Nothing to show yet, and why: the mark (`disc` wide) with a warning, the reason and what to do
/// about it, one under another or (`column` off) beside it.
pub fn blank(look: &Look, disc: f32, column: bool, window: &mut Window, cx: &mut App) -> Div {
    let problem = feed::problem(cx);
    let text_size = match disc {
        84.0.. => 13.0,
        52.0.. => 12.0,
        _ => 11.0,
    };
    let text = problem.as_ref().map_or_else(|| t(cx, "widgets.github.loading"), |p| parts::problem_text(p, cx));
    let mark = div()
        .relative()
        .flex_none()
        .size(look.px(disc))
        .rounded_full()
        .bg(look.ink(0.06))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(look, "github", disc * 0.56, look.secondary()))
        .when(problem.is_some(), |el| {
            let badge = disc * 0.36;
            el.child(
                div()
                    .absolute()
                    .right(look.px(-1.0))
                    .bottom(look.px(-1.0))
                    .size(look.px(badge))
                    .rounded_full()
                    .bg(look.warn())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(look.text("!", (badge * 0.65).round(), netui::text_on_color()).font_weight(look.bold())),
            )
        });
    let words = look
        .text(text, text_size, look.secondary())
        .whitespace_normal()
        .line_clamp(if column { 3 } else { 2 })
        .when(column, |el| el.text_center());
    let button = problem.map(|problem| {
        let label = parts::retry_label(&problem, cx);
        let face = div()
            .flex_none()
            .h(look.px(26.0))
            .px(look.px(14.0))
            .flex()
            .items_center()
            .bg(look.ink(0.07))
            .child(look.text(label.clone(), 11.0, look.primary()).font_weight(look.semibold()));
        netui::control(
            face,
            "github-blank-retry",
            look,
            look.theme.radius_control(),
            label,
            move |cx| parts::retry(&problem, cx),
            window,
            cx,
        )
    });
    let base = div().w_full().flex().items_center().justify_center();
    if column {
        base.flex_col().gap(look.px(disc * 0.19)).px(look.px(disc * 0.28)).child(mark).child(words).children(button)
    } else {
        base.gap(look.px(12.0)).child(mark).child(
            div().flex_1().min_w_0().flex().flex_col().items_start().gap(look.px(6.0)).child(words).children(button),
        )
    }
}

const PAD: f32 = 12.0;
/// What is left of the card's 239 px between its margins.
const INNER: f32 = 215.0;

pub fn panel_card(size: WidgetSize, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let data = feed::data(cx);
    let shown = swap("github-panel-shows", data.is_some(), data, window, cx);
    let content = match (&shown.value, size) {
        (Some(data), WidgetSize::Small) => small(&look, data, window, cx),
        (Some(data), WidgetSize::Medium) => medium(&look, data, window, cx),
        (Some(data), WidgetSize::Large) => large(&look, data, window, cx),
        (None, WidgetSize::Small) => blank(&look, 44.0, false, window, cx),
        (None, WidgetSize::Medium) => blank(&look, 52.0, true, window, cx),
        (None, WidgetSize::Large) => blank(&look, 84.0, true, window, cx),
    };
    let body = content.size_full().opacity(shown.opacity);
    netui::surface(&look, "github-panel-card", 8.0, PAD, true, on_menu, body, window, cx)
}

fn settings(cx: &App) -> GithubSettings {
    Store::of(cx).config.github().cloned().unwrap_or_default()
}

/// The latest run, unless the widget hides it.
fn run_of(data: &Data, settings: &GithubSettings) -> Option<Run> {
    data.run.clone().filter(|r| settings.show_run && !r.jobs.is_empty())
}

fn small(look: &Look, data: &Arc<Data>, window: &mut Window, cx: &mut App) -> Div {
    let settings = settings(cx);
    let ring = parts::CiRing {
        id: "github-panel-ring",
        look: look.clone(),
        counts: data.snapshot.ci_counts(),
        size: 50.0,
        width: 4.5,
        mark: 28.0,
    };
    let stale = feed::stale(cx).map(|(problem, _)| parts::problem_text(&problem, cx));
    let ring = div()
        .id("github-panel-state")
        .relative()
        .flex_none()
        .child(ring)
        .when(stale.is_some(), |el| {
            let card = hsla(look.theme.tokens().colors.card_solid);
            el.child(parts::warning_dot(look, 12.0, card).absolute().right_0().top_0())
        })
        .tooltip(Tooltip::text(stale.unwrap_or_else(|| hint(cx))));
    let run = run_of(data, &settings);
    let key = run.as_ref().map(|r| r.id);
    let shown = swap("github-panel-run", key, run, window, cx);
    let line = div().h(look.px(18.0)).flex().items_center().gap(look.px(6.0)).opacity(shown.opacity);
    let line = match shown.value {
        Some(run) => {
            let age = parts::age(cx, unix_now(), run.created);
            line.child(parts::LiveMark {
                id: "github-panel-run-mark".into(),
                look: look.clone(),
                state: run.state,
                size: 14.0,
            })
            .child(look.clipped(run.title, 12.0, look.primary()).flex_1().font_weight(look.semibold()))
            .child(look.text(age, 10.0, look.tertiary()).flex_none())
        }
        None => {
            let text = parts::waiting_text(cx, data.snapshot.reviews.len());
            line.child(look.clipped(text, 12.0, look.primary()).font_weight(look.semibold()))
        }
    };
    let counters = parts::Counters {
        id: "github-panel-pills",
        look: look.clone(),
        data: data.clone(),
        settings,
        tiles: Tiles::Pill,
    };
    div()
        .flex()
        .items_center()
        .gap(look.px(12.0))
        .child(ring)
        .child(div().flex_1().min_w_0().flex().flex_col().gap(look.px(8.0)).child(line).child(counters))
}

/// The latest run's steps and what broke in it, or the counters.
fn top(look: &Look, data: &Arc<Data>, settings: &GithubSettings, window: &mut Window, cx: &mut App) -> Div {
    let run = run_of(data, settings);
    let shown = swap("github-panel-top", run.is_some(), run, window, cx);
    let run = shown.value;
    let failure = parts::Failure { id: "github-failure", look: look.clone(), run: run.clone(), inline: false };
    let top = match run {
        Some(run) => parts::Pipeline { id: "github-pipeline", look: look.clone(), run, big: false }.into_any_element(),
        // No run to draw: what waits, in numbers.
        None => parts::Counters {
            id: "github-panel-counters",
            look: look.clone(),
            data: data.clone(),
            settings: settings.clone(),
            tiles: Tiles::Bare,
        }
        .into_any_element(),
    };
    div().flex_none().w_full().flex().flex_col().opacity(shown.opacity).child(top).child(failure)
}

fn medium(look: &Look, data: &Arc<Data>, window: &mut Window, cx: &mut App) -> Div {
    let settings = settings(cx);
    // The counters leave room for a pull request.
    let run = run_of(data, &settings);
    let rows = usize::from(run.is_none());
    div()
        .flex()
        .flex_col()
        .justify_between()
        .child(header(look, data, run.as_ref(), window, cx))
        .child(top(look, data, &settings, window, cx))
        .children((rows > 0).then(|| pulls(look, data, &settings, rows)))
        .child(waiting(look, &data.snapshot.reviews, window, cx))
}

fn large(look: &Look, data: &Arc<Data>, window: &mut Window, cx: &mut App) -> Div {
    const ROOM: f32 = 248.0;
    const HEADER: f32 = 34.0;
    const LEAST_GAP: f32 = 9.0;
    let settings = settings(cx);
    let run = run_of(data, &settings);
    let failing = run.as_ref().is_some_and(|r| r.jobs.iter().any(|j| j.state == CheckState::Failed));
    let above = HEADER + if run.is_some() { 54.0 } else { 37.0 } + if failing { 32.0 } else { 0.0 };
    let graph = data.extras.graph.as_ref().filter(|_| settings.show_graph);
    let left = ROOM - above - 2.0 * LEAST_GAP;
    let with_graph = if graph.is_some() { left - 7.0 * STEP - LEAST_GAP } else { left };
    let slots = (with_graph / PULL).floor().max(1.0) as usize;
    let pulls_shown = chosen(data, &settings, slots).len();
    let used = if pulls_shown == 0 { 20.0 } else { pulls_shown as f32 * PULL };
    // What the pull requests leave free makes the squares larger.
    let step = ((left - used - LEAST_GAP) / 7.0).clamp(STEP, 11.0);
    let step = animate("github-panel-step", step, Transition::data(cx), window, cx);
    div()
        .flex()
        .flex_col()
        .justify_between()
        .child(header(look, data, run.as_ref(), window, cx))
        .child(top(look, data, &settings, window, cx))
        .children((pulls_shown > 0).then(|| pulls(look, data, &settings, slots)))
        .children((pulls_shown == 0).then(|| waiting(look, &data.snapshot.reviews, window, cx)))
        .children(graph.map(|graph| activity(look, graph, &settings, step, cx)))
}

/// Height of a pull request of the panel (design px).
const PULL: f32 = 28.0;
/// The least distance between two squares of the graph.
const STEP: f32 = 6.2;

/// The pull requests that fit: who waits for me first, then mine, each list with its share.
fn chosen(data: &Data, settings: &GithubSettings, slots: usize) -> Vec<(bool, Pr)> {
    let list = |on: bool, prs: &[Pr]| if on { prs.to_vec() } else { Vec::new() };
    let reviews = list(settings.show_reviews, &data.snapshot.reviews);
    let mine = list(settings.show_mine, &data.snapshot.mine);
    let (first, second) = share(reviews.len(), mine.len(), slots);
    let reviews = reviews.into_iter().take(first).map(|pr| (true, pr));
    reviews.chain(mine.into_iter().take(second).map(|pr| (false, pr))).collect()
}

/// How many of two lists fit in `slots`: half each, and what one leaves goes to the other.
fn share(first: usize, second: usize, slots: usize) -> (usize, usize) {
    let half = slots.div_ceil(2);
    let a = first.min(half.max(slots.saturating_sub(second)));
    (a, second.min(slots - a))
}

fn pulls(look: &Look, data: &Data, settings: &GithubSettings, slots: usize) -> impl IntoElement + use<> {
    let row_look = look.clone();
    Stack {
        id: "github-panel-pulls".into(),
        look: look.clone(),
        items: chosen(data, settings, slots).into_iter().map(|pr| (pr.1.id.clone(), pr)).collect(),
        height: PULL,
        draw: Rc::new(move |(review, pr): &(bool, Pr), window, cx| {
            pull(&row_look, *review, pr, window, cx).into_any_element()
        }),
    }
}

/// One line: who wrote it and its diff, or how the checks of mine go.
fn pull(look: &Look, review: bool, pr: &Pr, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let lead = if review {
        avatar(look, &pr.author, 20.0).into_any_element()
    } else {
        parts::LiveMark {
            id: SharedString::from(format!("github-panel-mark:{}", pr.id)).into(),
            look: look.clone(),
            state: parts::state_of(pr.ci),
            size: 18.0,
        }
        .into_any_element()
    };
    let end = if review {
        parts::squares(look, pr.additions, pr.deletions, 6.0)
    } else {
        parts::dashes(look, &pr.checks, 34.0)
    };
    let (state, _, _) = parts::review_text(cx, look, pr);
    let tip = if review { pr.author.clone() } else { state.to_string() };
    let tip = format!("{} · {tip} · {}", pr.reference(), parts::age(cx, unix_now(), pr.updated));
    let row = div()
        .h(look.px(PULL - 2.0))
        .mx(look.px(-4.0))
        .px(look.px(4.0))
        .flex()
        .items_center()
        .gap(look.px(8.0))
        .child(div().flex_none().w(look.px(20.0)).flex().justify_center().child(lead))
        .child(look.clipped(pr.title.clone(), 11.0, look.primary()).flex_1())
        .child(end);
    let (url, radius) = (pr.url.clone(), look.theme.radius_control());
    let id = SharedString::from(format!("github-panel-pull:{}", pr.id));
    let label = format!("{} {}", pr.reference(), pr.title);
    netui::control(row, id, look, radius, label, move |_| netui::open(url.clone()), window, cx)
        .tooltip(Tooltip::text(tip))
}

/// The last weeks of contributions with the days in a row.
fn activity(look: &Look, graph: &Contributions, settings: &GithubSettings, step: f32, cx: &App) -> Div {
    const FIGURES: f32 = 54.0;
    let weeks = (((INNER - FIGURES - 10.0) / step) as usize).min(settings.graph.weeks());
    let days = streak::current(graph, api::today());
    let color = if days > 0 { look.ok_text() } else { look.primary() };
    div().flex_none().flex().items_center().justify_between().child(contributions(look, graph, weeks, step)).child(
        div()
            .flex_none()
            .w(look.px(FIGURES))
            .flex()
            .flex_col()
            .items_center()
            .child(Figure {
                id: "github-panel-streak".into(),
                look: look.clone(),
                text: days.to_string().into(),
                size: 20.0,
                color,
                weight: look.bold(),
            })
            .child(look.text(t(cx, "widgets.github.streak"), 9.0, look.tertiary()).whitespace_normal().text_center()),
    )
}

/// The Small desktop card.
pub fn desktop_small_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let body = match feed::data(cx) {
        None => blank(&look, 52.0, true, window, cx),
        Some(data) => medium(&look, &data, window, cx),
    };
    netui::surface(&look, "github-desktop-small-card", 8.0, PAD, true, on_menu, body.size_full(), window, cx)
}

/// Who waits for my review, or that nobody does; it opens the list.
fn waiting(look: &Look, prs: &[Pr], window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let mut names: Vec<String> = Vec::new();
    for pr in prs {
        if !names.contains(&pr.author) {
            names.push(pr.author.clone());
        }
    }
    names.truncate(3);
    let page = pages(&settings(cx)).reviews;
    let (count, label) = (prs.len(), parts::waiting_text(cx, prs.len()));
    let shown = swap("github-waiting-people", names.clone(), (names, label.clone()), window, cx);
    let (names, text) = shown.value;
    let lead = if names.is_empty() {
        icon(look, "passed", 18.0, look.ok())
    } else {
        avatar_stack(look, &names, 20.0, 14.0, hsla(look.theme.tokens().colors.card_solid)).into_any_element()
    };
    let row = div()
        .flex_none()
        .flex()
        .items_center()
        .m(look.px(-4.0))
        .p(look.px(4.0))
        .h(look.px(28.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(look.px(10.0))
                .opacity(shown.opacity)
                .child(lead)
                .child(look.clipped(text, 12.0, if count > 0 { look.primary() } else { look.tertiary() }).flex_1()),
        )
        .child(Glyph::new("chevronRight").size(13.0 * look.scale()).color(look.tertiary()));
    let radius = look.theme.radius_control();
    netui::control(row, "github-waiting", look, radius, label, move |_| netui::open(page.clone()), window, cx)
}

/// The rail's tooltip.
pub fn hint(cx: &App) -> SharedString {
    if let Some(problem) = feed::problem(cx) {
        return parts::problem_text(&problem, cx);
    }
    let Some(data) = feed::data(cx) else { return t(cx, "widgets.kind.github") };
    let (_, running, failing) = data.snapshot.ci_counts();
    let mut parts = vec![plural(cx, "widgets.github.toReview", data.snapshot.reviews.len() as u64, &[]).to_string()];
    if failing > 0 {
        parts.push(plural(cx, "widgets.github.failing", failing as u64, &[]).to_string());
    } else if running > 0 {
        parts.push(plural(cx, "widgets.github.running", running as u64, &[]).to_string());
    }
    parts.join(" · ").into()
}

/// The folded panel's icon: the GitHub mark in a ring of the CI states of my pull requests (red,
/// amber, green), and a badge with the number waiting for my review.
pub fn rail(cx: &mut App) -> Vec<AnyElement> {
    let look = Look::new(cx);
    let data = feed::data(cx);
    let snapshot = data.as_ref().map(|d| &d.snapshot);
    let reviews = snapshot.map_or(0, |s| s.reviews.len());
    let count = Figure {
        id: "github-rail-reviews".into(),
        look: look.clone(),
        text: reviews.to_string().into(),
        size: 10.0,
        color: netui::text_on_color(),
        weight: look.bold(),
    };
    let tile = div()
        .relative()
        .flex_none()
        .child(parts::CiRing {
            id: "github-rail-ring",
            counts: snapshot.map_or((0, 0, 0), |s| s.ci_counts()),
            size: RAIL_TILE,
            width: 3.4,
            mark: 24.0,
            look: look.clone(),
        })
        .when(reviews > 0, |el| {
            el.child(
                div()
                    .absolute()
                    .right_0()
                    .bottom_0()
                    .min_w(look.px(16.0))
                    .h(look.px(16.0))
                    .px(look.px(3.0))
                    .rounded_full()
                    .bg(look.info())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(count),
            )
        })
        // Old data: an amber dot; the tooltip says why.
        .when(feed::stale(cx).is_some(), |el| {
            el.child(
                parts::warning_dot(&look, 11.0, hsla(look.theme.tokens().colors.panel)).absolute().right_0().top_0(),
            )
        });
    vec![tile.into_any_element()]
}

#[cfg(test)]
mod tests {
    use super::share;

    #[test]
    fn a_short_list_leaves_its_rows_to_the_other() {
        assert_eq!(share(5, 5, 3), (2, 1));
        assert_eq!(share(1, 5, 3), (1, 2));
        assert_eq!(share(5, 0, 3), (3, 0));
        assert_eq!(share(0, 1, 3), (0, 1));
    }
}
