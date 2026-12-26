//! The desktop card (medium and large; small is the panel's card).

use std::rc::Rc;

use zuno_core::{
    github::{
        api,
        model::{Contributions, Pr, Run, compact},
        streak,
    },
    net::time::unix_now,
    widgets::{GithubSettings, WidgetKind, WidgetSize, github::Graph},
};
use zuno_shell::gpui::{
    self, AnyElement, App, Bounds, Div, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _,
    Window, canvas, div, fill, point, prelude::FluentBuilder as _, rgb, size,
};
use zuno_ui::{
    components::{ScrollArea, soft_end},
    i18n::{plural, t, t_with},
    motion::{Transition, animate},
};

use super::{
    feed::{self, Data},
    panel, parts,
};
use crate::widgets::kinds::netui::{self, Figure, Look, OnMenu, Stack, avatar, icon};

pub fn desktop_card(
    settings: &GithubSettings,
    card_size: WidgetSize,
    on_menu: OnMenu,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if card_size == WidgetSize::Small {
        return panel::desktop_small_card(on_menu, window, cx);
    }
    let look = Look::of(zuno_ui::Theme::for_window(window, cx).clone());
    let data = feed::data(cx);
    let large = card_size == WidgetSize::Large;
    let pad = if large { 20.0 } else { 16.0 };
    let header = header(&look, data.as_deref(), cx);
    let content = match &data {
        None => panel::blank(&look, 84.0, true, window, cx).flex_1().min_h_0().pb(look.px(pad)),
        Some(data) => {
            let run = data.run.clone().filter(|r| settings.show_run && !r.jobs.is_empty());
            let lists = div()
                .w_full()
                .min_w_0()
                .px(look.px(pad))
                .pb(look.px(22.0))
                .flex()
                .flex_col()
                .child(reviews(&look, if settings.show_reviews { &data.snapshot.reviews } else { &[] }))
                .child(mine(&look, if settings.show_mine { &data.snapshot.mine } else { &[] }))
                .children(run.map(|run| latest_run(&look, run, window, cx)));
            let graph = data.extras.graph.as_ref().filter(|_| large && settings.show_graph);
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(div().flex_none().w_full().px(look.px(pad)).child(parts::Counters {
                    id: "github-counters",
                    look: look.clone(),
                    data: data.clone(),
                    settings: settings.clone(),
                    tiles: parts::Tiles::Named,
                }))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .flex_1()
                        .min_h_0()
                        .mt(look.px(14.0))
                        .child(ScrollArea::new("github-desktop-scroll").size_full().child(lists))
                        .child(if graph.is_some() {
                            soft_end(&look.theme, 22.0, GRAPH_AT)
                        } else {
                            soft_end(&look.theme, 26.0, 1.0).rounded_b(look.px(look.theme.corners(14.0)))
                        }),
                )
                // Always whole: the lists give it the room.
                .children(graph.map(|graph| {
                    let width = card_size.width_for(WidgetKind::Github) - 2.0 * pad;
                    div()
                        .flex_none()
                        .px(look.px(pad))
                        .pt(look.px(6.0))
                        .pb(look.px(pad))
                        .child(heatmap(&look, graph, settings, width, cx))
                }))
        }
    };
    let body = div()
        .w_full()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(look.px(14.0))
        .pt(look.px(pad))
        .child(div().flex_none().px(look.px(pad)).child(header))
        .child(content);
    netui::surface(&look, "github-desktop-card", 14.0, 0.0, true, on_menu, body, window, cx)
}

/// Where the lists end above the graph, as a share of the card's height.
const GRAPH_AT: f32 = 0.82;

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
        None if feed::problem(cx).is_some() => SharedString::default(),
        None => t(cx, "widgets.github.loading"),
    };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(look.px(12.0))
        .child(parts::CiRing {
            id: "github-header-ring",
            look: look.clone(),
            counts: data.map_or((0, 0, 0), |d| d.snapshot.ci_counts()),
            size: 38.0,
            width: 3.0,
            mark: 24.0,
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(look.text(t(cx, "widgets.kind.github"), 15.0, look.primary()).font_weight(look.bold()))
                .child(parts::Subtitle { id: "github-subtitle", look: look.clone(), usual: sub }),
        )
        .children(data.map(|_| parts::Refresh { id: "github-desktop-refresh", look: look.clone(), named: true }))
}

/// Height of a pull request and of a list's title (design px).
const ROW: f32 = 40.0;
const TITLE: f32 = 22.0;
/// Under a list.
const AFTER: f32 = 10.0;

/// A titled list of pull requests: they come, go and change place, and the whole list opens and
/// closes with its first and last one.
#[derive(IntoElement)]
struct Prs {
    id: &'static str,
    title: &'static str,
    look: Look,
    prs: Vec<Pr>,
    draw: fn(&Look, &Pr, &mut Window, &mut App) -> Div,
}

impl RenderOnce for Prs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, title, look, prs, draw } = self;
        let name = |piece: &str| SharedString::from(format!("{id}:{piece}"));
        let open = f32::from(u8::from(!prs.is_empty()));
        let open = animate(name("open"), open, Transition::data(cx), window, cx);
        let tall = animate(name("tall"), prs.len() as f32, Transition::data(cx), window, cx);
        let count = Figure {
            id: name("count").into(),
            look: look.clone(),
            text: prs.len().to_string().into(),
            size: 11.0,
            color: look.tertiary(),
            weight: look.semibold(),
        };
        let head = div()
            .h(look.px(TITLE))
            .flex()
            .items_center()
            .gap(look.px(8.0))
            .child(look.text(t(cx, title), 11.0, look.secondary()).font_weight(look.semibold()))
            .child(count)
            .child(div().flex_1().h(look.px(1.0)).bg(look.ink(0.06)));
        let row_look = look.clone();
        let rows = Stack {
            id: name("rows").into(),
            look: look.clone(),
            items: prs.into_iter().map(|pr| (pr.id.clone(), pr)).collect(),
            height: ROW,
            draw: Rc::new(move |pr: &Pr, window, cx| {
                let look = &row_look;
                let url = pr.url.clone();
                let label = format!("{} {}", pr.reference(), pr.title);
                let row = draw(look, pr, window, cx).h(look.px(ROW - 2.0)).px(look.px(6.0));
                let id = SharedString::from(format!("{id}:{}", pr.id));
                let radius = look.theme.radius_control();
                netui::control(row, id, look, radius, label, move |_| netui::open(url.clone()), window, cx)
                    .into_any_element()
            }),
        };
        // The rows' hover reaches a little past the text on both sides.
        div()
            .flex_none()
            .mx(look.px(-6.0))
            .h(look.px((TITLE + tall * ROW + AFTER) * open))
            .overflow_hidden()
            .opacity(open)
            .child(div().px(look.px(6.0)).child(head))
            .child(rows)
    }
}

fn two_lines(look: &Look, title: &str, sub: Div) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(look.clipped(title.to_string(), 13.0, look.primary()).font_weight(look.semibold()))
        .child(sub)
}

fn reviews(look: &Look, prs: &[Pr]) -> Prs {
    let draw = |look: &Look, pr: &Pr, _: &mut Window, cx: &mut App| {
        let sub = format!("{} · {} · {}", pr.reference(), pr.author, parts::age(cx, unix_now(), pr.updated));
        div()
            .flex()
            .items_center()
            .gap(look.px(10.0))
            .child(avatar(look, &pr.author, 28.0))
            .child(two_lines(look, &pr.title, look.clipped(sub, 10.0, look.tertiary())))
            .when(pr.comments > 0, |el| {
                el.child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(look.px(4.0))
                        .child(icon(look, "comment", 12.0, look.tertiary()))
                        .child(look.text(pr.comments.to_string(), 11.0, look.secondary())),
                )
            })
            .child(
                div()
                    .flex_none()
                    .w(look.px(62.0))
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(look.px(3.0))
                    .child(
                        div()
                            .flex()
                            .gap(look.px(5.0))
                            .child(
                                look.text(format!("+{}", compact(pr.additions)), 10.0, look.ok_text())
                                    .font_weight(look.semibold()),
                            )
                            .child(
                                look.text(format!("−{}", compact(pr.deletions)), 10.0, look.bad_text())
                                    .font_weight(look.semibold()),
                            ),
                    )
                    .child(parts::squares(look, pr.additions, pr.deletions, 6.0)),
            )
    };
    Prs { id: "github-reviews", title: "widgets.github.needsReview", look: look.clone(), prs: prs.to_vec(), draw }
}

fn mine(look: &Look, prs: &[Pr]) -> Prs {
    let draw = |look: &Look, pr: &Pr, _: &mut Window, cx: &mut App| {
        let (text, color, glyph) = parts::review_text(cx, look, pr);
        let mark = parts::LiveMark {
            id: SharedString::from(format!("github-mine-mark:{}", pr.id)).into(),
            look: look.clone(),
            state: parts::state_of(pr.ci),
            size: 22.0,
        };
        let sub =
            div().flex().items_center().gap(look.px(4.0)).child(icon(look, "branch", 11.0, look.tertiary())).child(
                look.clipped(
                    format!("{} · {}", pr.branch, parts::age(cx, unix_now(), pr.updated)),
                    10.0,
                    look.tertiary(),
                ),
            );
        div()
            .flex()
            .items_center()
            .gap(look.px(10.0))
            .child(div().flex_none().w(look.px(28.0)).flex().justify_center().child(mark))
            .child(two_lines(look, &pr.title, sub))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(look.px(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(look.px(4.0))
                            .child(icon(look, glyph, 12.0, color))
                            .child(look.text(text, 10.0, color).font_weight(look.semibold())),
                    )
                    .child(parts::dashes(look, &pr.checks, 62.0)),
            )
    };
    Prs { id: "github-mine", title: "widgets.github.yourPrs", look: look.clone(), prs: prs.to_vec(), draw }
}

fn latest_run(look: &Look, run: Run, window: &mut Window, cx: &mut App) -> Div {
    let line = format!("{} · {}", run.title, parts::age(cx, unix_now(), run.created));
    let url = run.url.clone();
    let title = div()
        .h(look.px(TITLE))
        .px(look.px(6.0))
        .flex()
        .items_center()
        .gap(look.px(8.0))
        .child(look.text(t(cx, "widgets.github.latestRun"), 11.0, look.secondary()).font_weight(look.semibold()))
        .child(look.clipped(line.clone(), 11.0, look.tertiary()))
        .child(div().flex_1().min_w(look.px(12.0)).h(look.px(1.0)).bg(look.ink(0.06)));
    let radius = look.theme.radius_control();
    let title = netui::control(title, "github-run", look, radius, line, move |_| netui::open(url.clone()), window, cx)
        .flex_1()
        .min_w_0();
    let failure = parts::Failure { id: "github-run-failure", look: look.clone(), run: Some(run.clone()), inline: true };
    let title = div().ml(look.px(-6.0)).flex().items_center().gap(look.px(2.0)).child(title).child(failure);
    div().flex_none().flex().flex_col().gap(look.px(8.0)).child(title).child(parts::Pipeline {
        id: "github-run-steps",
        look: look.clone(),
        run,
        big: true,
    })
}

/// A column of squares per week, `step` design px apart, the last one this week.
pub fn contributions(look: &Look, graph: &Contributions, weeks: usize, step: f32) -> impl IntoElement + use<> {
    let columns = streak::weeks(graph, api::today(), weeks);
    let max = graph.days.iter().map(|(_, n)| *n).max().unwrap_or(0);
    // GitHub's own greens, for light and for dark surfaces.
    let shades = if look.theme.is_dark() {
        [0x0E4429, 0x006D32, 0x26A641, 0x39D353]
    } else {
        [0x9BE9A8, 0x40C463, 0x30A14E, 0x216E39]
    };
    let cell = step * 0.83;
    let (side, pace) = (look.px(cell), look.px(step));
    let (radius, quiet) = (look.px((cell * 0.22).max(1.0)), look.ink(0.07));
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (x, week) in columns.iter().enumerate() {
                for (y, count) in week.iter().enumerate() {
                    let Some(count) = count else { continue };
                    let color: Hsla = match streak::level(*count, max) {
                        0 => quiet,
                        level => rgb(shades[level - 1]).into(),
                    };
                    let at = point(bounds.left() + pace * x as f32, bounds.top() + pace * y as f32);
                    window.paint_quad(fill(Bounds::new(at, size(side, side)), color).corner_radii(radius));
                }
            }
        },
    )
    .flex_none()
    .w(look.px(step * weeks as f32))
    .h(look.px(step * 6.0 + cell))
}

/// The contribution squares, as large as `width` allows, with the streak and the total beside them.
fn heatmap(look: &Look, graph: &Contributions, settings: &GithubSettings, width: f32, cx: &App) -> Div {
    const FIGURES: f32 = 112.0;
    const GAP: f32 = 16.0;
    let today = api::today();
    let weeks = settings.graph.weeks();
    let squares = contributions(look, graph, weeks, ((width - FIGURES - GAP) / weeks as f32).min(12.5));
    let key = match settings.graph {
        Graph::Months3 => "months3",
        Graph::Months6 => "months6",
        Graph::Year => "year",
    };
    let days = streak::current(graph, today);
    let figure = |id: &'static str, value: SharedString, name: SharedString, color: Hsla| {
        div()
            .flex()
            .flex_col()
            .child(Figure { id: id.into(), look: look.clone(), text: value, size: 18.0, color, weight: look.bold() })
            .child(look.text(name, 10.0, look.tertiary()).whitespace_normal())
    };
    div().flex().items_center().justify_between().gap(look.px(GAP)).child(squares).child(
        div()
            .flex_none()
            .w(look.px(FIGURES))
            .flex()
            .flex_col()
            .gap(look.px(6.0))
            .child(figure(
                "github-streak",
                plural(cx, "widgets.github.days", u64::from(days), &[]),
                t(cx, "widgets.github.streak"),
                if days > 0 { look.ok_text() } else { look.primary() },
            ))
            .child(figure(
                "github-total",
                streak::total(graph, today, weeks).to_string().into(),
                t(cx, &format!("widgets.github.contributions.{key}")),
                look.primary(),
            )),
    )
}
