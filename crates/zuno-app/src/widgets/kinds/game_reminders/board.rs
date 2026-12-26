//! The large desktop card: header with the game filter, the rotating spotlight, one energy gauge per
//! game and the agenda by Today / This week / Later.

use std::time::Instant;

use zuno_core::widgets::games::{Entry, Game, GameReminders, Region, Schedule, engine::Span};
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement, MouseButton, ObjectFit,
    ParentElement as _, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Toggled, Window, div, img, linear_color_stop, linear_gradient, point, prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    Theme,
    components::{Glyph, ScrollArea},
    i18n::{plural, t, t_with},
    motion::{Swap, Transition, Tween, animate, child_id, lerp, rows, swap},
    style::{Feedback as _, Numeric as _, focus_ring},
    theme::hsla,
};

use super::{
    super::gauge::{self, Run},
    CREEP, Held, Lead, Now, accent, all_done, check, detail, duration, figure, figure_line, game_icon, marks, marks_in,
    medal, menu_on_right_click, pips, ringed, short_date, sliding, ticker, time_of_day, time_text, type_glyph,
    type_key, weekday_name,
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
    let lead = Lead::of(view);
    let lead = swap(SharedString::from(format!("games-lead:{key}")), lead.key(), lead, window, cx);
    let mut out = vec![header(data, now, key, filter.as_deref(), window, cx)];
    match &lead.value {
        Lead::Reminder(held) => out.push(hero(key, &lead, &held.entry(), view, on_menu, window, cx)),
        Lead::Resting(game) => out.push(done_banner(&lead, game, window, cx)),
        Lead::Empty => {}
    }
    out.extend(energy_tiles(key, filter.as_deref(), &view.entries, on_menu, window, cx));
    out.extend(agenda(key, &view.entries, now, on_menu, window, cx));
    vec![frame(&lead, out, window, cx)]
}

/// The board's own margin inside the card, and the soft wash of the spotlit game's colour behind
/// its top-left corner.
fn frame(lead: &Swap<Lead>, content: Vec<AnyElement>, window: &Window, cx: &App) -> AnyElement {
    let theme = Theme::for_window(window, cx);
    let s = |v: f32| theme.px(v);
    let color = match &lead.value {
        Lead::Reminder(held) => accent(&held.game, theme),
        Lead::Resting(game) => accent(game, theme),
        Lead::Empty => hsla(theme.tokens().colors.accent),
    };
    // The card's own padding, which the wash reaches across.
    let edge = s(-16.0);
    // Square, so the diagonal has faded out before the right and bottom edges.
    let wash = div().absolute().top(edge).left(edge).size(s(260.0)).rounded_tl(s(14.0)).bg(linear_gradient(
        135.0,
        linear_color_stop(color.opacity(0.12 * lead.opacity), 0.0),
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

/// Height of the spotlight, the same for every reminder and once all are done, so the sections
/// below never shift.
const SPOTLIGHT: f32 = 112.0;

/// The still box of the spotlight; what it holds changes inside it.
fn banner(game: &Game, theme: &Theme) -> gpui::Div {
    let c = &theme.tokens().colors;
    let stroke = zuno_core::tokens::Rgba::parse(game.accent.as_deref().unwrap_or(""))
        .map_or(c.card_stroke, |a| a.with_opacity(0.15));
    let outline = div().absolute().top_0().left_0().size_full();
    div()
        .flex_none()
        .relative()
        .w_full()
        .h(theme.px(SPOTLIGHT))
        .rounded(theme.px(10.0))
        .overflow_hidden()
        .bg(hsla(c.card_solid))
        .child(outline.rounded(theme.px(10.0)).border_1().border_color(hsla(stroke)))
}

/// The game's colour washing in from the right.
fn wash(game: &Game, opacity: f32, theme: &Theme) -> gpui::Div {
    let color = accent(game, theme);
    let radius = theme.px(10.0);
    div().absolute().top_0().right_0().h_full().w(theme.px(240.0)).rounded_tr(radius).rounded_br(radius).bg(
        linear_gradient(
            90.0,
            linear_color_stop(color.opacity(0.0), 0.0),
            linear_color_stop(color.opacity(0.16 * opacity), 1.0),
        ),
    )
}

/// The spotlight once everything is completed.
fn done_banner(lead: &Swap<Lead>, game: &Game, window: &Window, cx: &App) -> AnyElement {
    let theme = Theme::for_window(window, cx);
    let done = all_done(theme, game, 64.0, 18.0, cx);
    banner(game, theme)
        .flex()
        .items_center()
        .px(theme.px(20.0))
        .child(wash(game, lead.opacity, theme))
        .child(sliding(lead, theme, done))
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
    let (done, total) = (now.entries.iter().filter(|e| e.done).count(), now.entries.len());
    let share = done as f32 / total.max(1) as f32;
    let share = animate(SharedString::from(format!("games-done:{key}")), share, Transition::data(cx), window, cx);
    let strip = strip(key, &games, filter, window, cx);
    let theme = Theme::for_window(window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    // How much of everything is done, and when the next day starts.
    let figure = |glyph: AnyElement, text: String| div().flex().items_center().gap(s(4.0)).child(glyph).child(text);
    let ring = gauge::ring(theme, 13.0, 2.5, share, hsla(c.success), hsla(c.track));
    let ring = div().relative().flex_none().size(s(13.0)).child(ring).into_any_element();
    let clock = Glyph::new("clockLine").size(12.0).color(hsla(c.text_tertiary)).into_any_element();
    div()
        .flex_none()
        .w_full()
        .h(s(36.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(s(10.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(s(2.0))
                .child(div().truncate().text_size(s(14.0)).font_weight(BOLD).child(t(cx, "widgets.gameReminders")))
                .child(
                    div()
                        .flex()
                        .gap(s(10.0))
                        .text_size(s(10.0))
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_secondary))
                        .numeric()
                        .child(figure(ring, format!("{done}/{total}")))
                        .child(figure(clock, reset)),
                ),
        )
        .child(strip)
        .into_any_element()
}

/// Most of the filter strip seen at once, logical px; the rest scrolls.
const STRIP: f32 = 250.0;
/// A chip that shows only its icon.
const CHIP: f32 = 24.0;

/// Where the filter strip is scrolled to.
struct Strip {
    handle: ScrollHandle,
    /// A move under way, asked for by an arrow or a new filter.
    glide: Option<Tween>,
    selected: usize,
    measured: bool,
}

/// The filter: every game's icon, the chosen one with its name. More games than fit scroll, with
/// an arrow at each side that has more.
fn strip(key: &str, games: &[&Game], filter: Option<&str>, window: &mut Window, cx: &mut App) -> AnyElement {
    let id: ElementId = SharedString::from(format!("games-strip:{key}")).into();
    let mut chips = vec![chip(key, None, filter.is_none(), window, cx)];
    chips.extend(games.iter().map(|g| chip(key, Some(g), filter == Some(g.id.as_str()), window, cx)));
    let selected = filter.and_then(|id| games.iter().position(|g| g.id == id)).map_or(0, |i| i + 1);
    let slow = Transition::data(cx);
    let theme = Theme::for_window(window, cx).clone();
    let s = |v: f32| theme.px(v);
    let state = window.use_keyed_state(child_id(&id, "scroll"), cx, |_, _| Strip {
        handle: ScrollHandle::new(),
        glide: None,
        selected,
        measured: false,
    });
    let now = Instant::now();
    let (handle, more, redraw) = state.update(cx, |strip, _| {
        let (at, max) = (-f32::from(strip.handle.offset().x), f32::from(strip.handle.max_offset().x));
        if std::mem::replace(&mut strip.selected, selected) != selected {
            // The chosen chip comes to the middle, where its name has room to open.
            if let Some(chip) = strip.handle.bounds_for_item(selected) {
                let view = strip.handle.bounds();
                let middle = at + f32::from(chip.center().x - view.center().x);
                strip.glide = glide(at, middle.clamp(0.0, max), slow, now);
            }
        }
        let mut at = at;
        if let Some(tween) = strip.glide {
            at = tween.value_at(now).clamp(0.0, max);
            strip.handle.set_offset(point(px(-at), px(0.0)));
            if !tween.is_running(now) {
                strip.glide = None;
            }
        }
        // What overflows is known only once the first frame has been laid out.
        let redraw = !std::mem::replace(&mut strip.measured, true) || strip.glide.is_some();
        (strip.handle.clone(), (at > 1.0, at < max - 1.0), redraw)
    });
    if redraw {
        zuno_ui::motion::frame(window, cx);
    }
    let mut arrow = |name: &'static str, shown: bool, way: f32| {
        let t = animate(child_id(&id, name), f32::from(u8::from(shown)), Transition::hover(cx), window, cx);
        let state = state.clone();
        (t > 0.0).then(|| {
            let c = &theme.tokens().colors;
            div()
                .id(child_id(&id, if way < 0.0 { "back" } else { "forward" }))
                .absolute()
                .top_0()
                .map(|el| if way < 0.0 { el.left_0() } else { el.right_0() })
                .w(s(18.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(s(8.0))
                .bg(hsla(c.card_solid))
                .shadow(theme.shadows(&theme.tokens().shadows.card))
                .cursor_pointer()
                .opacity(t)
                .child(Glyph::new(name).size(11.0).color(hsla(c.text_secondary)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    state.update(cx, |strip, _| {
                        let (at, max) = (-f32::from(strip.handle.offset().x), f32::from(strip.handle.max_offset().x));
                        let step = f32::from(strip.handle.bounds().size.width) * 0.6;
                        strip.glide = glide(at, (at + way * step).clamp(0.0, max), slow, Instant::now());
                    });
                    window.refresh();
                })
        })
    };
    let (back, forward) = (arrow("chevronLeft", more.0, -1.0), arrow("chevronRight", more.1, 1.0));
    div()
        .relative()
        .flex_none()
        .max_w(s(STRIP))
        .p(s(2.0))
        .rounded(s(8.0))
        .bg(hsla(theme.tokens().colors.subtle))
        .child(div().id(id.clone()).flex().gap(s(3.0)).overflow_x_scroll().track_scroll(&handle).children(chips))
        .children(back)
        .children(forward)
        .into_any_element()
}

/// A scroll from `at` to `to`.
fn glide(at: f32, to: f32, transition: Transition, now: Instant) -> Option<Tween> {
    let mut tween = Tween::settled(at);
    tween.retarget(to, transition, now);
    Some(tween)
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
    let open = animate(child_id(&id, "open"), f32::from(u8::from(on)), Transition::data(cx), window, cx);
    let theme = Theme::for_window(window, cx).clone();
    let icon = match game {
        Some(g) => game_icon(&theme, g, 18.0, 9.0, cx),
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
    let fill = hsla(c.card_solid);
    let el = el
        .relative()
        .flex_none()
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .h(s(CHIP))
        .flex()
        .items_center()
        .px(s(3.0))
        .rounded(s(6.0))
        .text_size(s(10.0))
        .font_weight(theme.semibold())
        .bg(fill.opacity(fill.a * open))
        .when(on, |el| el.shadow(theme.shadows(&theme.tokens().shadows.card)))
        .when(!on, |el| el.pressable(&theme))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon)
        // The name opens beside the icon of the chosen game.
        .when(open > 0.0, |el| {
            el.child(
                div()
                    .max_w(s(lerp(0.0, 92.0, open)))
                    .overflow_hidden()
                    .opacity(open)
                    .child(div().pl(s(5.0)).pr(s(4.0)).truncate().child(label)),
            )
        })
        .when(i.ring, |el| el.child(focus_ring(&theme, s(6.0), 1.0)));
    // The scroll handle finds the chip by this box.
    div().flex_none().child(ui::measure(&id, el, window, cx)).into_any_element()
}

/// What stands under the figure of the spotlight: when the energy is full and what is stored, or
/// the goal, or when it falls.
fn note(entry: &Entry<'_>, now: &Now<'_>, cx: &App) -> SharedString {
    let Some(e) = entry.energy.filter(|_| !entry.done) else {
        return detail(cx, entry).unwrap_or_else(|| schedule_line(cx, entry, now));
    };
    let state = if e.full() {
        t_with(cx, "games.fullSince", &[("time", &time_of_day(&now.clock, e.full_at))])
    } else {
        duration(cx, entry.remaining)
    };
    if e.stored == 0 {
        return state;
    }
    format!("{state} · {}", t_with(cx, "games.stored", &[("count", &e.stored)])).into()
}

/// The spotlight: the reminder whose turn it is, large.
fn hero(
    key: &str,
    lead: &Swap<Lead>,
    entry: &Entry<'_>,
    view: &Now<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let id = super::row_id("games-spotlight", key, entry);
    let place = format!("{key}:hero");
    let done = check(&theme, &place, entry, 24.0, (34.0, 34.0), true, window, cx);
    let medal = medal(&theme, &place, entry, 72.0, window, cx);
    let steps = pips(&theme, &place, entry, window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let color = accent(entry.game, &theme);
    let mut value = figure(&theme, entry, cx);
    // The marks already say how far a goal is.
    value.note = if steps.is_some() { schedule_line(cx, entry, view) } else { note(entry, view, cx) };
    let value = swap(child_id(&id, "figure"), entry.done, value, window, cx);
    let ink = value.value.color.unwrap_or(hsla(c.text_secondary));
    let art = entry.game.banner.as_ref().map(std::path::PathBuf::from).filter(|p| picture::is_file(p));
    let surface = hsla(c.card_solid);
    let (count, index) = (view.rotation.len(), view.index);
    let place = format!("{key}:spotlight");
    // Over a picture the marks turn white.
    let marks = match &art {
        Some(_) => {
            let white = hsla(c.text_on_accent);
            marks_in(&theme, &place, count, index, (12.0, 4.0), (white, white.opacity(0.5)), window, cx)
        }
        None => marks(&theme, &place, count, index, (12.0, 4.0), window, cx),
    };
    let radius = s(10.0);
    let art = match art {
        Some(path) => div()
            .absolute()
            .top_0()
            .right_0()
            .h_full()
            .w(s(260.0))
            .opacity(lead.opacity)
            .child(
                // A picture is never shorter than its width over its ratio, so the box's ratio is given.
                img(picture::file(&path, gpui::size(s(260.0), s(SPOTLIGHT)), Fit::Cover))
                    .aspect_ratio(260.0 / SPOTLIGHT)
                    .w(s(260.0))
                    .h(s(SPOTLIGHT))
                    .rounded_tr(radius)
                    .rounded_br(radius)
                    .object_fit(ObjectFit::Cover),
            )
            .child(div().absolute().top_0().left_0().size_full().bg(linear_gradient(
                90.0,
                linear_color_stop(surface, 0.1),
                linear_color_stop(surface.opacity(0.0), 0.8),
            ))),
        None => wash(entry.game, lead.opacity, &theme),
    };
    let line = |size: f32, height: f32| div().truncate().text_size(s(size)).line_height(s(height));
    let content = div()
        .w_full()
        .flex()
        .items_center()
        .gap(s(14.0))
        .child(medal)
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
                        .child(Glyph::new(type_glyph(&entry.reminder.schedule)).size(11.0).color(color))
                        .child(
                            line(10.0, 14.0)
                                .font_weight(theme.semibold())
                                .text_color(hsla(c.text_secondary))
                                .child(SharedString::from(entry.game.name.clone())),
                        ),
                )
                .child(line(16.0, 23.0).font_weight(BOLD).child(SharedString::from(entry.reminder.name.clone())))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(8.0))
                        .opacity(value.opacity)
                        .child(figure_line(&theme, &value.value, 20.0, window).flex_none().numeric())
                        .children(steps)
                        .child(
                            line(10.0, 14.0)
                                .min_w_0()
                                .font_weight(theme.semibold())
                                .text_color(ink)
                                .child(value.value.note.clone()),
                        ),
                ),
        )
        .child(done);
    let hero = banner(entry.game, &theme)
        .id(id)
        .flex()
        .items_center()
        .px(s(16.0))
        .child(art)
        .child(sliding(lead, &theme, content.into_any_element()))
        .child(div().absolute().top(s(12.0)).right(s(14.0)).child(marks));
    menu_on_right_click(hero, entry, on_menu).into_any_element()
}

/// One gauge per game with an energy reminder, up to four.
fn energy_tiles(
    key: &str,
    filter: Option<&str>,
    entries: &[Entry<'_>],
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let mut held: Vec<Held> = Vec::new();
    for entry in entries.iter().filter(|e| e.energy.is_some()) {
        if held.len() < 4 && !held.iter().any(|h| h.game.id == entry.game.id) {
            held.push(Held::of(entry));
        }
    }
    let id = SharedString::from(format!("games-energies:{key}"));
    // Another filter brings other gauges.
    let tiles = swap(id, filter.map(str::to_string), held, window, cx);
    if tiles.value.is_empty() {
        return None;
    }
    let theme = Theme::for_window(window, cx).clone();
    let gauges: Vec<AnyElement> =
        tiles.value.iter().map(|held| energy_tile(&theme, key, &held.entry(), on_menu, window, cx)).collect();
    let row = div().flex_none().w_full().flex().gap(theme.px(8.0)).opacity(tiles.opacity);
    Some(row.children(gauges).into_any_element())
}

fn energy_tile(
    theme: &Theme,
    key: &str,
    entry: &Entry<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(energy) = entry.energy else { return div().into_any_element() };
    let id = super::row_id("games-energy", key, entry);
    let full = gauge::jump(child_id(&id, "full"), energy.fraction(), CREEP, Transition::data(cx), window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let (color, tone) = if energy.full() {
        (hsla(c.warning), hsla(c.warning))
    } else {
        (accent(entry.game, theme), hsla(c.text_secondary))
    };
    let state = if energy.full() { t(cx, "games.full") } else { duration(cx, entry.remaining) };
    let value = vec![
        Run { text: energy.value.to_string().into(), size: 13.0, weight: BOLD, color: hsla(c.text_primary) },
        Run {
            text: format!("/{}", energy.cap).into(),
            size: 9.0,
            weight: theme.semibold(),
            color: hsla(c.text_tertiary),
        },
    ];
    let tile = div()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .h(s(52.0))
        .flex()
        .items_center()
        .gap(s(8.0))
        .px(s(8.0))
        .rounded(s(8.0))
        .bg(hsla(c.subtle))
        .child(ringed(theme, entry.game, 36.0, full, color, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(gauge::on_baseline(theme, 1.0, value, window).numeric())
                .child(
                    div()
                        .truncate()
                        .text_size(s(9.0))
                        .line_height(s(12.0))
                        .font_weight(theme.semibold())
                        .text_color(tone)
                        .numeric()
                        .child(state),
                ),
        )
        .veiled(SharedString::from(format!("games-energy:{}", entry.game.id)), s(8.0), theme);
    menu_on_right_click(tile, entry, on_menu).into_any_element()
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

/// A line of the agenda.
#[derive(Clone)]
enum Line {
    /// A part of the agenda and how many reminders it has.
    Span(&'static str, usize),
    Reminder(Held),
}

impl Line {
    fn height(&self) -> f32 {
        match self {
            Line::Span(..) => 24.0,
            Line::Reminder(_) => 32.0,
        }
    }

    fn key(&self) -> ticker::Key {
        match self {
            Line::Span(label, _) => (String::new(), label.to_string()),
            Line::Reminder(held) => held.key(),
        }
    }
}

/// Top of what stands at `place`, which is between two lines while it moves.
fn top_of(place: f32, tops: &[f32]) -> f32 {
    let last = tops.len().saturating_sub(1);
    let index = (place.max(0.0) as usize).min(last);
    let (from, to) = (tops[index], tops[(index + 1).min(last)]);
    lerp(from, to, place - index as f32)
}

fn agenda(
    key: &str,
    entries: &[Entry<'_>],
    now: &Now<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let mut lines: Vec<Line> = Vec::new();
    for (span, label) in
        [(Span::Today, "games.span.today"), (Span::Week, "games.span.week"), (Span::Later, "games.span.later")]
    {
        let mut in_span: Vec<&Entry<'_>> = entries.iter().filter(|e| e.energy.is_none() && e.span() == span).collect();
        if in_span.is_empty() {
            continue;
        }
        // By time left; completed ones keep their place in the day.
        in_span.sort_by_key(|e| e.remaining);
        lines.push(Line::Span(label, in_span.len()));
        lines.extend(in_span.into_iter().map(|e| Line::Reminder(Held::of(e))));
    }
    let mut tops = vec![0.0];
    for line in &lines {
        tops.push(tops[tops.len() - 1] + line.height());
    }
    let items = lines.into_iter().map(|line| (line.key(), line)).collect();
    let drawn = rows(SharedString::from(format!("games-agenda:{key}")), items, window, cx);
    if drawn.is_empty() {
        return None;
    }
    let theme = Theme::for_window(window, cx).clone();
    let s = |v: f32| theme.px(v);
    let drawn: Vec<AnyElement> = drawn
        .into_iter()
        .map(|r| {
            let content = match &r.item {
                Line::Span(label, count) => span_line(&theme, label, *count, cx),
                Line::Reminder(held) => agenda_row(key, &held.entry(), now, on_menu, window, cx),
            };
            div()
                .absolute()
                .left_0()
                .w_full()
                .top(s(top_of(r.place, &tops)))
                .h(s(r.item.height()))
                .opacity(r.opacity)
                .child(content)
                .into_any_element()
        })
        .collect();
    let list = div().relative().w_full().h(s(tops[tops.len() - 1])).children(drawn);
    Some(
        ScrollArea::new("game-reminders-agenda-scroll")
            .flex_1()
            .min_h_0()
            .mx(s(-4.0))
            .child(div().w_full().min_w_0().pl(s(4.0)).pr(s(18.0)).pb(s(2.0)).child(list))
            .into_any_element(),
    )
}

fn span_line(theme: &Theme, label: &'static str, count: usize, cx: &App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    div()
        .w_full()
        .h(s(24.0))
        .pt(s(3.0))
        .flex()
        .items_center()
        .gap(s(6.0))
        .text_size(s(10.0))
        .child(div().font_weight(BOLD).text_color(hsla(c.text_tertiary)).child(t(cx, label)))
        .child(
            div().font_weight(theme.semibold()).text_color(hsla(c.text_tertiary).opacity(0.7)).child(count.to_string()),
        )
        .child(div().flex_1().h(s(1.0)).bg(hsla(c.track)))
        .into_any_element()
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
    let place = format!("{key}:agenda");
    let done = check(&theme, &place, entry, 16.0, (22.0, 22.0), false, window, cx);
    let medal = medal(&theme, &place, entry, 26.0, window, cx);
    let faded = animate(
        super::row_id("games-agenda-ink", key, entry),
        if entry.done { 0.55 } else { 1.0 },
        Transition::data(cx),
        window,
        cx,
    );
    let steps = pips(&theme, &place, entry, window, cx);
    let line = schedule_line(cx, entry, now);
    let time = time_text(cx, entry);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    // Goals too long for marks say it in figures.
    let progress = steps.or_else(|| {
        detail(cx, entry).map(|text| {
            div()
                .whitespace_nowrap()
                .text_size(s(9.0))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_secondary))
                .child(text)
                .into_any_element()
        })
    });
    let row = div()
        .id(super::row_id("games-agenda", key, entry))
        .h(s(30.0))
        .flex()
        .items_center()
        .gap(s(9.0))
        .mx(s(-4.0))
        .px(s(4.0))
        .rounded(theme.radius_control())
        .reactive(&theme)
        .child(medal)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .opacity(faded)
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(s(11.0))
                        .line_height(s(16.0))
                        .font_weight(theme.semibold())
                        .child(SharedString::from(entry.reminder.name.clone())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(4.0))
                        .text_size(s(9.0))
                        .line_height(s(12.0))
                        .text_color(hsla(c.text_tertiary))
                        .child(Glyph::new(type_glyph(&entry.reminder.schedule)).size(10.0).color(hsla(c.text_tertiary)))
                        .child(div().min_w_0().truncate().child(line)),
                ),
        )
        .child(div().flex_none().opacity(faded).children(progress))
        .child(
            div()
                .flex_none()
                .w(s(56.0))
                .flex()
                .justify_end()
                .whitespace_nowrap()
                .text_size(s(11.0))
                .font_weight(BOLD)
                .numeric()
                .when(entry.done, |el| el.text_color(hsla(c.success)))
                .child(time),
        )
        .child(done);
    menu_on_right_click(row, entry, on_menu).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::top_of;

    #[test]
    fn lines_of_two_heights_move_smoothly() {
        let tops = [0.0, 20.0, 52.0, 84.0];
        assert_eq!(top_of(0.0, &tops), 0.0);
        assert_eq!(top_of(1.0, &tops), 20.0);
        assert_eq!(top_of(1.5, &tops), 36.0);
        assert_eq!(top_of(3.0, &tops), 84.0);
        // Where a line that left used to be, past the end of the shorter list.
        assert_eq!(top_of(5.0, &tops), 84.0);
    }
}
