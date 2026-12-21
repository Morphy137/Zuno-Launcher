//! The panel card and the folded panel's icon.

use zuno_core::{github::model::CheckState, net::time::unix_now};
use zuno_shell::gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    i18n::{plural, t, t_with},
    style::Feedback as _,
};

use super::{
    feed::{self, Problem, Target},
    parts,
};
use crate::widgets::kinds::netui::{self, Look, OnMenu, avatar_stack, icon};

/// The latest run's header, else a one-line summary.
fn header(look: &Look, cx: &App) -> Div {
    let data = feed::data(cx);
    let now = unix_now();
    let run = data.as_ref().and_then(|d| d.run.as_ref());
    let (mark, title, sub) = match run {
        Some(run) => (
            parts::mark(look, run.state, 18.0),
            run.title.clone(),
            format!(
                "{} · {} · {}",
                run.repo.rsplit('/').next().unwrap_or(&run.repo),
                run.workflow,
                parts::age(cx, now, run.created)
            ),
        ),
        None => {
            let reviews = data.as_ref().map_or(0, |d| d.snapshot.reviews.len());
            let mine = data.as_ref().map_or(0, |d| d.snapshot.mine.len());
            (
                icon(look, "github", 18.0, look.primary()),
                t(cx, "widgets.kind.github").to_string(),
                t_with(cx, "widgets.github.summary", &[("reviews", &reviews), ("mine", &mine)]).to_string(),
            )
        }
    };
    let failed = run.is_some_and(|r| r.state == CheckState::Failed);
    let refresh = div()
        .id("github-refresh")
        .m(look.px(-3.0))
        .p(look.px(3.0))
        .rounded(look.theme.radius_control())
        .pressable(&look.theme)
        .child(icon(look, "rerun", 15.0, if failed { look.bad_text() } else { look.secondary() }))
        .on_click(move |_, _, cx| {
            if failed {
                feed::rerun(Target::Latest, cx);
            } else {
                feed::refresh_now(cx);
            }
        });
    div()
        .flex_none()
        .flex()
        .items_start()
        .gap(look.px(10.0))
        .child(div().pt(look.px(2.0)).child(mark))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(look.clipped(title, 13.0, look.primary()).font_weight(look.semibold()))
                .child(look.clipped(sub, 10.0, look.tertiary())),
        )
        .child(refresh)
}

fn problem_text(problem: &Problem, cx: &App) -> SharedString {
    t(
        cx,
        match problem {
            Problem::NoToken => "widgets.github.problem.noToken",
            Problem::Unauthorized => "widgets.github.problem.unauthorized",
            Problem::Forbidden => "widgets.github.problem.forbidden",
            Problem::Limited => "widgets.github.problem.limited",
            Problem::Offline => "widgets.github.problem.offline",
            Problem::Other(_) => "widgets.github.problem.other",
        },
    )
}

/// The card of the panel: the latest run's pipeline, its error and who is waiting for a review.
pub fn panel_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    card(false, on_menu, window, cx)
}

/// The Small desktop card: same compact layout inside a fixed desktop height.
pub fn desktop_small_card(on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    card(true, on_menu, window, cx)
}

fn card(desktop: bool, on_menu: OnMenu, window: &mut Window, cx: &mut App) -> AnyElement {
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let data = feed::data(cx);
    let problem = feed::problem(cx).filter(|_| data.is_none());
    let id = if desktop { "github-desktop-small-card" } else { "github-panel-card" };
    let mut middle: Vec<AnyElement> = Vec::new();
    let mut center_middle = false;
    if let Some(problem) = problem {
        center_middle = desktop;
        middle.push(
            look.text(problem_text(&problem, cx), 11.0, look.warn_text())
                .whitespace_normal()
                .when(desktop, |el| el.text_center())
                .into_any_element(),
        );
    }
    let mut bottom: Option<Div> = None;
    if let Some(data) = &data {
        if let Some(run) = &data.run {
            middle.push(parts::pipeline(&look, &run.jobs, false).into_any_element());
            if let Some(failure) = run.jobs.iter().find(|j| j.state == CheckState::Failed) {
                let detail =
                    if failure.detail.is_empty() { format!("{} failed", failure.name) } else { failure.detail.clone() };
                middle.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(look.px(6.0))
                        .child(
                            zuno_ui::components::Glyph::new("warningLine")
                                .size(13.0 * look.scale())
                                .color(look.bad_text()),
                        )
                        .child(look.clipped(detail, 11.0, look.bad_text()).flex_1())
                        .into_any_element(),
                );
            }
        }
        let waiting = &data.snapshot.reviews;
        if !waiting.is_empty() {
            let names: Vec<String> = waiting.iter().map(|p| p.author.clone()).take(3).collect();
            bottom = Some(
                div().flex_none().flex().flex_col().gap(look.px(10.0)).child(netui::rule(&look)).child(
                    div()
                        .id("github-waiting")
                        .flex()
                        .items_center()
                        .gap(look.px(10.0))
                        .m(look.px(-4.0))
                        .p(look.px(4.0))
                        .rounded(look.theme.radius_control())
                        .pressable(&look.theme)
                        .child(avatar_stack(&look, &names, 20.0, 12.0, look.ink(0.0)))
                        .child(look.text(parts::waiting_text(cx, waiting.len()), 12.0, look.primary()).flex_1())
                        .child(
                            zuno_ui::components::Glyph::new("chevronRight")
                                .size(13.0 * look.scale())
                                .color(look.tertiary()),
                        )
                        .on_click(|_, _, _| netui::open("https://github.com/pulls/review-requested")),
                ),
            );
        }
    }
    let mut body = div()
        .when(desktop, |el| el.w_full().flex_1().h_full().min_h_0().overflow_hidden())
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .child(header(&look, cx));
    if desktop {
        body = body.child(
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .when(center_middle, |el| el.justify_center())
                .gap(look.px(10.0))
                .children(middle),
        );
    } else {
        body = body.children(middle);
    }
    body = body.children(bottom);
    netui::surface(&look, id, 8.0, 12.0, desktop, on_menu, body, window, cx)
}

/// The rail's tooltip.
pub fn hint(cx: &App) -> SharedString {
    if let Some(problem) = feed::problem(cx).filter(|_| feed::data(cx).is_none()) {
        return problem_text(&problem, cx);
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
    let (pass, run, fail) = snapshot.map_or((0, 0, 0), |s| s.ci_counts());
    let total = (pass + run + fail).max(1) as f32;
    let parts =
        vec![(fail as f32 / total, look.bad()), (run as f32 / total, look.warn()), (pass as f32 / total, look.ok())];
    let reviews = snapshot.map_or(0, |s| s.reviews.len());
    let mut icon_stack = div()
        .relative()
        .flex_none()
        .size(look.px(zuno_core::tokens::sizes::RAIL_TILE))
        .flex()
        .items_center()
        .justify_center()
        .child(netui::ring(&look, zuno_core::tokens::sizes::RAIL_TILE, 3.4, parts, look.ink(0.08)))
        .child(icon(&look, "github", 24.0, look.primary()));
    if reviews > 0 {
        icon_stack = icon_stack.child(
            div()
                .absolute()
                .right(look.px(0.0))
                .bottom(look.px(0.0))
                .min_w(look.px(16.0))
                .h(look.px(16.0))
                .px(look.px(3.0))
                .rounded_full()
                .bg(look.info())
                .flex()
                .items_center()
                .justify_center()
                .child(look.text(reviews.to_string(), 10.0, netui::text_on_color()).font_weight(look.bold())),
        );
    }
    vec![icon_stack.into_any_element()]
}
