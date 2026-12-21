//! The large desktop card: header with the game filter, the rotating spotlight, one energy tile per
//! game and the agenda by Today / This week / Later.

use zuno_core::widgets::games::{Entry, Game, GameReminders, Region, Schedule, engine::Span};
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ObjectFit,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Toggled, Window,
    div, img, linear_color_stop, linear_gradient, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::{Glyph, ScrollArea},
    i18n::{plural, t, t_with},
    style::{Feedback as _, focus_ring},
    theme::hsla,
};

use super::{
    Now, accent, all_done, bar, check, detail, duration, fraction, game_icon, marks, marks_in, menu_on_right_click,
    short_date, ticker, time_of_day, time_text, type_glyph, type_key, weekday_name,
};
use crate::{
    hub::ui::{self, handler, interactive},
    picture::{self, Fit},
    widgets::TargetMenuAction,
};

const BOLD: FontWeight = FontWeight::BOLD;

pub fn render(
    data: &GameReminders,
    now: &Now<'_>,
    key: &str,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let filter = ticker::filter(key, cx).filter(|id| data.game(id).is_some());
    // A filtered board spotlights that game's own rotation.
    let filtered = filter.as_ref().map(|id| now.only(data, id, key, cx));
    let view = filtered.as_ref().unwrap_or(now);
    let spotlight = view.current().copied();
    let mut out = vec![header(data, now, key, filter.as_deref(), window, cx)];
    if let Some(entry) = spotlight {
        out.push(hero(key, &entry, view.rotation.len(), view.index, now, on_menu, window, cx));
    } else if let Some(game) = view.resting {
        out.push(done_banner(game, window, cx));
    }
    out.extend(energy_tiles(&view.entries, on_menu, window, cx));
    out.extend(agenda(key, &view.entries, now, on_menu, window, cx));
    vec![frame(spotlight.map(|e| e.game).or(view.resting), out, window, cx)]
}

/// The board's own margin inside the card, and the soft wash of the spotlit game's colour behind
/// its top-left corner.
fn frame(game: Option<&Game>, content: Vec<AnyElement>, window: &Window, cx: &App) -> AnyElement {
    let theme = Theme::for_window(window, cx);
    let s = |v: f32| theme.px(v);
    let color = game.map_or_else(|| hsla(theme.tokens().colors.accent), |g| accent(g, theme));
    // The card's own padding, which the wash reaches across.
    let edge = s(-16.0);
    // Square, so the diagonal has faded out before the right and bottom edges.
    let wash = div().absolute().top(edge).left(edge).size(s(260.0)).rounded_tl(s(14.0)).bg(linear_gradient(
        135.0,
        linear_color_stop(color.opacity(0.12), 0.0),
        linear_color_stop(color.opacity(0.0), 0.4),
    ));
    div()
        .relative()
        .w_full()
        .flex_1()
        .h_full()
        .min_h_0()
        .child(wash)
        .child(
            div()
                .relative()
                .w_full()
                .h_full()
                .min_h_0()
                .overflow_hidden()
                .flex()
                .flex_col()
                .gap(s(14.0))
                .p(s(4.0))
                .children(content),
        )
        .into_any_element()
}

/// All-done spotlight banner sharing the exact 112 px height of [`hero`] so switching between
/// active and completed games never shifts the sections below.
fn done_banner(game: &Game, window: &Window, cx: &App) -> AnyElement {
    let theme = Theme::for_window(window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let color = accent(game, theme);
    let stroke = zuno_core::tokens::Rgba::parse(game.accent.as_deref().unwrap_or(""))
        .map_or(c.card_stroke, |a| a.with_opacity(0.15));
    div()
        .flex_none()
        .relative()
        .w_full()
        .h(s(112.0))
        .rounded(s(10.0))
        .bg(hsla(c.card_solid))
        .border_1()
        .border_color(hsla(stroke))
        .overflow_hidden()
        .flex()
        .items_center()
        .px(s(16.0))
        .child(div().absolute().top_0().right_0().h_full().w(s(220.0)).bg(linear_gradient(
            90.0,
            linear_color_stop(color.opacity(0.0), 0.0),
            linear_color_stop(color.opacity(0.12), 1.0),
        )))
        .child(div().relative().w_full().child(all_done(theme, game, 40.0, 16.0, cx)))
        .into_any_element()
}

fn header(
    data: &GameReminders,
    now: &Now<'_>,
    key: &str,
    filter: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let games: Vec<&Game> = data.games.iter().filter(|g| g.reminders.iter().any(|r| r.enabled)).collect();
    let reset = games
        .iter()
        .map(|g| now.clock.next_daily(g.region, g.daily_reset))
        .min()
        .map(|at| time_of_day(&now.clock, at))
        .unwrap_or_default();
    let summary = [
        plural(cx, "games.summary.active", now.entries.len() as u64, &[]),
        plural(cx, "games.summary.games", games.len() as u64, &[]),
        t_with(cx, "games.summary.reset", &[("time", &reset)]),
    ]
    .join(" · ");
    let mut chips = vec![chip(key, None, filter.is_none(), window, cx)];
    chips.extend(games.iter().take(5).map(|g| chip(key, Some(g), filter == Some(g.id.as_str()), window, cx)));
    let theme = Theme::for_window(window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    div()
        .flex_none()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(s(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .child(div().text_size(s(14.0)).font_weight(BOLD).child(t(cx, "widgets.gameReminders")))
                .child(div().text_size(s(10.0)).text_color(hsla(c.text_tertiary)).child(SharedString::from(summary))),
        )
        .child(div().flex().gap(s(4.0)).p(s(2.0)).rounded(s(8.0)).bg(hsla(c.subtle)).children(chips))
        .into_any_element()
}

fn chip(key: &str, game: Option<&Game>, on: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let id: ElementId =
        SharedString::from(format!("games-chip:{key}:{}", game.map_or("all", |g| g.id.as_str()))).into();
    let label: SharedString = match game {
        Some(g) if g.short.is_empty() => g.name.clone().into(),
        Some(g) => g.short.clone().into(),
        None => t(cx, "games.all"),
    };
    let (surface, target) = (key.to_string(), game.map(|g| g.id.clone()));
    let (el, i) = interactive(
        id.clone(),
        game.map_or_else(|| label.clone(), |g| g.name.clone().into()),
        Some(handler(move |_, cx| ticker::set_filter(&surface, target.clone(), cx))),
        window,
        cx,
    );
    let theme = Theme::for_window(window, cx).clone();
    let icon = match game {
        Some(g) => game_icon(&theme, g, 18.0, 5.0, cx),
        None => div()
            .size(theme.px(18.0))
            .flex()
            .items_center()
            .justify_center()
            .child(Glyph::new("widgetsLine").size(13.0).color(hsla(theme.tokens().colors.text_secondary)))
            .into_any_element(),
    };
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let el = el
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .h(s(24.0))
        .flex()
        .items_center()
        .gap(s(5.0))
        .pl(s(3.0))
        .pr(s(8.0))
        .rounded(s(6.0))
        .text_size(s(10.0))
        .font_weight(theme.semibold())
        .map(|el| {
            if on {
                el.bg(hsla(c.card_solid)).shadow(theme.shadows(&theme.tokens().shadows.card))
            } else {
                el.text_color(hsla(c.text_secondary)).pressable(&theme)
            }
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon)
        .child(label)
        .when(i.ring, |el| el.child(focus_ring(&theme, s(6.0), 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn hero(
    key: &str,
    entry: &Entry<'_>,
    count: usize,
    index: usize,
    now: &Now<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let id = super::row_id("games-spotlight", key, entry);
    let done = check(&theme, &format!("{key}:hero"), entry, 20.0, (28.0, 28.0), true, window, cx);
    let icon = game_icon(&theme, entry.game, 40.0, 10.0, cx);
    let kind = SharedString::from(format!("{} · {}", entry.game.name, t(cx, type_key(&entry.reminder.schedule))));
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let color = accent(entry.game, &theme);
    let value: AnyElement = match entry.energy.filter(|_| !entry.done) {
        Some(e) => {
            let state: SharedString = if e.full() {
                t_with(cx, "games.fullSince", &[("time", &time_of_day(&now.clock, e.full_at))])
            } else {
                t_with(cx, "games.fullIn", &[("time", &duration(cx, entry.remaining))])
            };
            div()
                .flex()
                .items_baseline()
                .gap(s(6.0))
                .child(div().text_size(s(20.0)).font_weight(BOLD).child(e.value.to_string()))
                .child(div().text_size(s(11.0)).text_color(hsla(c.text_tertiary)).child(format!("/ {}", e.cap)))
                .child(
                    div()
                        .text_size(s(10.0))
                        .font_weight(BOLD)
                        .text_color(hsla(if e.full() { c.warning } else { c.text_secondary }))
                        .child(state),
                )
                .when(e.stored > 0, |el| {
                    el.child(div().text_size(s(10.0)).text_color(hsla(c.text_secondary)).child(SharedString::from(
                        format!("· {}", t_with(cx, "games.stored", &[("count", &e.stored)])),
                    )))
                })
                .into_any_element()
        }
        None => div()
            .flex()
            .items_baseline()
            .gap(s(6.0))
            .child(
                div()
                    .text_size(s(20.0))
                    .font_weight(BOLD)
                    .when(entry.done, |el| el.text_color(hsla(c.success)))
                    .child(time_text(cx, entry)),
            )
            .children(detail(cx, entry).map(|d| div().text_size(s(11.0)).text_color(hsla(c.text_tertiary)).child(d)))
            .into_any_element(),
    };
    let banner = entry.game.banner.as_ref().map(std::path::PathBuf::from).filter(|p| p.is_file());
    let surface = hsla(c.card_solid);
    // Over a picture the marks turn white.
    let marks = match &banner {
        Some(_) => {
            let white = hsla(c.text_on_accent);
            marks_in(&theme, count, index, 10.0, 4.0, white, white.opacity(0.5))
        }
        None => marks(&theme, count, index, 10.0, 4.0),
    };
    let stroke = zuno_core::tokens::Rgba::parse(entry.game.accent.as_deref().unwrap_or(""))
        .map_or(c.card_stroke, |a| a.with_opacity(0.15));
    let art = div().absolute().top_0().right_0().h_full().w(s(260.0)).map(|el| match banner {
        Some(path) => el
            .child(
                // A picture is never shorter than its width over its ratio, so the box's ratio is given.
                img(picture::file(&path, gpui::size(s(260.0), s(112.0)), Fit::Cover))
                    .aspect_ratio(260.0 / 112.0)
                    .w(s(260.0))
                    .h(s(112.0))
                    .rounded_tr(s(10.0))
                    .rounded_br(s(10.0))
                    .object_fit(ObjectFit::Cover),
            )
            .child(div().absolute().top_0().left_0().size_full().bg(linear_gradient(
                90.0,
                linear_color_stop(surface, 0.1),
                linear_color_stop(surface.opacity(0.0), 0.8),
            ))),
        // No art picked: the game's own colour washes in from the right.
        None => el.rounded_tr(s(10.0)).rounded_br(s(10.0)).bg(linear_gradient(
            90.0,
            linear_color_stop(color.opacity(0.0), 0.0),
            linear_color_stop(color.opacity(0.16), 1.0),
        )),
    });
    let hero = div()
        .id(id)
        .flex_none()
        .relative()
        .w_full()
        .h(s(112.0))
        .rounded(s(10.0))
        .bg(surface)
        .child(art)
        .child(
            div()
                .absolute()
                .left(s(14.0))
                .right(s(14.0))
                .top(s(14.0))
                .flex()
                .items_center()
                .gap(s(12.0))
                .child(div().flex_none().p(s(2.0)).rounded(s(12.0)).bg(hsla(c.text_on_accent)).child(icon))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(s(1.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(s(5.0))
                                .child(Glyph::new(type_glyph(&entry.reminder.schedule)).size(11.0).color(color))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(s(10.0))
                                        .font_weight(theme.semibold())
                                        .text_color(hsla(c.text_secondary))
                                        .child(kind),
                                ),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(s(16.0))
                                .font_weight(BOLD)
                                .child(SharedString::from(entry.reminder.name.clone())),
                        )
                        .child(value),
                ),
        )
        .child(div().absolute().left(s(14.0)).right(s(14.0)).bottom(s(11.0)).child(bar(
            &theme,
            fraction(entry),
            3.0,
            color,
        )))
        .child(div().absolute().top(s(14.0)).right(s(14.0)).child(marks))
        // Drawn over the picture so the outline closes all around.
        .child(div().absolute().top_0().left_0().size_full().rounded(s(10.0)).border_1().border_color(hsla(stroke)))
        .child(div().absolute().top(s(42.0)).right(s(14.0)).child(done))
        .veiled(SharedString::from(format!("games-spotlight:{key}")), s(10.0), &theme);
    menu_on_right_click(hero, entry, on_menu).into_any_element()
}

/// One tile per game with an energy reminder, up to four.
fn energy_tiles(
    entries: &[Entry<'_>],
    on_menu: &TargetMenuAction,
    window: &Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let mut games: Vec<&str> = Vec::new();
    let tiles: Vec<AnyElement> = entries
        .iter()
        .filter_map(|e| e.energy.map(|energy| (e, energy)))
        .filter(|(e, _)| {
            let new = !games.contains(&e.game.id.as_str());
            games.push(&e.game.id);
            new
        })
        .take(4)
        .map(|(entry, energy)| {
            let theme = Theme::for_window(window, cx);
            let icon = game_icon(theme, entry.game, 18.0, 5.0, cx);
            let state: SharedString = if energy.full() {
                t(cx, "games.fullNow")
            } else {
                t_with(cx, "games.fullIn", &[("time", &duration(cx, entry.remaining))])
            };
            let c = &theme.tokens().colors;
            let s = |v: f32| theme.px(v);
            let tone = hsla(if energy.full() { c.warning } else { c.text_secondary });
            let tile = div()
                .id(super::row_id("games-energy", "board", entry))
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(s(5.0))
                .p(s(8.0))
                .rounded(s(8.0))
                .bg(hsla(c.subtle))
                .child(
                    div().flex().items_center().gap(s(6.0)).child(icon).child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(s(2.0))
                            .child(div().text_size(s(12.0)).font_weight(BOLD).child(energy.value.to_string()))
                            .child(
                                div()
                                    .text_size(s(9.0))
                                    .text_color(hsla(c.text_tertiary))
                                    .child(format!("/{}", energy.cap)),
                            ),
                    ),
                )
                .child(bar(theme, energy.fraction(), 2.0, accent(entry.game, theme)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(3.0))
                        .child(
                            Glyph::new(if energy.full() { "warningLine" } else { "clockLine" }).size(10.0).color(tone),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(s(9.0))
                                .font_weight(theme.semibold())
                                .text_color(tone)
                                .child(state),
                        ),
                )
                .veiled(SharedString::from(format!("games-energy:{}", entry.game.id)), s(8.0), theme);
            menu_on_right_click(tile, entry, on_menu).into_any_element()
        })
        .collect();
    (!tiles.is_empty()).then(|| {
        div().flex_none().w_full().flex().gap(Theme::for_window(window, cx).px(8.0)).children(tiles).into_any_element()
    })
}

/// "Daily · 05:00", "Weekly · Mon 04:00", "Every 14 days", "Event · ends Dec 13".
fn schedule_line(cx: &App, entry: &Entry<'_>, now: &Now<'_>) -> SharedString {
    let kind = t(cx, type_key(&entry.reminder.schedule));
    match entry.reminder.schedule {
        Schedule::Daily => format!("{kind} · {}", time_of_day(&now.clock, entry.due)).into(),
        Schedule::Weekly { .. } => {
            let day = engine_weekday(now, entry.due);
            format!("{kind} · {} {}", weekday_name(cx, day), time_of_day(&now.clock, entry.due)).into()
        }
        Schedule::Every { days, .. } => plural(cx, "games.everyDays", u64::from(days), &[]),
        Schedule::Monthly { .. } => t(cx, "games.monthlyPass"),
        Schedule::Event { .. } => {
            let ends = t_with(cx, "games.ends", &[("date", &short_date(cx, &now.clock, entry.due))]);
            format!("{kind} · {ends}").into()
        }
        Schedule::Energy { .. } => kind,
    }
}

fn engine_weekday(now: &Now<'_>, instant: i64) -> i64 {
    zuno_core::widgets::games::time::weekday_of(now.clock.to_wall(Region::Local, instant).div_euclid(86_400))
}

fn agenda(
    key: &str,
    entries: &[Entry<'_>],
    now: &Now<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let mut rows: Vec<AnyElement> = Vec::new();
    for (span, label) in
        [(Span::Today, "games.span.today"), (Span::Week, "games.span.week"), (Span::Later, "games.span.later")]
    {
        let mut in_span: Vec<&Entry<'_>> = entries.iter().filter(|e| e.energy.is_none() && e.span() == span).collect();
        if in_span.is_empty() {
            continue;
        }
        // By time left; completed ones keep their place in the day.
        in_span.sort_by_key(|e| e.remaining);
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        rows.push(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(s(6.0))
                .pt(s(2.0))
                .text_size(s(10.0))
                .child(div().font_weight(BOLD).text_color(hsla(c.text_tertiary)).child(t(cx, label)))
                .child(
                    div()
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_tertiary).opacity(0.7))
                        .child(in_span.len().to_string()),
                )
                .child(div().flex_1().h(s(1.0)).bg(hsla(c.track)))
                .into_any_element(),
        );
        rows.extend(in_span.into_iter().map(|e| agenda_row(key, e, now, on_menu, window, cx)));
    }
    let theme = Theme::for_window(window, cx);
    let s = |v: f32| theme.px(v);
    (!rows.is_empty()).then(|| {
        ScrollArea::new("game-reminders-agenda-scroll")
            .flex_1()
            .min_h_0()
            .mx(s(-4.0))
            .child(
                div().w_full().min_w_0().pl(s(4.0)).pr(s(18.0)).pb(s(2.0)).flex().flex_col().gap(s(6.0)).children(rows),
            )
            .into_any_element()
    })
}

fn agenda_row(
    key: &str,
    entry: &Entry<'_>,
    now: &Now<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let done = check(&theme, &format!("{key}:agenda"), entry, 16.0, (16.0, 16.0), false, window, cx);
    let icon = game_icon(&theme, entry.game, 20.0, 6.0, cx);
    let line = schedule_line(cx, entry, now);
    let progress = detail(cx, entry);
    let time = time_text(cx, entry);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let ink = if entry.done { c.text_tertiary } else { c.text_primary };
    let row = div()
        .id(super::row_id("games-agenda", key, entry))
        .h(s(26.0))
        .flex()
        .items_center()
        .gap(s(8.0))
        .mx(s(-4.0))
        .px(s(4.0))
        .rounded(theme.radius_control())
        .reactive(&theme)
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(5.0))
                        .child(Glyph::new(type_glyph(&entry.reminder.schedule)).size(11.0).color(hsla(if entry.done {
                            c.text_tertiary
                        } else {
                            c.text_secondary
                        })))
                        .child(
                            div()
                                .truncate()
                                .text_size(s(11.0))
                                .line_height(s(14.0))
                                .font_weight(theme.semibold())
                                .text_color(hsla(ink))
                                .child(SharedString::from(entry.reminder.name.clone())),
                        ),
                )
                .child(div().text_size(s(9.0)).line_height(s(12.0)).text_color(hsla(c.text_tertiary)).child(line)),
        )
        .child(
            div()
                .flex_none()
                .w(s(64.0))
                .flex()
                .flex_col()
                .items_end()
                .gap(s(3.0))
                .children(progress.map(|p| {
                    div()
                        .whitespace_nowrap()
                        .text_size(s(9.0))
                        .font_weight(theme.semibold())
                        .text_color(hsla(if entry.done { c.text_tertiary } else { c.text_secondary }))
                        .child(p)
                }))
                .when(!entry.done, |el| el.child(bar(&theme, fraction(entry), 2.0, accent(entry.game, &theme)))),
        )
        .child(
            div()
                .flex_none()
                .w(s(52.0))
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .text_size(s(11.0))
                .font_weight(BOLD)
                .when(entry.done, |el| el.text_color(hsla(c.success)))
                .child(time),
        )
        .child(done);
    menu_on_right_click(row, entry, on_menu).into_any_element()
}
