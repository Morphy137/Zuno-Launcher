//! The panel card and the folded panel's icon.

use zuno_core::{
    github::{api::pages, model::Pr},
    net::time::unix_now,
    tokens::sizes::RAIL_TILE,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, IntoElement, ParentElement as _, SharedString, Stateful, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    components::Glyph,
    i18n::{plural, t, t_with},
    motion::swap,
    theme::hsla,
};

use super::{
    feed::{self, Data},
    parts,
};
use crate::{
    state::Store,
    widgets::kinds::netui::{self, Figure, Look, OnMenu, avatar_stack, icon},
};

/// The latest run's title (or the widget's), what it is of and the refresh button.
fn header(look: &Look, data: Option<&Data>, id: &'static str, window: &mut Window, cx: &mut App) -> Div {
    let now = unix_now();
    let run = data.and_then(|d| d.run.as_ref());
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
            let (reviews, mine) = data.map_or((0, 0), |d| (d.snapshot.reviews.len(), d.snapshot.mine.len()));
            let sub = match data {
                Some(_) => t_with(cx, "widgets.github.summary", &[("reviews", &reviews), ("mine", &mine)]),
                None if feed::problem(cx).is_some() => SharedString::default(),
                None => t(cx, "widgets.github.loading"),
            };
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
                .child(parts::Subtitle { id, look: look.clone(), usual: sub.into() }),
        )
        .children(data.is_some().then(|| {
            div().flex_none().mr(look.px(-4.0)).child(parts::Refresh {
                id: "github-refresh",
                look: look.clone(),
                named: false,
            })
        }))
}

/// Nothing to show yet, and why: the mark with a warning, the reason and what to do about it.
pub fn blank(look: &Look, big: bool, window: &mut Window, cx: &mut App) -> Div {
    let problem = feed::problem(cx);
    let (disc, text_size) = if big { (84.0, 13.0) } else { (44.0, 11.0) };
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
    let words =
        look.text(text, text_size, look.secondary()).whitespace_normal().line_clamp(3).when(big, |el| el.text_center());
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
            look.px(13.0),
            label,
            move |cx| parts::retry(&problem, cx),
            window,
            cx,
        )
    });
    let base = div().w_full().flex().items_center().justify_center();
    if big {
        base.flex_col().gap(look.px(16.0)).px(look.px(24.0)).child(mark).child(words).children(button)
    } else {
        base.gap(look.px(12.0)).child(mark).child(
            div().flex_1().min_w_0().flex().flex_col().items_start().gap(look.px(6.0)).child(words).children(button),
        )
    }
}

/// The card of the panel: the latest run's pipeline, its error and who is waiting for a review.
pub fn panel_card(
    _size: zuno_core::widgets::WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    card(false, on_menu, window, cx)
}

/// The Small desktop card: same compact layout inside a fixed desktop height.
pub fn desktop_small_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    card(true, on_menu, window, cx)
}

fn card(desktop: bool, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let data = feed::data(cx);
    let id = if desktop { "github-desktop-small-card" } else { "github-panel-card" };
    let gap = look.px(10.0);
    let middle: AnyElement = match &data {
        None => blank(&look, false, window, cx).into_any_element(),
        Some(data) => {
            let run = data.run.clone().filter(|r| !r.jobs.is_empty());
            let failure = parts::Failure { id: "github-failure", look: look.clone(), run: run.clone(), inline: false };
            let top = match run {
                Some(run) => {
                    parts::Pipeline { id: "github-pipeline", look: look.clone(), run, big: false }.into_any_element()
                }
                // No run to draw: what waits, in numbers.
                None => {
                    let settings = Store::of(cx).config.github().cloned().unwrap_or_default();
                    let data = data.clone();
                    parts::Counters { id: "github-panel-counters", look: look.clone(), data, settings, bare: true }
                        .into_any_element()
                }
            };
            div().w_full().flex().flex_col().gap(look.px(8.0)).child(top).child(failure).into_any_element()
        }
    };
    let waiting = data.as_ref().map(|d| waiting(&look, &d.snapshot.reviews, window, cx));
    let header = header(&look, data.as_deref(), "github-panel-subtitle", window, cx);
    let body = div()
        .when(desktop, |el| el.w_full().flex_1().h_full().min_h_0())
        .flex()
        .flex_col()
        .gap(gap)
        .child(header)
        .child(
            div().w_full().flex().flex_col().when(desktop, |el| el.flex_1().min_h_0().justify_center()).child(middle),
        )
        .children(waiting);
    netui::surface(&look, id, 8.0, 12.0, desktop, on_menu, body, window, cx)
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
    let settings = Store::of(cx).config.github().cloned().unwrap_or_default();
    let page = pages(&settings).reviews;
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
