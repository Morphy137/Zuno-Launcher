//! The desktop card (medium and large; small is the panel's card).

use zuno_core::{
    github::{
        api,
        model::{CheckState, Ci, Pr, compact},
        streak,
    },
    net::time::unix_now,
    widgets::{GithubSettings, WidgetSize},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, rgb,
};
use zuno_ui::{
    components::ScrollArea,
    i18n::{plural, t, t_with},
    style::Feedback as _,
};

use super::{
    feed::{self, Data, Target},
    panel, parts,
};
use crate::widgets::kinds::netui::{self, Look, OnMenu, avatar, icon};

pub fn desktop_card(
    settings: &GithubSettings,
    size: WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if size == WidgetSize::Small {
        return panel::desktop_small_card(on_menu, window, cx);
    }
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let data = feed::data(cx);
    let large = size == WidgetSize::Large;
    let mut body = div()
        .w_full()
        .flex_1()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap(look.px(14.0))
        .child(header(&look, data.as_deref(), cx));
    match &data {
        None => {
            let text = feed::problem(cx).map_or_else(
                || t(cx, "widgets.github.loading"),
                |p| t(cx, &format!("widgets.github.problem.{}", problem_key(&p))),
            );
            body = body.child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(look.text(text, 12.0, look.tertiary()).whitespace_normal().text_center()),
            );
        }
        Some(data) => {
            body = body.child(kpis(&look, data, settings, cx));
            let mut sections: Vec<AnyElement> = Vec::new();
            if settings.show_reviews && !data.snapshot.reviews.is_empty() {
                sections.push(reviews(&look, &data.snapshot.reviews, cx).into_any_element());
            }
            if settings.show_mine && !data.snapshot.mine.is_empty() {
                sections.push(mine(&look, &data.snapshot.mine, cx).into_any_element());
            }
            if settings.show_run
                && let Some(run) = &data.run
            {
                sections.push(latest_run(&look, run, cx).into_any_element());
            }
            if large
                && settings.show_graph
                && let Some(graph) = &data.extras.graph
            {
                sections.push(heatmap(&look, graph, settings, cx).into_any_element());
            }
            body = body.child(
                ScrollArea::new("github-desktop-scroll").flex_1().min_h_0().ml(look.px(-4.0)).mr(look.px(-14.0)).child(
                    div()
                        .w_full()
                        .min_w_0()
                        .pl(look.px(4.0))
                        .pr(look.px(16.0))
                        .flex()
                        .flex_col()
                        .gap(look.px(14.0))
                        .children(sections),
                ),
            );
        }
    }
    netui::surface(&look, "github-desktop-card", 14.0, if large { 20.0 } else { 16.0 }, true, on_menu, body, window, cx)
}

fn problem_key(problem: &feed::Problem) -> &'static str {
    use feed::Problem::*;
    match problem {
        NoToken => "noToken",
        Unauthorized => "unauthorized",
        Forbidden => "forbidden",
        Limited => "limited",
        Offline => "offline",
        Other(_) => "other",
    }
}

fn header(look: &Look, data: Option<&Data>, cx: &App) -> Div {
    let sub = match data {
        Some(data) => {
            let repos = data.extras.repos.iter().filter(|r| !r.contributed).count();
            let when = parts::age(cx, unix_now(), data.snapshot.fetched);
            t_with(
                cx,
                "widgets.github.updated",
                &[("repos", &plural(cx, "widgets.github.repos", repos as u64, &[])), ("when", &when)],
            )
        }
        None => t(cx, "widgets.github.loading"),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(12.0))
        .child(icon(look, "github", 34.0, look.primary()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(look.text(t(cx, "widgets.kind.github"), 15.0, look.primary()).font_weight(look.bold()))
                .child(look.clipped(sub, 10.0, look.tertiary())),
        )
        .child(
            div()
                .id("github-desktop-refresh")
                .m(look.px(-3.0))
                .p(look.px(3.0))
                .rounded(look.theme.radius_control())
                .pressable(&look.theme)
                .child(icon(look, "rerun", 15.0, look.tertiary()))
                .on_click(|_, _, cx| feed::refresh_now(cx)),
        )
}

/// The four numbers: to review, my pull requests, CI failing, issues assigned.
fn kpis(look: &Look, data: &Data, settings: &GithubSettings, cx: &App) -> Div {
    let (_, _, failing) = data.snapshot.ci_counts();
    let tile = |glyph: &'static str, color, value: usize, key: &str| {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(look.px(2.0))
            .p(look.px(10.0))
            .rounded(look.px(8.0))
            .bg(look.ink(0.04))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(look.px(6.0))
                    .child(icon(look, glyph, 14.0, color))
                    .child(look.text(value.to_string(), 20.0, look.primary()).font_weight(look.bold())),
            )
            .child(look.clipped(t(cx, key), 11.0, look.tertiary()))
    };
    let mut row = div()
        .flex_none()
        .flex()
        .gap(look.px(8.0))
        .child(tile("eye", look.info(), data.snapshot.reviews.len(), "widgets.github.kpi.review"))
        .child(tile("merge", rgb(0x8250DF).into(), data.snapshot.mine.len(), "widgets.github.kpi.mine"))
        .child(tile("failed", look.bad(), failing, "widgets.github.kpi.failing"));
    if settings.show_issues {
        row = row.child(tile("issue", look.ok(), data.snapshot.issues as usize, "widgets.github.kpi.issues"));
    }
    row
}

/// A section title with its count and a rule.
fn section(look: &Look, title: SharedString, count: usize) -> Div {
    div()
        .flex()
        .items_center()
        .gap(look.px(8.0))
        .child(look.text(title, 11.0, look.secondary()).font_weight(look.semibold()))
        .child(look.text(count.to_string(), 11.0, look.tertiary()))
        .child(div().flex_1().h(look.px(1.0)).bg(look.ink(0.06)))
}

fn reviews(look: &Look, prs: &[Pr], cx: &App) -> Div {
    let now = unix_now();
    div()
        .flex()
        .flex_col()
        .gap(look.px(4.0))
        .child(section(look, t(cx, "widgets.github.needsReview"), prs.len()))
        .children(prs.iter().enumerate().map(|(i, pr)| {
            let url = pr.url.clone();
            div()
                .id(("github-review", i))
                .flex()
                .items_center()
                .gap(look.px(10.0))
                .mx(look.px(-4.0))
                .px(look.px(4.0))
                .py(look.px(2.0))
                .rounded(look.theme.radius_control())
                .pressable(&look.theme)
                .child(avatar(look, &pr.author, 26.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(look.clipped(pr.title.clone(), 13.0, look.primary()).font_weight(look.semibold()))
                        .child(look.clipped(
                            format!("{} · {} · {}", pr.reference(), pr.author, parts::age(cx, now, pr.updated)),
                            10.0,
                            look.tertiary(),
                        )),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(look.px(4.0))
                        .child(icon(look, "comment", 12.0, look.tertiary()))
                        .child(look.text(pr.comments.to_string(), 11.0, look.secondary())),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .gap(look.px(6.0))
                        .child(
                            look.text(format!("+{}", compact(pr.additions)), 11.0, look.ok_text())
                                .font_weight(look.semibold()),
                        )
                        .child(
                            look.text(format!("−{}", compact(pr.deletions)), 11.0, look.bad_text())
                                .font_weight(look.semibold()),
                        ),
                )
                .child(parts::squares(look, pr.additions, pr.deletions, 6.0))
                .on_click(move |_, _, _| netui::open(url.clone()))
        }))
}

fn mine(look: &Look, prs: &[Pr], cx: &App) -> Div {
    let now = unix_now();
    div().flex().flex_col().gap(look.px(4.0)).child(section(look, t(cx, "widgets.github.yourPrs"), prs.len())).children(
        prs.iter().enumerate().map(|(i, pr)| {
            let url = pr.url.clone();
            let (text, color, glyph) = parts::review_text(cx, look, pr);
            let ci_state = match pr.ci {
                Ci::Passing => CheckState::Passed,
                Ci::Failing => CheckState::Failed,
                Ci::Running => CheckState::Running,
                Ci::None => CheckState::Pending,
            };
            div()
                .id(("github-mine", i))
                .flex()
                .items_center()
                .gap(look.px(10.0))
                .mx(look.px(-4.0))
                .px(look.px(4.0))
                .py(look.px(2.0))
                .rounded(look.theme.radius_control())
                .pressable(&look.theme)
                .child(div().w(look.px(26.0)).flex().justify_center().child(parts::mark(look, ci_state, 22.0)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(look.clipped(pr.title.clone(), 13.0, look.primary()).font_weight(look.semibold()))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(look.px(4.0))
                                .child(icon(look, "branch", 11.0, look.tertiary()))
                                .child(look.clipped(
                                    format!("{} · {}", pr.branch, parts::age(cx, now, pr.updated)),
                                    10.0,
                                    look.tertiary(),
                                )),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(look.px(5.0))
                        .child(icon(look, glyph, 12.0, color))
                        .child(look.text(text, 11.0, color).font_weight(look.semibold())),
                )
                .child(parts::squares(look, pr.additions, pr.deletions, 6.0))
                .on_click(move |_, _, _| netui::open(url.clone()))
        }),
    )
}

fn latest_run(look: &Look, run: &zuno_core::github::model::Run, cx: &App) -> Div {
    let now = unix_now();
    let failed = run.state == CheckState::Failed;
    div()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(look.px(8.0))
                .child(
                    look.text(t(cx, "widgets.github.latestRun"), 11.0, look.secondary()).font_weight(look.semibold()),
                )
                .child(look.clipped(
                    format!("{} · {} · {}", run.title, run.workflow, parts::age(cx, now, run.created)),
                    11.0,
                    look.tertiary(),
                ))
                .child(div().flex_1().h(look.px(1.0)).bg(look.ink(0.06)))
                .when(failed, |el| {
                    el.child(
                        div()
                            .id("github-desktop-rerun")
                            .m(look.px(-3.0))
                            .p(look.px(3.0))
                            .rounded(look.theme.radius_control())
                            .pressable(&look.theme)
                            .flex()
                            .items_center()
                            .gap(look.px(5.0))
                            .child(icon(look, "rerun", 12.0, look.secondary()))
                            .child(
                                look.text(t(cx, "widgets.github.rerun"), 11.0, look.secondary())
                                    .font_weight(look.semibold()),
                            )
                            .on_click(|_, _, cx| feed::rerun(Target::Latest, cx)),
                    )
                }),
        )
        .child(parts::pipeline(look, &run.jobs, true))
}

fn heatmap(look: &Look, graph: &zuno_core::github::model::Contributions, settings: &GithubSettings, cx: &App) -> Div {
    let today = api::today();
    let weeks = settings.graph.weeks();
    let columns = streak::weeks(graph, today, weeks);
    let max = graph.days.iter().map(|(_, n)| *n).max().unwrap_or(0);
    let shades = [rgb(0x9BE9A8), rgb(0x40C463), rgb(0x30A14E), rgb(0x216E39)];
    let cell = 8.0;
    let grid = div().flex().gap(look.px(2.0)).children(columns.iter().map(|week| {
        div().flex().flex_col().gap(look.px(2.0)).children(week.iter().map(|day| {
            let color = match day {
                None => look.ink(0.0),
                Some(n) => match streak::level(*n, max) {
                    0 => look.ink(0.07),
                    l => shades[l - 1].into(),
                },
            };
            div().size(look.px(cell)).rounded(look.px(1.5)).bg(color)
        }))
    }));
    let key = match settings.graph {
        zuno_core::widgets::github::Graph::Months3 => "months3",
        zuno_core::widgets::github::Graph::Months6 => "months6",
        zuno_core::widgets::github::Graph::Year => "year",
    };
    div().flex().items_end().justify_between().gap(look.px(16.0)).child(grid).child(
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(look.px(8.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        look.text(
                            plural(cx, "widgets.github.days", u64::from(streak::current(graph, today)), &[]),
                            18.0,
                            look.primary(),
                        )
                        .font_weight(look.bold()),
                    )
                    .child(look.text(t(cx, "widgets.github.streak"), 10.0, look.tertiary())),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        look.text(streak::total(graph, today, weeks).to_string(), 18.0, look.primary())
                            .font_weight(look.bold()),
                    )
                    .child(look.text(t(cx, &format!("widgets.github.contributions.{key}")), 10.0, look.tertiary())),
            ),
    )
}
