//! Game reminders: the pieces every surface shares (art, bars, the check button, texts), the
//! desktop cards here, the large one in [`board`], the hub panel's in [`panel`], the rail
//! icon in [`rail`], the dock well and its preview in [`dock`], notifications in [`alerts`] and the
//! single redraw timer in [`ticker`].

pub mod alerts;
mod board;
pub mod dock;
mod panel;
pub mod rail;
pub mod ticker;

use std::{rc::Rc, time::Duration};

use crate::picture::{self, Fit};
use zuno_core::{
    tokens::Rgba,
    widgets::{
        WidgetSize,
        games::{Clock, Energy, Entry, Game, GameReminders, Region, Reminder, Schedule, engine, presets, time},
    },
};
use zuno_shell::gpui::{
    self, AnyElement, App, BorrowAppContext as _, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, ObjectFit, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, div, img, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    i18n::{t, t_with},
    motion::{Swap, Transition, animate, child_id, lerp, rows, swap},
    style::{Feedback as _, Numeric as _, PRESSED_OPACITY, focus_ring, mix, pointer, track_pointer},
    theme::hsla,
};

use crate::{
    app::{HubRequest, Input, Inputs},
    hub::ui::{self, handler, interactive},
    state::Store,
    widgets::{Host, MenuTarget, TargetMenuAction},
};

pub use time::system_clock as clock;

use super::gauge::{self, Run};

const BOLD: FontWeight = FontWeight::BOLD;
/// Most rotation marks drawn.
const MARKS: usize = 9;
/// Width of a row's time column in em of its text: `88 h 88 m` in bold tabular digits.
const TIME_EM: f32 = 5.6;

/// Edits the widget's data and tells every surface.
pub fn edit(cx: &mut App, f: impl FnOnce(&mut GameReminders) -> bool) {
    let (_, changes) = cx.update_global(|store: &mut Store, _| store.edit(|c| c.game_reminders_mut().map(f)));
    cx.global::<Inputs>().send(Input::StoreEdited(changes));
}

/// How long a completed reminder is seen done before it leaves, after its own transitions.
const SETTLE: Duration = Duration::from_millis(450);

pub fn toggle_complete(cx: &mut App, game: &str, reminder: &str) {
    let clock = clock();
    let normal = Transition::data(cx).duration;
    let leaving = Store::of(cx).config.game_reminders().filter(|data| data.skip_completed && !normal.is_zero());
    let rotation = leaving.map(|data| {
        let entries = engine::entries(data, &clock);
        let rotation = engine::rotation(data, &entries);
        rotation.iter().map(|e| (e.game.id.clone(), e.reminder.id.clone())).collect::<Vec<ticker::Key>>()
    });
    if let Some(rotation) = rotation.filter(|r| r.iter().any(|(g, r)| g == game && r == reminder)) {
        ticker::settle(rotation, normal + SETTLE, cx);
    }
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

/// How full the reminder's ring is: full once completed, else energy or how much of the cycle is
/// gone, so a full ring always means that its time has come.
pub fn fraction(entry: &Entry<'_>) -> f32 {
    if entry.done {
        return 1.0;
    }
    if let Some(energy) = entry.energy {
        return energy.fraction();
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
    let preset = game.preset.as_deref().and_then(presets::find);
    let named = || {
        apps.iter().find(|a| a.name.eq_ignore_ascii_case(game.name.trim()) || preset.is_some_and(|p| p.is_app(&a.name)))
    };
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
    if let Some(path) = game.icon.as_ref().map(std::path::PathBuf::from).filter(|p| picture::is_file(p)) {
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
    let tile = div()
        .flex_none()
        .size(s(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(s(radius))
        .font_weight(theme.semibold());
    if let Some(preset) = game.preset.as_deref().and_then(presets::find) {
        let letters = preset.short.chars().count().max(2) as f32;
        return tile
            .bg(gpui::rgb(preset.color()))
            .text_size(s(size * (1.05 / letters).min(0.42)))
            .text_color(gpui::white())
            .child(preset.short)
            .into_any_element();
    }
    tile.bg(hsla(c.glyph_muted))
        .text_size(s(size * 0.4))
        .text_color(hsla(c.card_solid))
        .child(initials(&game.name))
        .into_any_element()
}

/// Share of a cycle after which its ring turns to the warning colour.
const URGENT: f32 = 0.9;

/// The colour of a reminder's ring: its game's, amber once it is urgent, green once done.
fn tone(theme: &Theme, entry: &Entry<'_>) -> Hsla {
    let c = &theme.tokens().colors;
    if entry.done {
        hsla(c.success)
    } else if fraction(entry) >= URGENT {
        hsla(c.warning)
    } else {
        accent(entry.game, theme)
    }
}

/// Time moves a ring a little between any two frames: easing that would never end. A change of up to
/// this much applies at once.
const CREEP: f32 = 0.01;

/// The game's icon inside the ring of its reminder ([`fraction`]), `size` px across.
pub fn medal(theme: &Theme, key: &str, entry: &Entry<'_>, size: f32, window: &mut Window, cx: &mut App) -> AnyElement {
    let id = row_id("games-medal", key, entry);
    let data = Transition::data(cx);
    let full = gauge::jump(child_id(&id, "full"), fraction(entry), CREEP, data, window, cx);
    let done = animate(child_id(&id, "done"), f32::from(u8::from(entry.done)), data, window, cx);
    let open = Entry { done: false, ..*entry };
    let color = mix(tone(theme, &open), hsla(theme.tokens().colors.success), done);
    ringed(theme, entry.game, size, full, color, cx)
}

/// A game's round icon inside a ring filled to `fraction`.
pub fn ringed(theme: &Theme, game: &Game, size: f32, fraction: f32, color: Hsla, cx: &App) -> AnyElement {
    let width = (size * 0.075).max(2.0);
    let icon = (size - 2.0 * width - size * 0.1).round();
    div()
        .relative()
        .flex_none()
        .size(theme.px(size))
        .flex()
        .items_center()
        .justify_center()
        .child(gauge::ring(theme, size, width, fraction, color, hsla(theme.tokens().colors.track)))
        .child(game_icon(theme, game, icon, icon / 2.0, cx))
        .into_any_element()
}

/// Goals of up to this many steps show one mark per step.
const PIPS: u32 = 8;

/// The steps of a goal, the ones done filled; `None` for the goals too long for it.
pub fn pips(theme: &Theme, key: &str, entry: &Entry<'_>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let goal = entry.reminder.goal.as_ref().filter(|g| (1..=PIPS).contains(&g.target))?;
    let id = row_id("games-pips", key, entry);
    let done = if entry.done { goal.target } else { entry.progress.min(goal.target) };
    let filled = animate(id, done as f32, Transition::data(cx), window, cx);
    let c = &theme.tokens().colors;
    let color = if entry.done { hsla(c.success) } else { accent(entry.game, theme) };
    let marks = (0..goal.target).map(|i| {
        div().w(theme.px(7.0)).h(theme.px(4.0)).rounded_full().bg(mix(
            hsla(c.track),
            color,
            (filled - i as f32).clamp(0.0, 1.0),
        ))
    });
    Some(div().flex().flex_none().items_center().gap(theme.px(2.0)).children(marks).into_any_element())
}

/// The rotation marks: one dash per reminder, the shown one wider; it slides as the turn passes.
pub fn marks(
    theme: &Theme,
    key: &str,
    count: usize,
    active: usize,
    sizes: (f32, f32),
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = &theme.tokens().colors;
    marks_in(theme, key, count, active, sizes, (hsla(c.text_primary), hsla(c.stroke_strong)), window, cx)
}

/// [`marks`] in the given colours (shown, others), for marks drawn over a picture.
#[allow(clippy::too_many_arguments)]
pub fn marks_in(
    theme: &Theme,
    key: &str,
    count: usize,
    active: usize,
    (wide, narrow): (f32, f32),
    (on, off): (Hsla, Hsla),
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let shown = count.min(MARKS);
    // A long rotation scrolls the marks so the active one stays in view.
    let first = if count > MARKS { active.saturating_sub(MARKS - 1).min(count - MARKS) } else { 0 };
    let data = Transition::data(cx);
    let marks: Vec<_> = (0..shown)
        .map(|i| {
            let id = SharedString::from(format!("games-mark:{key}:{i}"));
            let t = animate(id, f32::from(u8::from(first + i == active)), data, window, cx);
            div().w(theme.px(lerp(narrow, wide, t))).h(theme.px(3.0)).rounded_full().bg(mix(off, on, t))
        })
        .collect();
    div().flex().flex_none().items_center().gap(theme.px(3.0)).children(marks).into_any_element()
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
    let color =
        if entry.done || prominent { hsla(c.success) } else { mix(hsla(c.text_tertiary), hsla(c.success), i.hover) };
    // The filled check grows over the outline.
    let done = animate(child_id(&id, "done"), f32::from(u8::from(entry.done)), Transition::spring(cx), window, cx);
    let grown = size * (1.0 + 0.1 * i.hover);
    let glyph = |name: &'static str, size: f32, color: Hsla| {
        div()
            .absolute()
            .left_0()
            .top_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(Glyph::new(name).size(size).color(color))
    };
    let filled = done.clamp(0.0, 1.0);
    let (hit_w, hit_h) = hit;
    let ring_radius = theme.px(hit_h.min(hit_w) / 2.0);
    let el = el
        .relative()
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
        .when(filled < 1.0, |el| el.child(glyph("checkCircleLine", grown, color.opacity(1.0 - filled))))
        .when(filled > 0.0, |el| {
            el.child(glyph("checkCircleFilled", grown * (0.5 + 0.5 * done), color.opacity(filled)))
        })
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
        let rotation = match ticker::settling(cx) {
            Some(held) => held
                .iter()
                .filter_map(|(game, reminder)| {
                    entries.iter().find(|e| &e.game.id == game && &e.reminder.id == reminder)
                })
                .copied()
                .collect(),
            None => engine::rotation(data, &entries),
        };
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

/// An [`Entry`] a surface can keep, to draw it once more on its way out.
#[derive(Clone)]
pub struct Held {
    game: Rc<Game>,
    reminder: Rc<Reminder>,
    due: i64,
    remaining: i64,
    done: bool,
    progress: u32,
    energy: Option<Energy>,
}

impl Held {
    pub fn of(entry: &Entry<'_>) -> Self {
        Self {
            game: Rc::new(kept(entry.game)),
            reminder: Rc::new(entry.reminder.clone()),
            due: entry.due,
            remaining: entry.remaining,
            done: entry.done,
            progress: entry.progress,
            energy: entry.energy,
        }
    }

    pub fn entry(&self) -> Entry<'_> {
        Entry {
            game: &self.game,
            reminder: &self.reminder,
            due: self.due,
            remaining: self.remaining,
            done: self.done,
            progress: self.progress,
            energy: self.energy,
        }
    }

    pub fn key(&self) -> ticker::Key {
        (self.game.id.clone(), self.reminder.id.clone())
    }
}

/// What a game looks like, without its reminders.
pub fn kept(game: &Game) -> Game {
    Game { reminders: Vec::new(), ..game.clone() }
}

/// Every reminder is completed: the game's icon in a full ring and that nothing is left.
pub fn all_done(theme: &Theme, game: &Game, icon: f32, title: f32, cx: &App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(s(10.0))
        .child(ringed(theme, game, icon, 1.0, hsla(c.success), cx))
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
                        .font_weight(BOLD)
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
        .child(Glyph::new("checkCircleFilled").size(title + 6.0).color(hsla(c.success)))
        .into_any_element()
}

/// The reminders that come next, `height` px each in a box for `slots` of them: they slide up as
/// the turn passes and fade out when completed.
#[allow(clippy::too_many_arguments)]
pub fn queue(
    theme: &Theme,
    key: &str,
    next: &[Entry<'_>],
    slots: usize,
    height: f32,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let items = next.iter().map(Held::of).map(|held| (held.key(), held)).collect();
    let rows = rows(SharedString::from(format!("games-queue:{key}")), items, window, cx);
    let rows: Vec<AnyElement> = rows
        .into_iter()
        .map(|r| {
            div()
                .absolute()
                .left_0()
                .w_full()
                .top(theme.px(r.place * height))
                .h(theme.px(height))
                .opacity(r.opacity)
                .child(row(theme, key, &r.item.entry(), height, on_menu, window, cx))
                .into_any_element()
        })
        .collect();
    let height = theme.px(slots as f32 * height);
    div().relative().flex_none().w_full().h(height).overflow_hidden().children(rows).into_any_element()
}

/// A compact reminder row of the panel and the dock preview.
fn row(
    theme: &Theme,
    key: &str,
    entry: &Entry<'_>,
    height: f32,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let check = check(theme, key, entry, 15.0, (20.0, 20.0), false, window, cx);
    let medal = medal(theme, key, entry, 24.0, window, cx);
    let steps = pips(theme, key, entry, window, cx);
    let time = time_text(cx, entry);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let row = div()
        .id(row_id("games-row", key, entry))
        .w_full()
        .h(s(height - 2.0))
        .flex()
        .items_center()
        .gap(s(8.0))
        .px(s(2.0))
        .rounded(theme.radius_control())
        .reactive(theme)
        .child(medal)
        .child(
            div()
                .flex_1()
                .min_w_0()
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
                .children(steps),
        )
        .child(
            // A fixed column, the time right-aligned: rows line up and nothing moves as it ticks.
            div()
                .flex_none()
                .w(s(11.0 * TIME_EM))
                .flex()
                .justify_end()
                .text_size(s(11.0))
                .font_weight(BOLD)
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

/// What the top of a card shows.
#[derive(Clone)]
enum Lead {
    Reminder(Held),
    Resting(Rc<Game>),
    Empty,
}

impl Lead {
    fn of(now: &Now<'_>) -> Self {
        match (now.current(), now.resting) {
            (Some(entry), _) => Lead::Reminder(Held::of(entry)),
            (None, Some(game)) => Lead::Resting(Rc::new(kept(game))),
            (None, None) => Lead::Empty,
        }
    }

    /// Changes when something else takes its place.
    fn key(&self) -> ticker::Key {
        match self {
            Lead::Reminder(held) => held.key(),
            Lead::Resting(game) => (game.id.clone(), String::new()),
            Lead::Empty => ticker::Key::default(),
        }
    }
}

/// Moves `content` with a [`Swap`]: the old one leaves to the left, the new one comes from the right.
fn sliding<T>(swap: &Swap<T>, theme: &Theme, content: AnyElement) -> AnyElement {
    let way = if swap.leaving { -10.0 } else { 14.0 };
    div()
        .relative()
        .left(theme.px(way * (1.0 - swap.opacity)))
        .w_full()
        .when(swap.opacity < 1.0, |el| el.opacity(swap.opacity))
        .child(content)
        .into_any_element()
}

/// The top of a card: the reminder whose turn it is, a game at rest once all is done, or the
/// prompt to add one (`true`).
pub fn leading(
    theme: &Theme,
    data: &GameReminders,
    now: &Now<'_>,
    key: &str,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, bool) {
    let lead = Lead::of(now);
    let lead = swap(SharedString::from(format!("games-lead:{key}")), lead.key(), lead, window, cx);
    let content = match &lead.value {
        Lead::Reminder(held) => hero(theme, key, &held.entry(), on_menu, window, cx),
        Lead::Resting(game) => {
            let done = all_done(theme, game, HERO, 15.0, cx);
            div().h(theme.px(HERO)).flex().items_center().child(done).into_any_element()
        }
        Lead::Empty => empty(data, window, cx),
    };
    (sliding(&lead, theme, content), matches!(lead.value, Lead::Empty))
}

/// The card body: the panel's ([`panel`]) and the desktop's, where Small shows the current reminder, Medium adds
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
    if !desktop {
        let content = panel::body(data, size, &now, &key, on_menu, window, cx);
        let root = div().id(id).w_full().flex_1().min_h_0().flex().flex_col().child(content);
        return vec![track_pointer(root, &hover).into_any_element()];
    }
    let theme = Theme::for_window(window, cx).clone();
    let s = |v: f32| theme.px(v);
    let mut center = false;
    let content: Vec<AnyElement> = if size == WidgetSize::Large && !now.entries.is_empty() {
        board::render(data, &now, &key, on_menu, window, cx)
    } else {
        let (lead, nothing) = leading(&theme, data, &now, &key, on_menu, window, cx);
        let mut out = vec![lead];
        let next = now.next(QUEUED);
        if size == WidgetSize::Small || nothing {
            center = true;
        } else if now.current().is_none() {
            out.push(rest(&theme, &now, cx));
        } else {
            let count = now.rotation.len();
            if count > 1 {
                let marks = marks(&theme, &key, count, now.index, (12.0, 4.0), window, cx);
                out.push(div().w_full().flex().justify_center().child(marks).into_any_element());
            }
            out.push(queue(&theme, &key, &next, QUEUED, 33.0, on_menu, window, cx));
        }
        out
    };
    let gap = s(if size == WidgetSize::Large { 14.0 } else { 9.0 });
    let root = div()
        .id(id)
        .w_full()
        .flex_1()
        .min_h_0()
        .h_full()
        .flex()
        .flex_col()
        .when(center, |el| el.justify_center())
        .gap(gap)
        .children(content);
    vec![track_pointer(root, &hover).into_any_element()]
}

/// Reminders listed after the current one.
const QUEUED: usize = 3;
/// Diameter of the current reminder's ring, which is as tall as its texts.
const HERO: f32 = 56.0;

/// Nothing is left to do: every game with its ring closed.
fn rest(theme: &Theme, now: &Now<'_>, cx: &App) -> AnyElement {
    let green = hsla(theme.tokens().colors.success);
    let games = engine::all_done(&now.entries);
    let icons = games.iter().take(8).map(|game| ringed(theme, game, 38.0, 1.0, green, cx));
    div()
        .w_full()
        .pt(theme.px(6.0))
        .flex()
        .flex_wrap()
        .justify_center()
        .gap(theme.px(10.0))
        .children(icons)
        .into_any_element()
}

/// The figure of a reminder and the glyph and words under it: "210 / 300" and when it is full, or
/// the time left and what kind of reminder it is.
#[derive(Clone)]
pub struct Figure {
    pub big: SharedString,
    pub small: Option<SharedString>,
    pub glyph: &'static str,
    pub note: SharedString,
    pub color: Option<Hsla>,
}

pub fn figure(theme: &Theme, entry: &Entry<'_>, cx: &App) -> Figure {
    let c = &theme.tokens().colors;
    let kind = &entry.reminder.schedule;
    match entry.energy.filter(|_| !entry.done) {
        Some(e) => Figure {
            big: e.value.to_string().into(),
            small: Some(format!("/ {}", e.cap).into()),
            glyph: if e.full() { "warningLine" } else { "clockLine" },
            note: if e.stored > 0 {
                t_with(cx, "games.stored", &[("count", &e.stored)])
            } else if e.full() {
                t(cx, "games.full")
            } else {
                duration(cx, entry.remaining)
            },
            color: e.full().then(|| hsla(c.warning)),
        },
        None => Figure {
            big: time_text(cx, entry),
            small: None,
            glyph: type_glyph(kind),
            note: detail(cx, entry).unwrap_or_else(|| t(cx, type_key(kind))),
            color: entry.done.then(|| hsla(c.success)),
        },
    }
}

/// The figure's line, big and small on one baseline.
pub fn figure_line(theme: &Theme, figure: &Figure, size: f32, window: &Window) -> gpui::Div {
    let c = &theme.tokens().colors;
    let mut runs =
        vec![Run { text: figure.big.clone(), size, weight: BOLD, color: figure.color.unwrap_or(hsla(c.text_primary)) }];
    runs.extend(figure.small.clone().map(|text| Run {
        text,
        size: (size * 0.58).round(),
        weight: theme.semibold(),
        color: hsla(c.text_tertiary),
    }));
    gauge::on_baseline(theme, 3.0, runs, window)
}

/// The current reminder: its ring, name, figure and the complete button.
fn hero(
    theme: &Theme,
    key: &str,
    entry: &Entry<'_>,
    on_menu: &TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = format!("{key}:hero");
    let check = check(theme, &key, entry, 20.0, (28.0, 28.0), entry.energy.is_some(), window, cx);
    let medal = medal(theme, &key, entry, HERO, window, cx);
    let steps = pips(theme, &key, entry, window, cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    // "3h 12m" gives way to "Done" softly.
    let shown = figure(theme, entry, cx);
    let shown = swap(row_id("games-figure", &key, entry), entry.done, shown, window, cx);
    let ink = shown.value.color.unwrap_or(hsla(c.text_tertiary));
    let note = steps.unwrap_or_else(|| {
        div()
            .flex()
            .items_center()
            .gap(s(4.0))
            .text_size(s(10.0))
            .text_color(ink)
            .child(Glyph::new(shown.value.glyph).size(11.0).color(ink))
            .child(div().min_w_0().truncate().numeric().child(shown.value.note.clone()))
            .into_any_element()
    });
    let el = div()
        .id(row_id("games-hero", &key, entry))
        .flex_none()
        .w_full()
        .h(s(HERO))
        .flex()
        .items_center()
        .gap(s(10.0))
        .rounded(theme.radius_control())
        .child(medal)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .truncate()
                        .text_size(s(11.0))
                        .line_height(s(16.0))
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_secondary))
                        .child(SharedString::from(entry.reminder.name.clone())),
                )
                .child(figure_line(theme, &shown.value, 19.0, window).numeric().opacity(shown.opacity))
                .child(div().h(s(13.0)).flex().items_center().opacity(shown.opacity).child(note)),
        )
        .child(check);
    // Right-click opens the widget menu with "Edit reminder" at the top.
    menu_on_right_click(el, entry, on_menu).into_any_element()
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
