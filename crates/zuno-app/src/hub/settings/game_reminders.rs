//! Settings › Widgets › Game reminders: the rotation options, the games, the selected game (art,
//! server and reset rules, reminders) and the reminder editor. [`page`] is the whole of it.

use std::path::{Path, PathBuf};

use gpui_base::input::InputEvent;
use zuno_core::{
    dialog,
    widgets::{
        Date, WidgetKind,
        games::{
            Game, GameReminders, Goal, Notify, NotifyWhen, Order, Priority, Region, Reminder, Schedule, engine,
            presets, time,
        },
    },
};
use zuno_shell::gpui::{
    self, AnyElement, App, Bounds, ClipboardEntry, Context, Div, ElementId, Entity, ExternalPaths, FontWeight,
    ImageFormat, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, div, img, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    InputState, Theme,
    components::{Button, ContextMenu, Dropdown, Glyph, MenuEntry, SearchInput, Toggle},
    i18n::{plural, t, t_with},
    style::{bounds_state, focus_ring, measured, mix},
    theme::hsla,
};

use super::{
    Hub,
    catalog::{self, Catalog, Offer, Setup},
};
use crate::{
    hub::{
        home::on_hub,
        ui::{self, handler, interactive},
    },
    picture::{self, Fit},
    state::Store,
    widgets::kinds::game_reminders as widget,
};

const ROTATE: [u32; 5] = [5, 8, 10, 15, 30];
const BOLD: FontWeight = FontWeight::BOLD;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Energy,
    Daily,
    Weekly,
    Every,
    Monthly,
    Event,
}

impl Kind {
    const ALL: [Self; 6] = [Self::Energy, Self::Daily, Self::Weekly, Self::Every, Self::Monthly, Self::Event];

    fn of(schedule: &Schedule) -> Self {
        match schedule {
            Schedule::Energy { .. } => Self::Energy,
            Schedule::Daily => Self::Daily,
            Schedule::Weekly { .. } => Self::Weekly,
            Schedule::Every { .. } => Self::Every,
            Schedule::Monthly { .. } => Self::Monthly,
            Schedule::Event { .. } => Self::Event,
        }
    }

    fn sample(self) -> Schedule {
        let date = Date { year: 2000, month: 1, day: 1 };
        match self {
            Self::Energy => Schedule::Energy { cap: 0, minutes: 0, stored_cap: 0, stored_minutes: 0 },
            Self::Daily => Schedule::Daily,
            Self::Weekly => Schedule::Weekly { day: None },
            Self::Every => Schedule::Every { days: 0, next: date },
            Self::Monthly => Schedule::Monthly { ends: date },
            Self::Event => Schedule::Event { starts: None, ends: date },
        }
    }
}

/// What the editor holds besides its text boxes.
#[derive(Clone)]
struct Form {
    /// The reminder as opened; a new one has an empty id.
    original: Reminder,
    kind: Kind,
    /// Weekly day; `None` follows the game's.
    day: Option<u8>,
    track: bool,
    notify: Option<Notify>,
    rotation: bool,
    priority: Priority,
    /// The values the energy and progress boxes opened with: untouched, they keep their clock.
    opened: (String, String, String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    Icon,
    Banner,
}

enum MenuFor {
    Reminder(String),
    Game(String),
}

struct Menu {
    open: bool,
    at: Point<Pixels>,
    target: MenuFor,
}

struct Drag {
    id: String,
    from: Point<Pixels>,
    active: bool,
}

struct Inputs {
    name: Entity<InputState>,
    cap: Entity<InputState>,
    minutes: Entity<InputState>,
    current: Entity<InputState>,
    stored_cap: Entity<InputState>,
    stored_minutes: Entity<InputState>,
    stored: Entity<InputState>,
    days: Entity<InputState>,
    starts: Entity<InputState>,
    date: Entity<InputState>,
    goal: Entity<InputState>,
    unit: Entity<InputState>,
    progress: Entity<InputState>,
    game_name: Entity<InputState>,
    game_short: Entity<InputState>,
    reset: Entity<InputState>,
}

pub struct GamesUi {
    game: Option<String>,
    form: Option<Form>,
    inputs: Inputs,
    menu: Option<Menu>,
    drag: Option<Drag>,
    failed: bool,
    /// The selected game's name, server and reset fields are shown.
    rules: bool,
    catalog: Catalog,
}

impl GamesUi {
    pub fn new(window: &mut Window, cx: &mut Context<Hub>) -> Self {
        let mut input = |game: bool| {
            let state = SearchInput::state(window, cx);
            cx.subscribe_in(&state, window, move |hub, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } if game => hub.commit_game(window, cx),
                InputEvent::Blur if game => hub.commit_game(window, cx),
                InputEvent::PressEnter { .. } => hub.save_reminder(window, cx),
                _ => {}
            })
            .detach();
            state
        };
        let inputs = Inputs {
            name: input(false),
            cap: input(false),
            minutes: input(false),
            current: input(false),
            stored_cap: input(false),
            stored_minutes: input(false),
            stored: input(false),
            days: input(false),
            starts: input(false),
            date: input(false),
            goal: input(false),
            unit: input(false),
            progress: input(false),
            game_name: input(true),
            game_short: input(true),
            reset: input(true),
        };
        Self {
            game: None,
            form: None,
            inputs,
            menu: None,
            drag: None,
            failed: false,
            rules: false,
            catalog: Catalog::new(window, cx),
        }
    }

    /// Closes menus and the editor (leaving the page).
    pub fn reset(&mut self) {
        self.form = None;
        self.menu = None;
        self.drag = None;
    }
}

fn data(cx: &App) -> Option<GameReminders> {
    Store::of(cx).config.game_reminders().cloned()
}

fn set(input: &Entity<InputState>, value: impl Into<SharedString>, window: &mut Window, cx: &mut App) {
    let value = value.into();
    input.update(cx, |s, cx| s.set_value(value, window, cx));
}

fn text(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().trim().to_string()
}

fn number(input: &Entity<InputState>, cx: &App) -> u32 {
    text(input, cx).parse().unwrap_or(0)
}

fn parse_time(value: &str) -> Option<u32> {
    let (hour, minute) = value.trim().split_once(':')?;
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn time_text(minutes: u32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

fn today() -> i64 {
    let clock = widget::clock();
    clock.to_wall(Region::Local, clock.now).div_euclid(86_400)
}

impl Hub {
    /// Shows the page, on a reminder when one is named (a surface's right-click).
    pub fn show_game_reminders(
        &mut self,
        target: Option<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_widget_settings(WidgetKind::GameReminders, window, cx);
        if let Some((game, reminder)) = target {
            self.select_game(&game, window, cx);
            self.edit_reminder(Some(&reminder), window, cx);
        }
    }

    /// Entering the page: the last selected game, or the first.
    pub(super) fn open_games_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = data(cx).and_then(|d| d.games.first().map(|g| g.id.clone()));
        let selected = self.settings.games.game.take().filter(|id| data(cx).is_some_and(|d| d.game(id).is_some()));
        if let Some(id) = selected.or(first) {
            self.select_game(&id, window, cx);
        }
        cx.notify();
    }

    fn select_game(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = data(cx).and_then(|d| d.game(id).cloned()) else { return };
        let ui = &mut self.settings.games;
        let switched = ui.game.as_deref() != Some(id);
        if switched {
            ui.form = None;
            ui.rules = false;
        }
        ui.game = Some(game.id);
        let first = switched.then(|| game.reminders.first().map(|r| r.id.clone())).flatten();
        set(&ui.inputs.game_name, game.name, window, cx);
        set(&ui.inputs.game_short, game.short, window, cx);
        set(&ui.inputs.reset, time_text(game.daily_reset), window, cx);
        if let Some(first) = first {
            self.edit_reminder(Some(&first), window, cx);
        }
        cx.notify();
    }

    fn edit_game(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Game)) {
        let Some(id) = self.settings.games.game.clone() else { return };
        widget::edit(cx, |d| {
            let Some(game) = d.game_mut(&id) else { return false };
            let before = game.clone();
            f(game);
            *game != before
        });
        cx.notify();
    }

    fn commit_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inputs = &self.settings.games.inputs;
        let (name, short) = (text(&inputs.game_name, cx), text(&inputs.game_short, cx));
        let reset = parse_time(&text(&inputs.reset, cx));
        self.edit_game(cx, |game| {
            if !name.is_empty() {
                game.name = name;
            }
            game.short = short;
            game.daily_reset = reset.unwrap_or(game.daily_reset);
        });
        if let Some(id) = self.settings.games.game.clone() {
            self.select_game(&id, window, cx);
        }
    }

    fn add_game(&mut self, preset: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let game = match preset.and_then(presets::find) {
            Some(preset) => preset.build(today(), Region::Local),
            None => Game { name: t(cx, "games.newGame").to_string(), ..Game::default() },
        };
        let now = time::unix_now();
        let mut id = None;
        widget::edit(cx, |d| {
            id = Some(d.add_game(game, now));
            true
        });
        if let Some(id) = id {
            self.select_game(&id, window, cx);
            self.settings.games.rules = preset.is_none();
            if let Some((icon, banner)) = preset.and_then(preset_art) {
                let dir = Store::of(cx).data_dir().join("games");
                let stored = |tag: &str, bytes: &[u8]| {
                    let path = dir.join(format!("{id}-{tag}-{}.webp", time::unix_now()));
                    std::fs::create_dir_all(&dir)
                        .and_then(|()| std::fs::write(&path, bytes))
                        .map_err(|e| eprintln!("preset image not saved: {e}"))
                        .ok()
                        .map(|()| path.to_string_lossy().into_owned())
                };
                let (icon, banner) = (stored("icon", icon), stored("banner", banner));
                self.edit_game(cx, |game| {
                    game.icon = icon;
                    game.banner = banner;
                });
            }
        }
    }

    fn remove_game(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        widget::edit(cx, |d| d.remove_game(&id));
        self.settings.games.form = None;
        if self.settings.games.game.as_deref() == Some(id.as_str()) {
            self.settings.games.game = None;
            if let Some(first) = data(cx).and_then(|d| d.games.first().map(|g| g.id.clone())) {
                self.select_game(&first, window, cx);
            }
        }
        cx.notify();
    }

    /// Opens the editor on a reminder, or on a new one.
    fn edit_reminder(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = self.settings.games.game.clone() else { return };
        let Some(data) = data(cx) else { return };
        let existing = id.and_then(|id| data.reminder(&game, id).cloned());
        let original = existing.unwrap_or_else(|| Reminder::new(String::new(), Schedule::Daily));
        let (mut cap, mut minutes, mut stored_cap, mut stored_minutes) = (240, 6, 0, 0);
        let (mut days, mut starts, mut date) = (14, String::new(), time::date_of(today() + 14).to_string());
        let mut day = None;
        match original.schedule {
            Schedule::Energy { cap: a, minutes: b, stored_cap: c, stored_minutes: d } => {
                (cap, minutes, stored_cap, stored_minutes) = (a, b, c, d);
            }
            Schedule::Weekly { day: d } => day = d,
            Schedule::Every { days: n, next } => (days, date) = (n, next.to_string()),
            Schedule::Monthly { ends } => date = ends.to_string(),
            Schedule::Event { starts: s, ends } => {
                (starts, date) = (s.map(|s| s.to_string()).unwrap_or_default(), ends.to_string());
            }
            Schedule::Daily => {}
        }
        let clock = widget::clock();
        let energy = engine::energy(&original, clock.now);
        let current = energy.map_or(0, |e| e.value).to_string();
        let stored = energy.map_or(0, |e| e.stored).to_string();
        let progress = data
            .game(&game)
            .filter(|g| original.progress_for == Some(engine::due(g, &original, &clock)))
            .map_or(0, |_| original.progress)
            .to_string();
        let ui = &mut self.settings.games;
        let i = &ui.inputs;
        let goal = original.goal.clone();
        for (input, value) in [
            (&i.name, original.name.clone()),
            (&i.cap, cap.to_string()),
            (&i.minutes, minutes.to_string()),
            (&i.current, current.clone()),
            (&i.stored_cap, stored_cap.to_string()),
            (&i.stored_minutes, stored_minutes.to_string()),
            (&i.stored, stored.clone()),
            (&i.days, days.to_string()),
            (&i.starts, starts),
            (&i.date, date),
            (&i.goal, goal.as_ref().map_or(1, |g| g.target).to_string()),
            (&i.unit, goal.as_ref().map(|g| g.unit.clone()).unwrap_or_default()),
            (&i.progress, progress.clone()),
        ] {
            set(input, value, window, cx);
        }
        ui.form = Some(Form {
            kind: Kind::of(&original.schedule),
            day,
            track: goal.is_some(),
            notify: original.notify,
            rotation: original.in_rotation,
            priority: original.priority,
            opened: (current, stored, progress),
            original,
        });
        ui.failed = false;
        if id.is_none() {
            ui.inputs.name.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// The reminder the editor describes, or `None` while a field is not usable.
    fn drafted(&self, cx: &App) -> Option<Reminder> {
        let ui = &self.settings.games;
        let form = ui.form.as_ref()?;
        let i = &ui.inputs;
        let date = |input| Date::parse(&text(input, cx));
        let schedule = match form.kind {
            Kind::Energy => Schedule::Energy {
                cap: number(&i.cap, cx).max(1),
                minutes: number(&i.minutes, cx).max(1),
                stored_cap: number(&i.stored_cap, cx),
                stored_minutes: number(&i.stored_minutes, cx),
            },
            Kind::Daily => Schedule::Daily,
            Kind::Weekly => Schedule::Weekly { day: form.day },
            Kind::Every => Schedule::Every { days: number(&i.days, cx).max(1), next: date(&i.date)? },
            Kind::Monthly => Schedule::Monthly { ends: date(&i.date)? },
            Kind::Event => {
                let starts = text(&i.starts, cx);
                let starts = if starts.is_empty() { None } else { Some(Date::parse(&starts)?) };
                Schedule::Event { starts, ends: date(&i.date)? }
            }
        };
        let name = text(&i.name, cx);
        if name.is_empty() {
            return None;
        }
        let mut reminder = form.original.clone();
        // A new schedule starts a new cycle.
        if reminder.schedule != schedule {
            (reminder.done_for, reminder.notified_for) = (None, None);
        }
        reminder.name = name;
        reminder.schedule = schedule;
        reminder.goal = (form.track && form.kind != Kind::Energy)
            .then(|| Goal { target: number(&i.goal, cx).max(1), unit: text(&i.unit, cx) });
        reminder.notify = form.notify;
        reminder.in_rotation = form.rotation;
        reminder.priority = form.priority;
        Some(reminder)
    }

    fn save_reminder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(game) = self.settings.games.game.clone() else { return };
        let Some(mut reminder) = self.drafted(cx) else {
            self.settings.games.failed = self.settings.games.form.is_some();
            cx.notify();
            return;
        };
        let ui = &self.settings.games;
        let Some(form) = ui.form.as_ref() else { return };
        let clock = widget::clock();
        let current = (text(&ui.inputs.current, cx), text(&ui.inputs.stored, cx), text(&ui.inputs.progress, cx));
        let new = form.original.id.is_empty();
        if form.kind == Kind::Energy && (new || (current.0 != form.opened.0 || current.1 != form.opened.1)) {
            reminder.energy = current.0.parse().unwrap_or(0);
            reminder.stored = current.1.parse().unwrap_or(0);
            reminder.energy_at = clock.now;
            reminder.notified_for = None;
        }
        if reminder.goal.is_some()
            && current.2 != form.opened.2
            && let Some(owner) = data(cx).and_then(|d| d.game(&game).cloned())
        {
            let due = engine::due(&owner, &reminder, &clock);
            reminder.progress = current.2.parse().unwrap_or(0);
            reminder.progress_for = Some(due);
            let complete = reminder.goal.as_ref().is_some_and(|g| reminder.progress >= g.target);
            reminder.done_for = complete.then_some(due);
        }
        let mut saved = None;
        widget::edit(cx, |d| {
            saved = d.save_reminder(&game, reminder);
            saved.is_some()
        });
        if let Some(id) = saved {
            self.edit_reminder(Some(&id), window, cx);
        }
    }

    fn drag_reminder(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.settings.games.drag.as_mut() else { return };
        if !drag.active && (event.position.y - drag.from.y).abs() > px(5.0) {
            drag.active = true;
            cx.notify();
        }
    }

    fn drop_reminder(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.settings.games.drag.take() else { return };
        cx.notify();
        if !drag.active {
            return;
        }
        // The release that ends a drag is not a click on the row under it.
        cx.stop_propagation();
        let Some(game) = self.settings.games.game.clone() else { return };
        let Some(data) = data(cx) else { return };
        let Some(owner) = data.game(&game) else { return };
        let to = owner
            .reminders
            .iter()
            .filter(|r| r.id != drag.id)
            .filter(|r| ui::anchor(&row_id(&r.id), cx).is_some_and(|b: Bounds<Pixels>| b.center().y < event.position.y))
            .count();
        widget::edit(cx, |d| d.move_reminder(&game, &drag.id, to));
    }

    fn open_games_menu(&mut self, at: Point<Pixels>, target: MenuFor, cx: &mut Context<Self>) {
        self.settings.games.menu = Some(Menu { open: true, at, target });
        cx.notify();
    }

    /// Copies a picked, dropped or pasted image next to the config and uses it for `slot`.
    fn use_image(&mut self, slot: Slot, source: Vec<u8>, extension: &str, cx: &mut Context<Self>) {
        let Some(id) = self.settings.games.game.clone() else { return };
        let Ok(decoded) = image::load_from_memory(&source) else { return };
        let dir = Store::of(cx).data_dir().join("games");
        let tag = if slot == Slot::Icon { "icon" } else { "banner" };
        let path = dir.join(format!("{id}-{tag}-{}.{extension}", time::unix_now()));
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, &source)) {
            eprintln!("image not saved: {e}");
            return;
        }
        let accent = (slot == Slot::Banner).then(|| dominant(&decoded)).flatten();
        let stored = path.to_string_lossy().into_owned();
        self.edit_game(cx, |game| {
            let previous = match slot {
                Slot::Icon => game.icon.replace(stored),
                Slot::Banner => {
                    game.accent = accent.or(game.accent.take());
                    game.banner.replace(stored)
                }
            };
            // Only Zuno's own copies are deleted.
            if let Some(previous) = previous.map(PathBuf::from).filter(|p| p.starts_with(&dir)) {
                let _ = std::fs::remove_file(previous);
            }
        });
    }

    fn use_file(&mut self, slot: Slot, path: &Path, cx: &mut Context<Self>) {
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
        if !["png", "jpg", "jpeg", "webp"].contains(&extension.as_str()) {
            return;
        }
        if let Ok(bytes) = std::fs::read(path) {
            self.use_image(slot, bytes, &extension, cx);
        }
    }

    fn paste_image(&mut self, slot: Slot, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(image) => {
                    let extension = match image.format {
                        ImageFormat::Png => "png",
                        ImageFormat::Jpeg => "jpg",
                        ImageFormat::Webp => "webp",
                        ImageFormat::Bmp => "bmp",
                        ImageFormat::Gif => "gif",
                        _ => continue,
                    };
                    self.use_image(slot, image.bytes.clone(), extension, cx);
                    return;
                }
                ClipboardEntry::ExternalPaths(paths) => {
                    if let Some(path) = paths.paths().first() {
                        self.use_file(slot, path, cx);
                        return;
                    }
                }
                _ => {}
            }
        }
    }

    fn pick_image(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        let (title, label) = (t(cx, "games.image.dialog"), t(cx, "games.image.type"));
        self.ask(
            move |owner| dialog::pick_image(owner, &title, &label),
            move |hub, path, _, cx| hub.use_file(slot, Path::new(&path), cx),
            window,
            cx,
        );
    }

    fn pick_game_accent(&mut self, initial: [u8; 3], window: &mut Window, cx: &mut Context<Self>) {
        self.ask(
            move |owner| dialog::pick_color(owner, initial),
            |hub, [r, g, b], _, cx| hub.edit_game(cx, |game| game.accent = Some(format!("#{r:02X}{g:02X}{b:02X}"))),
            window,
            cx,
        );
    }
}

/// The icon (128 px) and banner (520 × 224 px) a preset ships with, as WebP. They are copied next to
/// the config when the game is added, so the user can replace or remove them like their own pictures.
/// Trademarks of their owners, shown only to identify the game: see `resources/presets/NOTICE.md`.
fn preset_art(id: &str) -> Option<(&'static [u8], &'static [u8])> {
    macro_rules! art {
        ($game:literal) => {
            (
                include_bytes!(concat!("../../../../../resources/presets/games/", $game, "-icon.webp")).as_slice(),
                include_bytes!(concat!("../../../../../resources/presets/games/", $game, "-banner.webp")).as_slice(),
            )
        };
    }
    match id {
        "wuwa" => Some(art!("ww")),
        "zzz" => Some(art!("zzz")),
        "hsr" => Some(art!("hsr")),
        "nte" => Some(art!("nte")),
        _ => None,
    }
}

/// A preset's banner keeps the preset's colour until the user changes the banner or the colour.
fn accent_from_banner(game: &Game) -> bool {
    let preset = game.preset.as_deref().and_then(presets::find);
    game.banner.is_some() && !preset.is_some_and(|p| p.has_accent(game.accent.as_deref()))
}

/// The most vivid colour area of an image, as `#RRGGBB`.
fn dominant(image: &image::DynamicImage) -> Option<String> {
    // Only ever shrunk: enlarging would blend the vivid pixels away.
    let small =
        if image.width().max(image.height()) > 48 { image.thumbnail(48, 48).to_rgb8() } else { image.to_rgb8() };
    let (mut sum, mut weight) = ([0u64; 3], 0u64);
    for pixel in small.pixels() {
        let [r, g, b] = pixel.0;
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        // Weighted by chroma, so greys and black borders barely count.
        let w = u64::from(max - min).pow(2);
        for (total, value) in sum.iter_mut().zip([r, g, b]) {
            *total += u64::from(value) * w;
        }
        weight += w;
    }
    (weight > 0).then(|| format!("#{:02X}{:02X}{:02X}", sum[0] / weight, sum[1] / weight, sum[2] / weight))
}

fn weekday(cx: &App, day: i64) -> SharedString {
    t(cx, &format!("games.weekdayLong.{}", day.rem_euclid(7)))
}

fn row_id(reminder: &str) -> ElementId {
    SharedString::from(format!("games-row:{reminder}")).into()
}

// ---- The page ----------------------------------------------------------------------------------

fn panel(theme: &Theme) -> Div {
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card));
    div()
        .flex()
        .flex_col()
        .gap(theme.px(10.0))
        .p(theme.px(12.0))
        .rounded(theme.px(theme.card_radius()))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
}

fn caption(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme.text_size(zuno_ui::theme::TextSize::Small))
        .text_color(hsla(theme.tokens().colors.text_tertiary))
        .child(text.into())
}

fn labelled(theme: &Theme, label: SharedString, control: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(theme.px(5.0))
        .child(
            div()
                .text_size(theme.text_size(zuno_ui::theme::TextSize::Small))
                .font_weight(theme.semibold())
                .text_color(hsla(theme.tokens().colors.text_secondary))
                .child(label),
        )
        .child(control)
}

fn field(theme: &Theme, state: &Entity<InputState>, label: SharedString, window: &mut Window, cx: &mut App) -> Div {
    labelled(theme, label.clone(), ui::field(state, label, 32.0, window, cx))
}

/// A bare button with a glyph, as the design draws "Add" and "Delete".
#[allow(clippy::too_many_arguments)]
fn link(
    id: &'static str,
    glyph: &'static str,
    label: SharedString,
    danger: bool,
    filled: bool,
    on: impl Fn(&mut Hub, &mut Window, &mut Context<Hub>) + 'static,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let element: ElementId = id.into();
    let (el, i) = interactive(element.clone(), label.clone(), Some(handler(on_hub(cx, on))), window, cx);
    let theme = Theme::of(cx);
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let color = hsla(if danger { c.danger } else { c.text_secondary });
    let el = el
        .h(s(30.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(s(6.0))
        .px(s(9.0))
        .rounded(theme.radius_control())
        .bg(if filled {
            mix(hsla(c.subtle), hsla(c.subtle_hover), i.hover)
        } else {
            hsla(c.subtle_hover).opacity(i.hover)
        })
        .text_size(theme.text_size(zuno_ui::theme::TextSize::Small))
        .font_weight(theme.semibold())
        .text_color(color)
        .child(Glyph::new(glyph).size(13.0).color(color))
        .child(label)
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    ui::measure(&element, el, window, cx).into_any_element()
}

fn hub_change<T: 'static>(
    cx: &Context<Hub>,
    f: impl Fn(&mut Hub, T, &mut Window, &mut Context<Hub>) + 'static,
) -> impl Fn(T, &mut Window, &mut App) + 'static {
    let view = cx.entity().downgrade();
    move |value, window, cx| {
        let _ = view.update(cx, |hub, cx| f(hub, value, window, cx));
    }
}

fn rotation_card(data: &GameReminders, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let seconds: Vec<SharedString> =
        ROTATE.iter().map(|s| t_with(cx, "games.settings.seconds", &[("count", s)])).collect();
    let selected = ROTATE.iter().position(|s| *s == data.rotate_seconds).unwrap_or(1);
    let rotate = Dropdown::new("games-rotate", seconds, selected, t(cx, "games.settings.rotate"))
        .on_change(|i, _, cx| widget::edit(cx, |d| std::mem::replace(&mut d.rotate_seconds, ROTATE[i]) != ROTATE[i]));
    let orders = [Order::Urgent, Order::Manual];
    let order = Dropdown::new(
        "games-order",
        vec![t(cx, "games.order.urgent"), t(cx, "games.order.manual")],
        usize::from(data.order == Order::Manual),
        t(cx, "games.settings.order"),
    )
    .on_change(move |i, _, cx| widget::edit(cx, |d| std::mem::replace(&mut d.order, orders[i]) != orders[i]));
    let toggle = |id: &'static str, key: &str, on: bool, set: fn(&mut GameReminders, bool), cx: &App| {
        let name = t(cx, key);
        div()
            .flex()
            .items_center()
            .gap(theme.px(8.0))
            .child(Toggle::new(id, on, name.clone()).on_change(move |value, _, cx| {
                widget::edit(cx, |d| {
                    set(d, value);
                    true
                })
            }))
            .child(div().text_size(theme.text_size(zuno_ui::theme::TextSize::Small)).child(name))
    };
    let toggles = div()
        .flex()
        .flex_col()
        .gap(theme.px(6.0))
        .child(toggle("games-skip", "games.settings.skip", data.skip_completed, |d, v| d.skip_completed = v, cx))
        .child(toggle("games-pause", "games.settings.pause", data.pause_on_hover, |d, v| d.pause_on_hover = v, cx));
    panel(&theme)
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(theme.px(14.0))
        .child(labelled(&theme, t(cx, "games.settings.rotate"), rotate).flex_none())
        .child(labelled(&theme, t(cx, "games.settings.order"), order).flex_none())
        .child(toggles)
        .into_any_element()
}

fn games_column(hub: &mut Hub, data: &GameReminders, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let selected = hub.settings.games.game.clone();
    let add = link(
        "games-add",
        "plus",
        t(cx, "games.settings.add"),
        false,
        true,
        |hub, window, cx| hub.add_game(None, window, cx),
        window,
        cx,
    );
    let rows: Vec<AnyElement> = data
        .games
        .iter()
        .map(|game| {
            let id: ElementId = SharedString::from(format!("games-game:{}", game.id)).into();
            let target = game.id.clone();
            let (el, i) = interactive(
                id.clone(),
                game.name.clone(),
                Some(handler(on_hub(cx, move |hub, window, cx| hub.select_game(&target, window, cx)))),
                window,
                cx,
            );
            let on = ui::chosen(&id, selected.as_deref() == Some(game.id.as_str()), window, cx);
            let origin = t(cx, if game.preset.is_some() { "games.settings.preset" } else { "games.settings.custom" });
            let count = plural(cx, "games.settings.reminders", game.reminders.len() as u64, &[]);
            let menu_game = game.id.clone();
            let el = el
                .flex()
                .items_center()
                .gap(s(10.0))
                .p(s(7.0))
                .rounded(s(8.0))
                .bg(mix(hsla(c.subtle_hover).opacity(i.hover), hsla(c.control), on))
                .when(on > 0.0, |el| el.shadow(vec![theme.ring(c.accent.with_opacity(0.4 * on))]))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |hub, e: &MouseDownEvent, _, cx| {
                        hub.open_games_menu(e.position, MenuFor::Game(menu_game.clone()), cx)
                    }),
                )
                .child(widget::game_icon(&theme, game, 28.0, 8.0, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(theme.text_size(zuno_ui::theme::TextSize::Caption))
                                .font_weight(theme.semibold())
                                .child(SharedString::from(game.name.clone())),
                        )
                        .child(caption(&theme, format!("{origin} · {count}"))),
                )
                .when(i.ring, |el| el.child(focus_ring(&theme, s(8.0), 1.0)));
            ui::measure(&id, el, window, cx).into_any_element()
        })
        .collect();
    panel(&theme)
        .w(s(238.0))
        .flex_none()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(theme.text_size(zuno_ui::theme::TextSize::Body))
                        .font_weight(BOLD)
                        .child(t(cx, "games.settings.games")),
                )
                .child(add),
        )
        .children(rows)
        .into_any_element()
}

/// The games to start from. Its own artwork when it has some, else the installed game's icon or
/// its short name on its colour.
fn catalog_panel(hub: &Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let catalog = &hub.settings.games.catalog;
    let offers = presets::search(&catalog.query(cx))
        .into_iter()
        .map(|p| Offer { id: p.id, name: p.name, label: p.name, group: 0, on: false })
        .collect();
    let setup = Setup {
        key: "games-catalog",
        of: |hub| &mut hub.settings.games.catalog,
        search: t(cx, "games.catalog.search"),
        groups: Vec::new(),
        first: 14,
        tile_width: 112.0,
        extra: None,
    };
    let mark = |offer: &Offer, theme: &Theme, cx: &mut App| {
        let side = catalog::MARK;
        if let Some((icon, _)) = preset_art(offer.id) {
            let size = gpui::size(theme.px(side), theme.px(side));
            return img(picture::embedded(format!("games-preset/{}", offer.id), icon, size, Fit::Cover))
                .size(theme.px(side))
                .rounded(theme.px(7.0))
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }
        let game = Game { name: offer.name.into(), preset: Some(offer.id.into()), ..Game::default() };
        widget::game_icon(theme, &game, side, 7.0, cx)
    };
    let choose = |id: &'static str, hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>| {
        hub.add_game(Some(id), window, cx)
    };
    panel(&theme)
        .w_full()
        .mt(theme.px(12.0))
        .child(
            div()
                .text_size(theme.text_size(zuno_ui::theme::TextSize::Body))
                .font_weight(BOLD)
                .child(t(cx, "games.catalog")),
        )
        .child(catalog::grid(catalog, setup, offers, mark, choose, window, cx))
        .child(caption(&theme, t(cx, "games.settings.presetsNote")))
        .into_any_element()
}

fn server_line(game: &Game, cx: &App) -> SharedString {
    let region = t(cx, region_key(game.region));
    let offset = match game.region.offset_minutes() {
        Some(m) => format!(" (UTC{:+})", m / 60),
        None => String::new(),
    };
    let reset = t_with(cx, "games.settings.resetAt", &[("time", &time_text(game.daily_reset))]);
    let day = weekday(cx, i64::from(game.weekly_day));
    let weekly = t_with(cx, "games.settings.weeklyOn", &[("day", &day)]);
    format!("{region} · {reset}{offset} · {weekly}").into()
}

fn region_key(region: Region) -> &'static str {
    match region {
        Region::Asia => "games.region.asia",
        Region::America => "games.region.america",
        Region::Europe => "games.region.europe",
        Region::TwHkMo => "games.region.twhkmo",
        Region::Local => "games.region.local",
    }
}

/// One of the Icon / Banner / Accent slots: click picks, a dropped or pasted image is used.
#[allow(clippy::too_many_arguments)]
fn slot(
    id: &'static str,
    title: SharedString,
    note: SharedString,
    art: AnyElement,
    image: Option<Slot>,
    on: impl Fn(&mut Hub, &mut Window, &mut Context<Hub>) + 'static,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let element: ElementId = id.into();
    let (el, i) = interactive(element.clone(), title.clone(), Some(handler(on_hub(cx, on))), window, cx);
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let el = el
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(s(8.0))
        .p(s(6.0))
        .rounded(s(8.0))
        .bg(hsla(c.subtle_hover).opacity(i.hover))
        .shadow(vec![theme.ring(c.stroke)])
        .child(art)
        .child(
            div()
                .min_w_0()
                .child(
                    div()
                        .text_size(theme.text_size(zuno_ui::theme::TextSize::Small))
                        .font_weight(theme.semibold())
                        .child(title),
                )
                .child(caption(&theme, note).truncate()),
        )
        .when(i.ring, |el| el.child(focus_ring(&theme, s(8.0), 1.0)))
        .when_some(image, |el, image| {
            el.on_drop(cx.listener(move |hub, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    hub.use_file(image, path, cx);
                }
            }))
            .on_key_down(cx.listener(move |hub, e: &zuno_shell::gpui::KeyDownEvent, _, cx| {
                if e.keystroke.modifiers.control && e.keystroke.key == "v" {
                    hub.paste_image(image, cx);
                }
            }))
        });
    ui::measure(&element, el, window, cx).flex_1().min_w_0().into_any_element()
}

fn banner(game: &Game, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let id: ElementId = "games-banner-game".into();
    let (title, i) = interactive(
        id.clone(),
        t(cx, "games.settings.editGame"),
        Some(handler(on_hub(cx, |hub, _, cx| {
            hub.settings.games.rules = !hub.settings.games.rules;
            cx.notify();
        }))),
        window,
        cx,
    );
    let change = link(
        "games-banner-change",
        "imageEditLine",
        t(cx, "games.settings.change"),
        false,
        true,
        |hub, window, cx| hub.pick_image(Slot::Banner, window, cx),
        window,
        cx,
    );
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let color = widget::accent(game, &theme);
    let art = game.banner.as_ref().map(PathBuf::from).filter(|p| picture::is_file(p));
    let has_art = art.is_some();
    let ink = if has_art { c.text_on_accent } else { c.text_primary };
    div()
        .id("games-banner")
        .relative()
        .w_full()
        .h(s(120.0))
        .rounded(s(8.0))
        .bg(linear_gradient(
            90.0,
            linear_color_stop(color.opacity(0.10), 0.0),
            linear_color_stop(color.opacity(0.30), 1.0),
        ))
        .when_some(art, |el, path| {
            el.child(
                img(path)
                    // A picture is never shorter than its width over its ratio: a very flat ratio
                    // frees the height.
                    .aspect_ratio(1000.0)
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h(s(120.0))
                    .rounded(s(8.0))
                    .object_fit(ObjectFit::Cover),
            )
            // Keeps the name readable over any picture.
            .child(div().absolute().bottom_0().left_0().w_full().h(s(70.0)).rounded_b(s(8.0)).bg(
                linear_gradient(
                    180.0,
                    linear_color_stop(hsla(c.scrim).opacity(0.0), 0.0),
                    linear_color_stop(zuno_shell::gpui::black().opacity(0.6), 1.0),
                ),
            ))
        })
        .on_drop(cx.listener(|hub, paths: &ExternalPaths, _, cx| {
            if let Some(path) = paths.paths().first() {
                hub.use_file(Slot::Banner, path, cx);
            }
        }))
        .child(
            div()
                .absolute()
                .left(s(12.0))
                .right(s(12.0))
                .bottom(s(12.0))
                .flex()
                .items_center()
                .gap(s(10.0))
                .child(widget::game_icon(&theme, game, 40.0, 10.0, cx))
                .child(ui::measure(
                    &id,
                    title
                        .min_w_0()
                        .rounded(s(4.0))
                        .text_color(hsla(ink))
                        .child(
                            div()
                                .truncate()
                                .text_size(theme.text_size(zuno_ui::theme::TextSize::Control))
                                .font_weight(BOLD)
                                .child(SharedString::from(game.name.clone())),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(s(4.0))
                                .text_size(theme.text_size(zuno_ui::theme::TextSize::Small))
                                .child(Glyph::new("clockLine").size(10.0).color(hsla(ink)))
                                .child(div().truncate().child(server_line(game, cx)))
                                .child(Glyph::new("edit").size(10.0).color(hsla(ink))),
                        )
                        .when(i.ring, |el| el.child(focus_ring(&theme, s(4.0), 1.0))),
                    window,
                    cx,
                )),
        )
        .child(
            div()
                .absolute()
                .top(s(8.0))
                .right(s(8.0))
                .rounded(theme.radius_control())
                // Readable over any picture.
                .when(has_art, |el| el.bg(hsla(c.card_solid).opacity(0.85)))
                .child(change),
        )
        .into_any_element()
}

fn game_column(
    hub: &mut Hub,
    data: &GameReminders,
    game: &Game,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let banner = banner(game, window, cx);

    let icon_art = widget::game_icon(&theme, game, 32.0, 8.0, cx);
    let banner_art = match game.banner.as_ref().map(PathBuf::from).filter(|p| picture::is_file(p)) {
        Some(path) => img(picture::file(&path, gpui::size(s(48.0), s(32.0)), Fit::Cover))
            .aspect_ratio(1.5)
            .w(s(48.0))
            .h(s(32.0))
            .rounded(s(6.0))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div().w(s(48.0)).h(s(32.0)).rounded(s(6.0)).bg(hsla(c.subtle)).into_any_element(),
    };
    let color = widget::accent(game, &theme);
    let initial = game
        .accent
        .as_deref()
        .and_then(zuno_core::tokens::Rgba::parse)
        .map_or(c.accent.rgb(), zuno_core::tokens::Rgba::rgb);
    let accent_art = div()
        .size(s(30.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(color)
        .child(Glyph::new("pipette").size(14.0).color(hsla(c.text_on_accent)))
        .into_any_element();
    let slots = div()
        .flex()
        .gap(s(8.0))
        .child(slot(
            "games-slot-icon",
            t(cx, "games.settings.icon"),
            "256 × 256".into(),
            icon_art,
            Some(Slot::Icon),
            |hub, window, cx| hub.pick_image(Slot::Icon, window, cx),
            window,
            cx,
        ))
        .child(slot(
            "games-slot-banner",
            t(cx, "games.settings.banner"),
            "1200 × 550".into(),
            banner_art,
            Some(Slot::Banner),
            |hub, window, cx| hub.pick_image(Slot::Banner, window, cx),
            window,
            cx,
        ))
        .child(slot(
            "games-slot-accent",
            t(cx, "games.settings.accent"),
            t(cx, if accent_from_banner(game) { "games.settings.fromBanner" } else { "games.settings.pickColor" }),
            accent_art,
            None,
            move |hub, window, cx| hub.pick_game_accent(initial, window, cx),
            window,
            cx,
        ));
    let drop_hint = div()
        .flex()
        .items_center()
        .gap(s(6.0))
        .child(Glyph::new("uploadLine").size(12.0).color(hsla(c.text_tertiary)))
        .child(caption(&theme, t(cx, "games.settings.dropHint")));

    // Server and reset rules.
    let inputs = &hub.settings.games.inputs;
    let (name, short, reset) = (inputs.game_name.clone(), inputs.game_short.clone(), inputs.reset.clone());
    let region = Dropdown::new(
        "games-region",
        Region::ALL.iter().map(|r| t(cx, region_key(*r))).collect(),
        Region::ALL.iter().position(|r| *r == game.region).unwrap_or(0),
        t(cx, "games.settings.server"),
    )
    .on_change(hub_change(cx, |hub, i: usize, _, cx| hub.edit_game(cx, |g| g.region = Region::ALL[i])));
    let weekday = Dropdown::new(
        "games-weekday",
        (0..7).map(|d| weekday(cx, d)).collect(),
        usize::from(game.weekly_day % 7),
        t(cx, "games.settings.weekly"),
    )
    .on_change(hub_change(cx, |hub, i: usize, _, cx| hub.edit_game(cx, |g| g.weekly_day = i as u8)));
    let rules = div()
        .flex()
        .flex_col()
        .gap(s(8.0))
        .child(
            div()
                .flex()
                .gap(s(8.0))
                .child(field(&theme, &name, t(cx, "games.settings.name"), window, cx))
                .child(field(&theme, &short, t(cx, "games.settings.short"), window, cx).flex_none().w(s(80.0))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(s(8.0))
                .child(labelled(&theme, t(cx, "games.settings.server"), region).flex_none())
                .child(field(&theme, &reset, t(cx, "games.settings.reset"), window, cx).flex_none().w(s(80.0)))
                .child(labelled(&theme, t(cx, "games.settings.weekly"), weekday).flex_none()),
        );

    // Reminders.
    let add = link(
        "games-add-reminder",
        "plus",
        t(cx, "games.settings.addReminder"),
        false,
        true,
        |hub, window, cx| hub.edit_reminder(None, window, cx),
        window,
        cx,
    );
    let editing = hub.settings.games.form.as_ref().map(|f| f.original.id.clone());
    let dragged = hub.settings.games.drag.as_ref().filter(|d| d.active).map(|d| d.id.clone());
    let clock = widget::clock();
    let rows: Vec<AnyElement> = game
        .reminders
        .iter()
        .map(|r| {
            let id = row_id(&r.id);
            let target = r.id.clone();
            let (el, i) = interactive(
                id.clone(),
                r.name.clone(),
                Some(handler(on_hub(cx, move |hub, window, cx| hub.edit_reminder(Some(&target), window, cx)))),
                window,
                cx,
            );
            let on = ui::chosen(&id, editing.as_deref() == Some(r.id.as_str()), window, cx);
            let summary = summary(game, r, &clock, cx);
            let (menu_id, drag_id, toggle_id) = (r.id.clone(), r.id.clone(), r.id.clone());
            let game_id = game.id.clone();
            let toggle = Toggle::new(SharedString::from(format!("games-on:{}", r.id)), r.enabled, r.name.clone())
                .on_change(move |value, _, cx| widget::edit(cx, |d| d.set_enabled(&game_id, &toggle_id, value)));
            let el = el
                .flex()
                .items_center()
                .gap(s(10.0))
                .p(s(7.0))
                .rounded(s(8.0))
                .bg(mix(hsla(c.subtle_hover).opacity(i.hover), hsla(c.accent_glow), on))
                .tooltip(zuno_ui::components::Tooltip::text(t(cx, "games.settings.rowHint")))
                .when(dragged.as_deref() == Some(r.id.as_str()), |el| el.opacity(0.5))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |hub, e: &MouseDownEvent, _, cx| {
                        hub.open_games_menu(e.position, MenuFor::Reminder(menu_id.clone()), cx)
                    }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |hub, e: &MouseDownEvent, _, cx| {
                        hub.settings.games.drag = Some(Drag { id: drag_id.clone(), from: e.position, active: false });
                        cx.notify();
                    }),
                )
                .child(Glyph::new("dragLines").size(12.0).color(hsla(c.text_tertiary)))
                .child(
                    div()
                        .flex_none()
                        .size(s(28.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(s(7.0))
                        .bg(color.opacity(0.12))
                        .child(Glyph::new(widget::type_glyph(&r.schedule)).size(14.0).color(color)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(!r.enabled, |el| el.text_color(hsla(c.text_tertiary)))
                        .child(
                            div()
                                .truncate()
                                .text_size(theme.text_size(zuno_ui::theme::TextSize::Caption))
                                .font_weight(theme.semibold())
                                .child(SharedString::from(r.name.clone())),
                        )
                        .child(caption(&theme, summary).truncate()),
                )
                .child(
                    // The switch is its own control inside the row.
                    div()
                        .id(SharedString::from(format!("games-on-slot:{}", r.id)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(toggle),
                )
                .when(i.ring, |el| el.child(focus_ring(&theme, s(8.0), 1.0)));
            let bounds = bounds_state(&id, window, cx);
            ui::measure(&id, measured(el, &bounds), window, cx).into_any_element()
        })
        .collect();
    let _ = data;
    panel(&theme)
        .flex_1()
        .min_w(s(360.0))
        .child(banner)
        .child(slots)
        .child(drop_hint)
        .when(hub.settings.games.rules, |el| el.child(rules))
        .child(div().h(s(1.0)).bg(hsla(c.stroke)))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(theme.text_size(zuno_ui::theme::TextSize::Body))
                        .font_weight(BOLD)
                        .child(t(cx, "games.settings.list")),
                )
                .child(add),
        )
        .child(div().flex().flex_col().gap(s(2.0)).children(rows))
        .into_any_element()
}

/// "Energy · +1 every 6 min · cap 300", "Weekly · Monday 04:00 · 3", "Every 42 days · next Dec 15".
fn summary(game: &Game, r: &Reminder, clock: &zuno_core::widgets::games::Clock, cx: &App) -> String {
    let kind = t(cx, widget::type_key(&r.schedule)).to_string();
    let reset = time_text(game.daily_reset);
    let goal = r.goal.as_ref().map(|g| {
        if g.unit.is_empty() {
            t_with(cx, "games.settings.goalSummary", &[("goal", &g.target)]).to_string()
        } else {
            format!("{} {}", g.target, g.unit)
        }
    });
    let mut parts = match r.schedule {
        Schedule::Energy { cap, minutes, .. } => vec![
            kind,
            t_with(cx, "games.settings.regen", &[("minutes", &minutes)]).to_string(),
            t_with(cx, "games.settings.capSummary", &[("cap", &cap)]).to_string(),
        ],
        Schedule::Daily => vec![kind, t_with(cx, "games.settings.resets", &[("time", &reset)]).to_string()],
        Schedule::Weekly { day } => {
            let day = weekday(cx, i64::from(day.unwrap_or(game.weekly_day)));
            vec![kind, format!("{day} {reset}")]
        }
        Schedule::Every { days, .. } => {
            let next = widget::short_date(cx, clock, engine::due(game, r, clock));
            vec![
                plural(cx, "games.everyDays", u64::from(days), &[]).to_string(),
                t_with(cx, "games.settings.nextOn", &[("date", &next)]).to_string(),
            ]
        }
        Schedule::Monthly { .. } => {
            let left = (engine::due(game, r, clock) - clock.now).max(0);
            vec![
                t(cx, "games.monthlyPass").to_string(),
                plural(cx, "games.daysLeft", ((left + 86_399) / 86_400) as u64, &[]).to_string(),
            ]
        }
        Schedule::Event { starts, ends } => {
            let ends = widget::month_day(cx, ends.month, ends.day);
            let range = match starts {
                Some(s) => format!("{} – {ends}", widget::month_day(cx, s.month, s.day)),
                None => t_with(cx, "games.ends", &[("date", &ends)]).to_string(),
            };
            vec![kind, range]
        }
    };
    parts.extend(goal);
    parts.join(" · ")
}

fn segmented<T: Copy + PartialEq + 'static>(
    options: [(T, &'static str); 3],
    current: T,
    set_value: fn(&mut Form, T),
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let options: Vec<_> = options.into_iter().collect();
    let chosen = options.iter().position(|(value, _)| *value == current);
    let surface = div().rounded(theme.radius_control()).bg(hsla(c.control)).shadow(vec![theme.ring(c.stroke)]);
    let group = options.first().map(|(_, key)| *key).unwrap_or_default();
    let light = ui::segment_light(
        SharedString::from(format!("games-seg-light:{group}")),
        chosen,
        options.len(),
        s(3.0),
        s(2.0),
        surface,
        window,
        cx,
    );
    let segments: Vec<AnyElement> = options
        .into_iter()
        .map(|(value, key)| {
            let id: ElementId = SharedString::from(format!("games-seg:{key}")).into();
            let (el, i) = interactive(
                id.clone(),
                t(cx, key),
                Some(handler(on_hub(cx, move |hub, _, cx| {
                    if let Some(form) = hub.settings.games.form.as_mut() {
                        set_value(form, value);
                        cx.notify();
                    }
                }))),
                window,
                cx,
            );
            let on = value == current;
            let el = el
                .flex_1()
                .h(s(28.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius_control())
                .text_size(theme.text_size(zuno_ui::theme::TextSize::Small))
                .map(|el| {
                    if on {
                        el.font_weight(theme.semibold())
                    } else {
                        el.text_color(hsla(c.text_secondary)).bg(hsla(c.subtle_hover).opacity(i.hover))
                    }
                })
                .child(t(cx, key))
                .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
            ui::measure(&id, el, window, cx).flex_1().into_any_element()
        })
        .collect();
    div()
        .relative()
        .flex()
        .p(s(3.0))
        .gap(s(2.0))
        .rounded(theme.radius_control())
        .bg(hsla(c.subtle))
        .children(light)
        .children(segments)
        .into_any_element()
}

fn type_grid(current: Kind, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut rows = Vec::new();
    for chunk in Kind::ALL.chunks(3) {
        let cells: Vec<AnyElement> = chunk
            .iter()
            .map(|&kind| {
                let schedule = kind.sample();
                let label = t(cx, widget::type_key(&schedule));
                let id: ElementId = SharedString::from(format!("games-type:{}", widget::type_key(&schedule))).into();
                let (el, i) = interactive(
                    id.clone(),
                    label.clone(),
                    Some(handler(on_hub(cx, move |hub, _, cx| {
                        if let Some(form) = hub.settings.games.form.as_mut() {
                            form.kind = kind;
                            cx.notify();
                        }
                    }))),
                    window,
                    cx,
                );
                let on = ui::chosen(&id, kind == current, window, cx);
                let ink = mix(hsla(c.text_secondary), hsla(c.accent_glyph), on);
                let el = el
                    .flex_1()
                    .h(s(50.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(s(4.0))
                    .rounded(theme.radius_control())
                    .bg(mix(hsla(c.subtle_hover).opacity(i.hover), hsla(c.accent_glow), on))
                    .shadow(vec![theme.ring(c.accent.mix(on, c.stroke))])
                    .text_size(theme.text_size(zuno_ui::theme::TextSize::Small))
                    .font_weight(theme.semibold())
                    .text_color(ink)
                    .child(Glyph::new(widget::type_glyph(&schedule)).size(15.0).color(ink))
                    .child(label)
                    .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
                ui::measure(&id, el, window, cx).flex_1().into_any_element()
            })
            .collect();
        rows.push(div().flex().gap(s(8.0)).children(cells));
    }
    div().flex().flex_col().gap(s(8.0)).children(rows).into_any_element()
}

/// The editor's on/off line.
fn switch_line(
    theme: &Theme,
    id: &'static str,
    label: SharedString,
    on: bool,
    set_value: fn(&mut Form, bool),
    cx: &mut Context<Hub>,
) -> Div {
    let toggle = Toggle::new(id, on, label.clone()).on_change(hub_change(cx, move |hub, value, _, cx| {
        if let Some(form) = hub.settings.games.form.as_mut() {
            set_value(form, value);
            cx.notify();
        }
    }));
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(div().text_size(theme.text_size(zuno_ui::theme::TextSize::Caption)).child(label))
        .child(toggle)
}

fn schedule_fields(
    hub: &mut Hub,
    game: &Game,
    form: &Form,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let i = &hub.settings.games.inputs;
    let [cap, minutes, current, stored_cap, stored_minutes, stored, days, starts, date] =
        [&i.cap, &i.minutes, &i.current, &i.stored_cap, &i.stored_minutes, &i.stored, &i.days, &i.starts, &i.date]
            .map(Clone::clone);
    let mut pair = |a: &Entity<InputState>, ak: &str, b: &Entity<InputState>, bk: &str, cx: &mut Context<Hub>| {
        let (ak, bk) = (t(cx, ak), t(cx, bk));
        div()
            .flex()
            .gap(s(8.0))
            .child(field(&theme, a, ak, window, cx))
            .child(field(&theme, b, bk, window, cx))
            .into_any_element()
    };
    match form.kind {
        Kind::Energy => vec![
            pair(&cap, "games.form.cap", &minutes, "games.form.minutes", cx),
            pair(&current, "games.form.current", &stored, "games.form.stored", cx),
            pair(&stored_cap, "games.form.storedCap", &stored_minutes, "games.form.storedMinutes", cx),
        ],
        Kind::Daily => Vec::new(),
        Kind::Weekly => {
            let mut options = vec![t(cx, "games.form.gameDay")];
            options.extend((0..7).map(|d| weekday(cx, d)));
            let selected = form.day.map_or(0, |d| usize::from(d % 7) + 1);
            let day = Dropdown::new("games-form-day", options, selected, t(cx, "games.settings.weekly")).on_change(
                hub_change(cx, |hub, i: usize, _, cx| {
                    if let Some(form) = hub.settings.games.form.as_mut() {
                        form.day = i.checked_sub(1).map(|d| d as u8);
                        cx.notify();
                    }
                }),
            );
            vec![labelled(&theme, t(cx, "games.settings.weekly"), day).flex_none().into_any_element()]
        }
        Kind::Every => {
            let row = pair(&days, "games.form.repeat", &date, "games.form.nextReset", cx);
            let mut out = vec![row];
            // The three resets after the next one.
            if let (Some(anchor), Ok(n)) = (Date::parse(&text(&date, cx)), text(&days, cx).parse::<u32>()) {
                let clock = widget::clock();
                let first = clock.next_every(game.region, anchor, n, game.daily_reset);
                let step = i64::from(n.max(1)) * 86_400;
                let then: Vec<String> =
                    (1..=3).map(|k| widget::short_date(cx, &clock, first + k * step).to_string()).collect();
                out.push(
                    caption(&theme, t_with(cx, "games.form.then", &[("dates", &then.join(", "))])).into_any_element(),
                );
            }
            out
        }
        Kind::Monthly => {
            vec![field(&theme, &date, t(cx, "games.form.ends"), window, cx).flex_none().into_any_element()]
        }
        Kind::Event => vec![pair(&starts, "games.form.starts", &date, "games.form.ends", cx)],
    }
}

fn editor(hub: &mut Hub, game: &Game, window: &mut Window, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let form = hub.settings.games.form.clone()?;
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let new = form.original.id.is_empty();
    let i = &hub.settings.games.inputs;
    let (name, goal, unit, progress) = (i.name.clone(), i.goal.clone(), i.unit.clone(), i.progress.clone());
    let title = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(s(8.0))
        .child(
            div()
                .text_size(theme.text_size(zuno_ui::theme::TextSize::Body))
                .font_weight(BOLD)
                .child(t(cx, if new { "games.form.new" } else { "games.form.edit" })),
        )
        .child(
            div()
                .min_w_0()
                .flex()
                .items_center()
                .gap(s(6.0))
                .child(widget::game_icon(&theme, game, 18.0, 5.0, cx))
                .child(caption(&theme, game.name.clone()).truncate()),
        );
    let separator = || div().h(s(1.0)).bg(hsla(c.stroke));
    let mut body = panel(&theme)
        .w(s(330.0))
        .flex_none()
        .child(title)
        .child(field(&theme, &name, t(cx, "games.settings.name"), window, cx).flex_none())
        .child(labelled(&theme, t(cx, "games.form.type"), type_grid(form.kind, window, cx)).flex_none())
        .children(schedule_fields(hub, game, &form, window, cx))
        .child(separator());
    if form.kind != Kind::Energy {
        body = body.child(switch_line(
            &theme,
            "games-track",
            t(cx, "games.form.track"),
            form.track,
            |f, v| f.track = v,
            cx,
        ));
        if form.track {
            body = body.child(
                div()
                    .flex()
                    .gap(s(8.0))
                    .child(field(&theme, &progress, t(cx, "games.form.progress"), window, cx))
                    .child(field(&theme, &goal, t(cx, "games.form.goal"), window, cx))
                    .child(field(&theme, &unit, t(cx, "games.form.unit"), window, cx)),
            );
        }
        body = body.child(separator());
    }
    body = body.child(switch_line(
        &theme,
        "games-notify",
        t(cx, "games.form.notify"),
        form.notify.is_some(),
        |f, v| f.notify = v.then_some(Notify { when: NotifyWhen::Due, only_if_open: true }),
        cx,
    ));
    if let Some(notify) = form.notify {
        const WHEN: [NotifyWhen; 3] = [NotifyWhen::Due, NotifyWhen::HourBefore, NotifyWhen::DayBefore];
        let energy = form.kind == Kind::Energy;
        let when = Dropdown::new(
            "games-when",
            [if energy { "games.notify.full" } else { "games.notify.due" }, "games.notify.hour", "games.notify.day"]
                .map(|k| t(cx, k))
                .to_vec(),
            WHEN.iter().position(|w| *w == notify.when).unwrap_or(0),
            t(cx, "games.form.when"),
        )
        .on_change(hub_change(cx, |hub, i: usize, _, cx| {
            if let Some(notify) = hub.settings.games.form.as_mut().and_then(|f| f.notify.as_mut()) {
                notify.when = WHEN[i];
                cx.notify();
            }
        }));
        let only = Dropdown::new(
            "games-only",
            vec![t(cx, "games.notify.open"), t(cx, "games.notify.always")],
            usize::from(!notify.only_if_open),
            t(cx, "games.form.onlyIf"),
        )
        .on_change(hub_change(cx, |hub, i: usize, _, cx| {
            if let Some(notify) = hub.settings.games.form.as_mut().and_then(|f| f.notify.as_mut()) {
                notify.only_if_open = i == 0;
                cx.notify();
            }
        }));
        body = body.child(
            div()
                .flex()
                .flex_wrap()
                .gap(s(8.0))
                .child(labelled(&theme, t(cx, "games.form.when"), when).flex_none())
                .when(!energy, |el| el.child(labelled(&theme, t(cx, "games.form.onlyIf"), only).flex_none())),
        );
    }
    let priority = segmented(
        [
            (Priority::Low, "games.priority.low"),
            (Priority::Normal, "games.priority.normal"),
            (Priority::High, "games.priority.high"),
        ],
        form.priority,
        |f, v| f.priority = v,
        window,
        cx,
    );
    let delete = (!new).then(|| {
        link(
            "games-delete",
            "trash",
            t(cx, "games.form.delete"),
            true,
            false,
            |hub, _, cx| {
                let ui = &mut hub.settings.games;
                let (Some(game), Some(form)) = (ui.game.clone(), ui.form.take()) else { return };
                widget::edit(cx, |d| d.remove_reminder(&game, &form.original.id));
                cx.notify();
            },
            window,
            cx,
        )
    });
    let valid = hub.drafted(cx).is_some();
    let actions = div()
        .flex()
        .items_center()
        .gap(s(8.0))
        .children(delete)
        .child(div().flex_1())
        .child(Button::secondary("games-cancel", t(cx, "games.form.cancel")).wide().on_click(on_hub(
            cx,
            |hub, _, cx| {
                hub.settings.games.form = None;
                cx.notify();
            },
        )))
        .child(
            Button::primary("games-save", t(cx, "games.form.save"))
                .wide()
                .disabled(!valid)
                .on_click(on_hub(cx, |hub, window, cx| hub.save_reminder(window, cx))),
        );
    body = body
        .child(separator())
        .child(switch_line(
            &theme,
            "games-rotation",
            t(cx, "games.form.rotation"),
            form.rotation,
            |f, v| f.rotation = v,
            cx,
        ))
        .child(labelled(&theme, t(cx, "games.form.priority"), priority).flex_none())
        .when(hub.settings.games.failed && !valid, |el| {
            el.child(caption(&theme, t(cx, "games.form.invalid")).text_color(hsla(c.danger)))
        })
        .child(actions);
    Some(body.into_any_element())
}

/// The whole page.
pub fn page(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let Some(data) = data(cx) else { return Vec::new() };
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let header = super::widget_header(
        WidgetKind::GameReminders,
        "games.settings.intro",
        Some(rotation_card(&data, cx).into_any_element()),
        cx,
    );
    let game = hub.settings.games.game.as_ref().and_then(|id| data.game(id)).cloned();
    let mut columns = div().flex().flex_wrap().items_start().gap(s(18.0)).child(games_column(hub, &data, window, cx));
    if let Some(game) = &game {
        columns = columns.child(game_column(hub, &data, game, window, cx)).children(editor(hub, game, window, cx));
    }
    let drag = hub.settings.games.drag.is_some().then(|| {
        ui::window_pointer(cx.entity().downgrade(), Hub::drag_reminder, Some(Hub::drop_reminder)).into_any_element()
    });
    let offers = catalog_panel(hub, window, cx);
    let mut out = vec![header, columns.into_any_element(), offers];
    out.extend(drag);
    out
}

type MenuAction = Box<dyn Fn(&mut Hub, &mut Window, &mut Context<Hub>)>;

/// The right-click and preset menus, over the whole window.
pub fn overlays(hub: &Hub, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let menu = hub.settings.games.menu.as_ref()?;
    let entry = |label: SharedString, f: MenuAction| MenuEntry::new(label, on_hub(cx, f));
    let entries = match &menu.target {
        MenuFor::Reminder(id) => {
            let (copy, remove) = (id.clone(), id.clone());
            vec![
                entry(
                    t(cx, "games.menu.duplicate"),
                    Box::new(move |hub, window, cx| {
                        let Some(game) = hub.settings.games.game.clone() else { return };
                        let mut new = None;
                        widget::edit(cx, |d| {
                            new = d.duplicate_reminder(&game, &copy);
                            new.is_some()
                        });
                        if let Some(new) = new {
                            hub.edit_reminder(Some(&new), window, cx);
                        }
                    }),
                ),
                entry(
                    t(cx, "games.form.delete"),
                    Box::new(move |hub, _, cx| {
                        let Some(game) = hub.settings.games.game.clone() else { return };
                        widget::edit(cx, |d| d.remove_reminder(&game, &remove));
                        if hub.settings.games.form.as_ref().is_some_and(|f| f.original.id == remove) {
                            hub.settings.games.form = None;
                        }
                        cx.notify();
                    }),
                )
                .danger(),
            ]
        }
        MenuFor::Game(id) => {
            let remove = id.clone();
            vec![
                entry(
                    t(cx, "games.menu.removeGame"),
                    Box::new(move |hub, window, cx| hub.remove_game(remove.clone(), window, cx)),
                )
                .danger(),
            ]
        }
    };
    let close = on_hub(cx, |hub, _, cx| {
        if let Some(menu) = hub.settings.games.menu.as_mut() {
            menu.open = false;
            cx.notify();
        }
    });
    Some(ContextMenu::new("games-menu", menu.open, menu.at, entries, close).into_any_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_times_parse_and_print() {
        assert_eq!(parse_time("04:00"), Some(240));
        assert_eq!(parse_time(" 5:30 "), Some(330));
        assert_eq!(parse_time("24:00"), None);
        assert_eq!(parse_time("four"), None);
        assert_eq!(time_text(330), "05:30");
    }

    #[test]
    fn the_accent_comes_from_the_vivid_part_of_the_banner() {
        let mut art = image::RgbImage::from_pixel(8, 8, image::Rgb([20, 20, 20]));
        art.put_pixel(0, 0, image::Rgb([200, 40, 120]));
        assert_eq!(dominant(&art.into()).as_deref(), Some("#C82878"));
        assert_eq!(dominant(&image::RgbImage::new(4, 4).into()), None);
    }
}
