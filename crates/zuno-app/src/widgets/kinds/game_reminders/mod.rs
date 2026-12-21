//! Game reminders: the pieces every surface shares (art, bars, the check button, texts), the panel
//! card here, the desktop board in [`board`], the rail icon in [`rail`], the dock well and its
//! preview in [`dock`], notifications in [`alerts`] and the single redraw timer in [`ticker`].

pub mod alerts;
mod board;
pub mod dock;
pub mod rail;
pub mod ticker;

use crate::picture::{self, Fit};
use zuno_core::{
    tokens::Rgba,
    widgets::{
        WidgetSize,
        games::{Clock, Entry, Game, GameReminders, Region, Schedule, engine, time},
    },
};
use zuno_shell::gpui::{
    self, AnyElement, App, BorrowAppContext as _, ElementId, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ObjectFit, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Window, div, img, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    i18n::{t, t_with},
    style::{Feedback as _, Numeric as _, PRESSED_OPACITY, focus_ring, pointer, track_pointer},
    theme::hsla,
};

use crate::{
    app::{HubRequest, Input, Inputs},
    hub::ui::{self, handler, interactive},
    state::Store,
    widgets::{Host, MenuTarget, TargetMenuAction},
};

pub use time::system_clock as clock;

/// Most rotation marks drawn.
const MARKS: usize = 9;
/// Width of a row's time column in em of its text: `88 h 88 m` in bold tabular digits.
const TIME_EM: f32 = 5.6;

/// Edits the widget's data and tells every surface.
pub fn edit(cx: &mut App, f: impl FnOnce(&mut GameReminders) -> bool) {
    let (_, changes) = cx.update_global(|store: &mut Store, _| store.edit(|c| c.game_reminders_mut().map(f)));
    cx.global::<Inputs>().send(Input::StoreEdited(changes));
}

pub fn toggle_complete(cx: &mut App, game: &str, reminder: &str) {
    let clock = clock();
    edit(cx, |data| data.toggle_complete(game, reminder, &clock));
}

/// Shows the widget's settings page, on a reminder when one is named.
pub fn open_settings(cx: &App, target: Option<(String, String)>) {
    cx.global::<Inputs>().send(Input::Hub(HubRequest::GameReminders(target)));
}

/// "1d 13h", "14h 30m", "11d", "18m": time left, to the minute.
pub fn duration(cx: &App, seconds: i64) -> SharedString {
    let minutes = (seconds.max(0) + 59) / 60;
    let (days, hours, mins) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days >= 10 || (days > 0 && hours == 0) {
        t_with(cx, "games.time.d", &[("d", &days)])
    } else if days > 0 {
        t_with(cx, "games.time.dh", &[("d", &days), ("h", &hours)])
    } else if minutes >= 60 {
        t_with(cx, "games.time.hm", &[("h", &hours), ("m", &mins)])
    } else {
        t_with(cx, "games.time.m", &[("m", &mins)])
    }
}

/// `HH:MM` of an instant on the PC's clock.
pub fn time_of_day(clock: &Clock, instant: i64) -> String {
    let seconds = clock.to_wall(Region::Local, instant).rem_euclid(86_400);
    format!("{:02}:{:02}", seconds / 3600, seconds / 60 % 60)
}

/// "Dec 13" on the PC's calendar.
pub fn short_date(cx: &App, clock: &Clock, instant: i64) -> SharedString {
    let date = time::date_of(clock.to_wall(Region::Local, instant).div_euclid(86_400));
    month_day(cx, date.month, date.day)
}

pub fn month_day(cx: &App, month: u32, day: u32) -> SharedString {
    let name = t(cx, &format!("games.month.{month}"));
    t_with(cx, "games.date", &[("month", &name), ("day", &day)])
}

pub fn weekday_name(cx: &App, weekday: i64) -> SharedString {
    t(cx, &format!("games.weekday.{}", weekday.rem_euclid(7)))
}

pub fn type_key(schedule: &Schedule) -> &'static str {
    match schedule {
        Schedule::Energy { .. } => "games.type.energy",
        Schedule::Daily => "games.type.daily",
        Schedule::Weekly { .. } => "games.type.weekly",
        Schedule::Every { .. } => "games.type.every",
        Schedule::Monthly { .. } => "games.type.monthly",
        Schedule::Event { .. } => "games.type.event",
    }
}

pub fn type_glyph(schedule: &Schedule) -> &'static str {
    match schedule {
        Schedule::Energy { .. } => "boltLine",
        Schedule::Daily => "sunLine",
        Schedule::Weekly { .. } => "calendarLine",
        Schedule::Every { .. } => "refreshCircleLine",
        Schedule::Monthly { .. } => "ticketLine",
        Schedule::Event { .. } => "flagLine",
    }
}

/// "2 / 4", "4 / 6 stages", "287 / 300", "Not cleared", "3 days left".
pub fn detail(cx: &App, entry: &Entry<'_>) -> Option<SharedString> {
    if let Some(energy) = entry.energy {
        // Completed energy was spent: the amount would read as nothing done.
        if entry.done {
            return None;
        }
        return Some(format!("{} / {}", energy.value, energy.cap).into());
    }
    if let Some(goal) = &entry.reminder.goal {
        let amount = format!("{} / {}", entry.progress, goal.target);
        return Some(if goal.unit.is_empty() { amount } else { format!("{amount} {}", goal.unit) }.into());
    }
    match entry.reminder.schedule {
        Schedule::Monthly { .. } => {
            let days = (entry.remaining + 86_399) / 86_400;
            Some(zuno_ui::i18n::plural(cx, "games.daysLeft", days as u64, &[]))
        }
        Schedule::Every { .. } if !entry.done => Some(t(cx, "games.notCleared")),
        _ => None,
    }
}

/// How full the reminder's bar is: full once completed, else energy, the goal, or how much of the cycle is gone.
pub fn fraction(entry: &Entry<'_>) -> f32 {
    if entry.done {
        return 1.0;
    }
    if let Some(energy) = entry.energy {
        return energy.fraction();
    }
    if let Some(goal) = &entry.reminder.goal {
        return (entry.progress as f32 / goal.target.max(1) as f32).min(1.0);
    }
    let cycle = match entry.reminder.schedule {
        Schedule::Daily => 86_400,
        Schedule::Weekly { .. } => 7 * 86_400,
        Schedule::Every { days, .. } => i64::from(days) * 86_400,
        Schedule::Monthly { .. } => 30 * 86_400,
        _ => 14 * 86_400,
    };
    (1.0 - entry.remaining as f32 / cycle.max(1) as f32).clamp(0.0, 1.0)
}

/// The time column of a row: the countdown, "Full", or "Done".
pub fn time_text(cx: &App, entry: &Entry<'_>) -> SharedString {
    if entry.done {
        t(cx, "games.done")
    } else if entry.energy.is_some_and(|e| e.full()) {
        t(cx, "games.full")
    } else {
        duration(cx, entry.remaining)
    }
}

pub fn accent(game: &Game, theme: &Theme) -> Hsla {
    game.accent.as_deref().and_then(Rgba::parse).map_or_else(|| hsla(theme.tokens().colors.accent), hsla)
}

/// The icon the installed game ships: the linked catalog app, else one with the game's name.
fn catalog_icon(game: &Game, cx: &App) -> Option<String> {
    let apps = &Store::of(cx).apps;
    let named = || apps.iter().find(|a| a.name.eq_ignore_ascii_case(game.name.trim()));
    let linked = game.app.as_ref().and_then(|id| apps.iter().find(|a| &a.id == id));
    linked.or_else(named).and_then(|a| a.icon.clone())
}

fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(char::to_uppercase).collect()
}

/// A game's icon: the picked image, the installed game's icon, or its initials.
pub fn game_icon(theme: &Theme, game: &Game, size: f32, radius: f32, cx: &App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    if let Some(path) = game.icon.as_ref().map(std::path::PathBuf::from).filter(|p| p.is_file()) {
        return img(picture::file(&path, gpui::size(s(size), s(size)), Fit::Cover))
            .flex_none()
            .aspect_square()
            .size(s(size))
            .rounded(s(radius))
            .object_fit(ObjectFit::Cover)
            .into_any_element();
    }
    if let Some(icon) = catalog_icon(game, cx) {
        return div()
            .flex_none()
            .size(s(size))
            .child(AppIcon::new(ItemKind::App, Some(icon.into())).size(size).circular(radius >= size * 0.5 - 0.1))
            .into_any_element();
    }
    div()
        .flex_none()
        .size(s(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(s(radius))
        .bg(hsla(c.glyph_muted))
        .text_size(s(size * 0.4))
        .font_weight(theme.semibold())
        .text_color(hsla(c.card_solid))
        .child(initials(&game.name))
        .into_any_element()
}

/// A thin straight bar.
pub fn bar(theme: &Theme, fraction: f32, height: f32, color: Hsla) -> AnyElement {
    div()
        .w_full()
        .h(theme.px(height))
        .flex_none()
        .bg(hsla(theme.tokens().colors.track))
        .child(div().h_full().w(zuno_shell::gpui::relative(fraction.clamp(0.0, 1.0))).bg(color))
        .into_any_element()
}

/// The rotation marks: one dash per reminder, the shown one wider.
pub fn marks(theme: &Theme, count: usize, active: usize, wide: f32, narrow: f32) -> AnyElement {
    let c = &theme.tokens().colors;
    marks_in(theme, count, active, wide, narrow, hsla(c.text_primary), hsla(c.stroke_strong))
}

/// [`marks`] in the given colours, for marks drawn over a picture.
pub fn marks_in(theme: &Theme, count: usize, active: usize, wide: f32, narrow: f32, on: Hsla, off: Hsla) -> AnyElement {
    let shown = count.min(MARKS);
    // A long rotation scrolls the marks so the active one stays in view.
    let first = if count > MARKS { active.saturating_sub(MARKS - 1).min(count - MARKS) } else { 0 };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(theme.px(2.0))
        .children((first..first + shown).map(|i| {
            div().w(theme.px(if i == active { wide } else { narrow })).h(theme.px(2.0)).bg(if i == active {
                on
            } else {
                off
            })
        }))
        .into_any_element()
}

/// The complete button: a bare check, green while it is the main action or done.
#[allow(clippy::too_many_arguments)]
pub fn check(
    theme: &Theme,
    key: &str,
    entry: &Entry<'_>,
    size: f32,
    hit: (f32, f32),
    prominent: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: ElementId = SharedString::from(format!("game-check:{key}:{}:{}", entry.game.id, entry.reminder.id)).into();
    let (game, reminder) = (entry.game.id.clone(), entry.reminder.id.clone());
    let label = t_with(
        cx,
        if entry.done {
            "games.action.reopen"
        } else if entry.energy.is_some() {
            "games.action.spent"
        } else {
            "games.action.complete"
        },
        &[("name", &entry.reminder.name)],
    );
    let (el, i) =
        interactive(id.clone(), label, Some(handler(move |_, cx| toggle_complete(cx, &game, &reminder))), window, cx);
    let c = &theme.tokens().colors;
    let color = if entry.done || prominent {
        hsla(c.success)
    } else {
        zuno_ui::style::mix(hsla(c.text_tertiary), hsla(c.success), i.hover)
    };
    let glyph = if entry.done { "checkCircleFilled" } else { "checkCircleLine" };
    let (hit_w, hit_h) = hit;
    let ring_radius = theme.px(hit_h.min(hit_w) / 2.0);
    let el = el
        .flex_none()
        .w(theme.px(hit_w))
        .h(theme.px(hit_h))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(color.opacity(0.12 * i.hover))
        .cursor_pointer()
        .active(|s| s.opacity(PRESSED_OPACITY))
        // The press must not start a card or dock drag.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(Glyph::new(glyph).size(size * (1.0 + 0.1 * i.hover)).color(color))
        .when(i.ring, |el| el.child(focus_ring(theme, ring_radius, 1.0)));
    ui::measure(&id, el, window, cx).flex_none().into_any_element()
}

/// The element id of what stands for `entry` on the surface `key`.
pub fn row_id(part: &str, key: &str, entry: &Entry<'_>) -> ElementId {
    SharedString::from(format!("{part}:{key}:{}:{}", entry.game.id, entry.reminder.id)).into()
}

/// Right-click on a reminder opens the widget menu with "Edit reminder" at the top.
pub fn menu_on_right_click<E: zuno_shell::gpui::InteractiveElement>(
    el: E,
    entry: &Entry<'_>,
    on_menu: &TargetMenuAction,
) -> E {
    let target = MenuTarget::GameReminder { game: entry.game.id.clone(), reminder: entry.reminder.id.clone() };
    let on_menu = on_menu.clone();
    el.on_mouse_down(MouseButton::Right, move |e, window, cx| {
        cx.stop_propagation();
        on_menu(e.position, Some(target.clone()), window, cx);
    })
}

/// The reminders to show now: every enabled one, the rotation and which of it is up. Asks for a
/// redraw when that changes.
pub struct Now<'a> {
    pub clock: Clock<'static>,
    pub entries: Vec<Entry<'a>>,
    pub rotation: Vec<Entry<'a>>,
    pub index: usize,
    /// Once everything is completed, the game whose turn it is to stand for that.
    pub resting: Option<&'a Game>,
    held: bool,
}

impl<'a> Now<'a> {
    /// `key` names the surface; while `hovered`, its rotation holds if the user asked for that.
    pub fn of(data: &'a GameReminders, key: &str, hovered: bool, cx: &mut App) -> Self {
        let clock = clock();
        let entries = engine::entries(data, &clock);
        let rotation = engine::rotation(data, &entries);
        Self::showing(data, clock, entries, rotation, key, data.pause_on_hover && hovered, cx)
    }

    /// The same view of one game's reminders, with its own place in the rotation.
    pub fn only(&self, data: &GameReminders, game: &str, key: &str, cx: &mut App) -> Self {
        let of_game = |list: &[Entry<'a>]| list.iter().copied().filter(|e| e.game.id == game).collect();
        let (entries, rotation) = (of_game(&self.entries), of_game(&self.rotation));
        Self::showing(data, self.clock, entries, rotation, &format!("{key}:{game}"), self.held, cx)
    }

    fn showing(
        data: &GameReminders,
        clock: Clock<'static>,
        entries: Vec<Entry<'a>>,
        rotation: Vec<Entry<'a>>,
        key: &str,
        held: bool,
        cx: &mut App,
    ) -> Self {
        let done = engine::all_done(&entries);
        // With nothing left in the queue, the completed games take the reminders' turns.
        let turns = if rotation.is_empty() { done.len() } else { rotation.len() };
        let index = ticker::index(key, held, turns, clock.now, data.rotate_seconds, cx);
        let rotate = (turns > 1 && !held).then_some(data.rotate_seconds);
        if let Some(after) = engine::next_change(&entries, clock.now, rotate) {
            ticker::wake_in(after, cx);
        }
        let resting = done.get(index).copied();
        Self { clock, entries, rotation, index, resting, held }
    }

    /// The shown reminder; `None` when there is nothing left to do or nothing on.
    pub fn current(&self) -> Option<&Entry<'a>> {
        engine::current(&self.entries, &self.rotation, self.index)
    }

    /// The `count` reminders after the shown one, in rotation order.
    pub fn next(&self, count: usize) -> Vec<Entry<'a>> {
        let len = self.rotation.len();
        (1..len).take(count).map(|step| self.rotation[(self.index + step) % len]).collect()
    }
}

/// Every reminder is completed: the game's icon and that nothing is left.
pub fn all_done(theme: &Theme, game: &Game, icon: f32, title: f32, cx: &App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(s(9.0))
        .child(game_icon(theme, game, icon, icon * 0.28, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(s(title))
                        .font_weight(zuno_shell::gpui::FontWeight::BOLD)
                        .text_color(hsla(c.success))
                        .child(t(cx, "games.allDone")),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(s(10.0))
                        .text_color(hsla(c.text_tertiary))
                        .child(SharedString::from(game.name.clone())),
                ),
        )
        .into_any_element()
}

/// A compact reminder row of the panel and the dock preview.
pub struct RowStyle {
    pub icon: f32,
    pub glyph: f32,
    pub text: f32,
    pub gap: f32,
    pub check: f32,
    /// Shows "2 / 4" after the name.
    pub detail: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn row(
    theme: &Theme,
    key: &str,
    entry: &Entry<'_>,
    style: &RowStyle,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = row_id("games-row", key, entry);
    let check = check(theme, key, entry, 14.0, (style.check, 14.0), false, window, cx);
    let icon = game_icon(theme, entry.game, style.icon, style.icon * 0.28, cx);
    let time = time_text(cx, entry);
    let detail = detail(cx, entry).filter(|_| style.detail);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(s(style.gap))
        .mx(s(-4.0))
        .px(s(4.0))
        .rounded(theme.radius_control())
        .reactive(theme)
        .child(icon)
        .child(Glyph::new(type_glyph(&entry.reminder.schedule)).size(style.glyph).color(hsla(c.text_tertiary)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_baseline()
                .gap(s(style.gap))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(s(style.text))
                        .font_weight(theme.semibold())
                        .child(SharedString::from(entry.reminder.name.clone())),
                )
                .children(detail.map(|d| {
                    div().flex_none().text_size(s(style.text - 1.0)).text_color(hsla(c.text_tertiary)).child(d)
                })),
        )
        .child(
            // A fixed column, the time right-aligned: rows line up and nothing moves as it ticks.
            div()
                .flex_none()
                .w(s(style.text * TIME_EM))
                .flex()
                .justify_end()
                .text_size(s(style.text))
                .font_weight(zuno_shell::gpui::FontWeight::BOLD)
                .when(entry.done, |el| el.text_color(hsla(c.success)))
                .child(div().min_w_0().truncate().numeric().child(time)),
        )
        .child(check);
    menu_on_right_click(row, entry, on_menu).into_any_element()
}

/// Nothing to show: a prompt that opens the settings.
fn empty(data: &GameReminders, window: &mut Window, cx: &mut App) -> AnyElement {
    let key = if data.games.is_empty() { "games.empty" } else { "games.nothingOn" };
    let id: ElementId = "games-empty".into();
    let (el, _) = interactive(id.clone(), t(cx, key), Some(handler(|_, cx| open_settings(cx, None))), window, cx);
    let theme = Theme::for_window(window, cx);
    let c = &theme.tokens().colors;
    let el = el
        .w_full()
        .py(theme.px(4.0))
        .rounded(theme.radius_control())
        .pressable(theme)
        .text_size(theme.px(11.0))
        .text_color(hsla(c.text_secondary))
        .child(t(cx, key));
    ui::measure(&id, el, window, cx).into_any_element()
}

fn title(window: &Window, cx: &App) -> AnyElement {
    let theme = Theme::for_window(window, cx);
    div()
        .text_size(theme.px(12.0))
        .font_weight(theme.semibold())
        .child(t(cx, "widgets.gameReminders"))
        .into_any_element()
}

/// The card body: the panel's and the desktop's. Small shows the current reminder, Medium adds
/// what comes next, Large is the full board.
pub fn body(
    data: &GameReminders,
    size: WidgetSize,
    host: Host,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let place = host.key();
    let desktop = matches!(host, Host::Desktop(_));
    let key = format!("{place}:{size:?}");
    let id: ElementId = SharedString::from(format!("games-card:{key}")).into();
    let hover = pointer(&id, window, cx);
    let hovered = hover.read(cx).hovered;
    let now = Now::of(data, &key, hovered, cx);
    let mut center = false;
    let content: Vec<AnyElement> = if size == WidgetSize::Large && !now.entries.is_empty() {
        board::render(data, &now, &key, on_menu, window, cx)
    } else if let Some(current) = now.current() {
        let mut out = hero(&key, current, on_menu, window, cx);
        if size == WidgetSize::Medium {
            let next = next_rows(&key, &now, on_menu, window, cx);
            if desktop && !next.is_empty() {
                let theme = Theme::for_window(window, cx);
                let s = |v: f32| theme.px(v);
                out.push(
                    div()
                        .flex_1()
                        .min_h_0()
                        .mx(s(-4.0))
                        .px(s(4.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(s(10.0))
                        .children(next)
                        .into_any_element(),
                );
            } else {
                out.extend(next);
            }
        }
        if desktop && size == WidgetSize::Small {
            center = true;
        }
        out
    } else if let Some(game) = now.resting {
        center = desktop;
        vec![all_done(Theme::for_window(window, cx), game, 30.0, 14.0, cx)]
    } else {
        center = desktop;
        vec![title(window, cx), empty(data, window, cx)]
    };
    let theme = Theme::for_window(window, cx);
    let gap = theme.px(if size == WidgetSize::Large { 14.0 } else { 10.0 });
    let root = div()
        .id(id)
        .w_full()
        .when(desktop, |el| el.flex_1().min_h_0().h_full())
        .flex()
        .flex_col()
        .when(center, |el| el.justify_center())
        .gap(gap)
        .children(content);
    vec![track_pointer(root, &hover).into_any_element()]
}

/// The current reminder: art, name, time left, bar and the complete button.
fn hero(
    key: &str,
    entry: &Entry<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let theme = Theme::for_window(window, cx).clone();
    let check = check(&theme, &format!("{key}:hero"), entry, 14.0, (18.0, 14.0), entry.energy.is_some(), window, cx);
    let icon = game_icon(&theme, entry.game, 30.0, 8.0, cx);
    let sub: SharedString = detail(cx, entry).unwrap_or_else(|| entry.game.name.clone().into());
    let (big, small): (SharedString, SharedString) = match (entry.done, entry.energy) {
        (true, _) => (t(cx, "games.done"), t(cx, type_key(&entry.reminder.schedule))),
        (false, Some(e)) if e.full() => {
            let clock = clock();
            (t(cx, "games.full"), t_with(cx, "games.since", &[("time", &time_of_day(&clock, e.full_at))]))
        }
        (false, Some(_)) => (duration(cx, entry.remaining), t(cx, "games.toFull")),
        (false, None) => {
            let ends = matches!(entry.reminder.schedule, Schedule::Monthly { .. } | Schedule::Event { .. });
            (duration(cx, entry.remaining), t(cx, if ends { "games.toEnd" } else { "games.toReset" }))
        }
    };
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let bold = zuno_shell::gpui::FontWeight::BOLD;
    let header = div()
        .w_full()
        .flex()
        .items_center()
        .gap(s(9.0))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(s(12.0))
                        .font_weight(bold)
                        .child(SharedString::from(entry.reminder.name.clone())),
                )
                .child(div().truncate().text_size(s(10.0)).text_color(hsla(c.text_tertiary)).child(sub)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .items_end()
                .child(
                    div()
                        .text_size(s(14.0))
                        .font_weight(bold)
                        .when(entry.done, |el| el.text_color(hsla(c.success)))
                        .child(big),
                )
                .child(div().text_size(s(9.0)).text_color(hsla(c.text_tertiary)).child(small)),
        );
    let progress = div()
        .w_full()
        .h(s(14.0))
        .flex()
        .items_center()
        .gap(s(8.0))
        .child(div().flex_1().child(bar(&theme, fraction(entry), 3.0, accent(entry.game, &theme))))
        .child(check);
    // One block: right-click opens the widget menu with "Edit reminder" at the top.
    let hero = div()
        .id(row_id("games-hero", key, entry))
        .flex_none()
        .flex()
        .flex_col()
        .gap(s(10.0))
        .m(s(-4.0))
        .p(s(4.0))
        .rounded(theme.radius_control())
        .reactive(&theme)
        .child(header)
        .child(progress);
    vec![menu_on_right_click(hero, entry, on_menu).into_any_element()]
}

fn next_rows(
    key: &str,
    now: &Now<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let next = now.next(3);
    if next.is_empty() {
        return Vec::new();
    }
    let theme = Theme::for_window(window, cx).clone();
    let marks = marks(&theme, now.rotation.len(), now.index, 6.0, 3.0);
    let c = &theme.tokens().colors;
    let heading = div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(theme.px(10.0))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_tertiary))
                .child(t(cx, "games.next")),
        )
        .child(marks);
    let style = RowStyle { icon: 16.0, glyph: 11.0, text: 10.0, gap: 6.0, check: 18.0, detail: false };
    let mut out = vec![heading.into_any_element()];
    out.extend(next.iter().map(|e| row(&theme, key, e, &style, on_menu, window, cx)));
    out
}

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn placeholder_initials() {
        assert_eq!(initials("My game"), "MG");
        assert_eq!(initials("honkai: star rail"), "HS");
        assert_eq!(initials(""), "");
    }
}
