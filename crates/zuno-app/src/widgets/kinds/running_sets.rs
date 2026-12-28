//! Running sets: each set in use as its emblem and its apps, the open ones lit. A set keeps the dock
//! organised, so its closed apps are only calm, never missing. An app's icon brings its window
//! forward or opens it, the set opens in the hub, and "Open all" lives in the menu.

use zuno_core::{
    dock::view::active_set,
    hub::{RunningSetView, SetAppView},
    tokens::Rgba,
    widgets::{PANEL_WIDTH, WidgetSize},
    window::desktop,
};
use zuno_shell::gpui::{
    AnyElement, App, Background, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Window, div, img, linear_color_stop, linear_gradient, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    actions::ShowContextMenu,
    components::{AppIcon, Badge, Glyph, Handler, ItemKind, ScrollArea, Tooltip},
    i18n::t,
    motion::{self, Transition, animate},
    style::{focus_ring, mix},
    theme::hsla,
};

use super::super::{Host, Live, MenuTarget, Spec};
use crate::{
    hub::ui::{self, handler, interactive},
    picture,
    state::Store,
};

pub const SPEC: Spec = Spec { key: "runningSets", label: "widgets.kind.runningSets", glyph: "layers" };

// ---- Pieces shared with the dock well and the rail ---------------------------------------------

/// The set's own colour, by its place among the sets.
fn color(set_id: &str, theme: &Theme, cx: &App) -> Rgba {
    let c = &theme.tokens().colors;
    let place = Store::of(cx).config.sets.iter().position(|s| s.id == set_id).unwrap_or(0);
    [c.accent, c.chart_memory, c.chart_gpu, c.icon_folder][place % 4]
}

/// The set's mark: the sets glyph on a tint of its colour. `strength` 1 is a set in use.
pub fn emblem(set_id: &str, size: f32, strength: f32, theme: &Theme, cx: &App) -> AnyElement {
    let color = hsla(color(set_id, theme, cx));
    div()
        .flex_none()
        .size(theme.px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.px(theme.corners((size * 0.3).round())))
        .bg(color.opacity(0.08 + 0.1 * strength))
        .child(Glyph::new(SPEC.glyph).size((size * 0.62).round()).color(color.opacity(0.55 + 0.45 * strength)))
        .into_any_element()
}

fn item_kind(app: &SetAppView) -> ItemKind {
    match app.kind {
        "folder" => ItemKind::Folder,
        "script" => ItemKind::Script,
        _ => ItemKind::App,
    }
}

/// An app's icon: in colour while it is open (`lit` 1), a quiet grey otherwise.
pub fn icon(app: &SetAppView, size: f32, lit: f32, theme: &Theme) -> AnyElement {
    let side = theme.px(size);
    let calm = 0.5;
    let Some(stem) = &app.icon else {
        return div()
            .flex_none()
            .opacity(motion::lerp(calm, 1.0, lit))
            .child(AppIcon::new(item_kind(app), None).size(size))
            .into_any_element();
    };
    let layer = |grey: bool, opacity: f32| {
        let kind = item_kind(app);
        img(picture::catalog(stem, side, theme))
            .absolute()
            .top_0()
            .left_0()
            .size(side)
            .grayscale(grey)
            .opacity(opacity)
            .with_fallback(move || AppIcon::new(kind, None).size(size).into_any_element())
    };
    div()
        .flex_none()
        .relative()
        .size(side)
        .when(lit < 1.0, |el| el.child(layer(true, calm * (1.0 - lit))))
        .when(lit > 0.0, |el| el.child(layer(false, lit.min(1.0))))
        .into_any_element()
}

/// How lit an app is now, easing when it opens or closes.
pub fn lit(surface: &str, set_id: &str, app: &SetAppView, window: &mut Window, cx: &mut App) -> f32 {
    let id = SharedString::from(format!("{surface}:lit:{set_id}:{}", app.id));
    animate(id, f32::from(u8::from(app.window.is_some())), Transition::data(cx), window, cx)
}

/// The apps that fit in `slots` places, in the set's order. When they do not all fit the open ones
/// go first and the last place counts the rest.
pub fn fitting(apps: &[SetAppView], slots: usize) -> (Vec<&SetAppView>, usize) {
    if apps.len() <= slots {
        return (apps.iter().collect(), 0);
    }
    let room = slots.saturating_sub(1);
    let mut picked: Vec<usize> = (0..apps.len()).collect();
    picked.sort_by_key(|&i| apps[i].window.is_none());
    picked.truncate(room);
    picked.sort_unstable();
    (picked.into_iter().map(|i| &apps[i]).collect(), apps.len() - room)
}

/// The rail's live icon: the apps of the first set, and how many sets are in use.
pub fn rail(sets: &[RunningSetView], window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let Some(set) = sets.first() else {
        let ink = hsla(theme.tokens().colors.text_tertiary);
        return vec![Glyph::new(SPEC.glyph).size(18.0).color(ink).into_any_element()];
    };
    let mut apps: Vec<&SetAppView> = set.apps.iter().collect();
    apps.sort_by_key(|a| a.window.is_none());
    apps.truncate(4);
    let size = if apps.len() == 1 { 24.0 } else { 14.0 };
    let icons: Vec<AnyElement> = apps
        .into_iter()
        .map(|app| {
            let lit = lit("rail", &set.set_id, app, window, cx);
            icon(app, size, lit, &theme)
        })
        .collect();
    let grid = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap(s(3.0))
        .w(s(size * 2.0 + 3.0))
        .children(icons)
        .into_any_element();
    let mut parts = vec![grid];
    if sets.len() > 1 {
        let badge = div().absolute().right(s(-6.0)).bottom(s(-4.0)).child(Badge::count(sets.len()));
        parts.push(badge.into_any_element());
    }
    parts
}

/// Brings the app's window forward, or opens the app when it has none.
fn open_app(app: &SetAppView, cx: &mut App) {
    if let Some(window) = app.window.filter(|w| desktop::is_window(*w)) {
        desktop::activate(window);
        return;
    }
    let store = Store::of(cx);
    let Some(item) = store.find_item(&app.id) else { return };
    let recent = store.recent_path();
    // ShellExecute can block on slow shell extensions: keep the UI thread free.
    std::thread::spawn(move || match zuno_core::launch::launch(&item) {
        Ok(()) => crate::state::record_recent(&recent, &item),
        Err(e) => eprintln!("set app launch {} failed: {e}", item.name),
    });
}

// ---- Layout ------------------------------------------------------------------------------------

/// How a set's tile is laid out, by the height it has.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Form {
    /// The emblem and the name over the apps.
    Stacked,
    /// The emblem beside the name and the apps.
    Beside,
    /// The emblem beside the apps; the name is in the tooltip.
    Bare,
}

/// Where everything of one set's tile goes, logical px from the tile's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    form: Form,
    pad: f32,
    emblem: f32,
    /// Font size of the name.
    name: f32,
    /// The box the apps fill: left, top, width and height.
    apps: (f32, f32, f32, f32),
    /// Between apps.
    gap: f32,
}

/// Where one app goes: left, top, width and height.
type Cell = (f32, f32, f32, f32);

/// Sets shown at once; more scroll.
const IN_VIEW: usize = 3;
/// The smallest app that is still easy to see and hit.
const LEAST: f32 = 20.0;
/// A line of names under the icons.
const LABEL: f32 = 14.0;

/// Where the apps of a set show their names: all of them or none.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Names {
    Beside,
    Under,
    /// In the tooltip.
    Hidden,
}

impl Names {
    fn of(cells: &[Cell]) -> Self {
        if cells.iter().all(|c| c.2 >= 92.0 && c.2 >= 1.6 * c.3) {
            Self::Beside
        } else if cells.iter().all(|c| c.2 >= 50.0 && c.3 >= 54.0) {
            Self::Under
        } else {
            Self::Hidden
        }
    }
}

/// Room inside a card of the desktop or of the hub panel.
fn room(size: WidgetSize, desktop: bool) -> (f32, f32) {
    let pad = card_pad(size);
    let (w, h) = if desktop {
        size.size_for(zuno_core::widgets::WidgetKind::RunningSets)
    } else {
        (PANEL_WIDTH, size.panel_height())
    };
    (w - 2.0 * pad, h - 2.0 * pad)
}

/// The shared card's padding.
fn card_pad(size: WidgetSize) -> f32 {
    match size {
        WidgetSize::Small => 10.0,
        WidgetSize::Medium => 12.0,
        WidgetSize::Large => 16.0,
    }
}

/// Between two sets.
fn set_gap(size: WidgetSize) -> f32 {
    if size == WidgetSize::Small { 6.0 } else { 8.0 }
}

/// How the sets share a card: tiles of one size in even columns.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    columns: usize,
    tile: (f32, f32),
    gap: f32,
    /// More lines than fit; they scroll.
    scrolls: bool,
}

impl Grid {
    fn new(size: WidgetSize, desktop: bool, sets: usize, (width, height): (f32, f32)) -> Self {
        let gap = set_gap(size);
        let sets = sets.max(1);
        // A Small panel card is one row high: up to three sets stand side by side.
        let (columns, in_view) = match (size, desktop) {
            (WidgetSize::Small, false) if sets <= IN_VIEW => (sets, 1),
            (WidgetSize::Small, false) => (2, 2),
            _ => (1, IN_VIEW),
        };
        let lines = sets.div_ceil(columns);
        let share = |room: f32, parts: usize| (room - gap * (parts - 1) as f32) / parts as f32;
        let tile = (share(width, columns), share(height, lines.min(in_view)));
        Self { columns, tile, gap, scrolls: lines > in_view }
    }

    fn at(&self, index: usize) -> (f32, f32) {
        let place = |i: usize, side: f32| i as f32 * (side + self.gap);
        (place(index % self.columns, self.tile.0), place(index / self.columns, self.tile.1))
    }

    fn height(&self, sets: usize) -> f32 {
        sets.div_ceil(self.columns) as f32 * (self.tile.1 + self.gap) - self.gap
    }
}

impl Plan {
    fn new(width: f32, height: f32) -> Self {
        let pad = (height * 0.1).clamp(5.0, 12.0).round();
        let (w, h) = (width - 2.0 * pad, height - 2.0 * pad);
        let gap = if h >= 70.0 { 6.0 } else { 4.0 };
        if width < 130.0 && h >= 44.0 {
            // Sets side by side: the name needs the whole width.
            let (emblem, top) = (18.0, 23.0);
            Self { form: Form::Stacked, pad, emblem, name: 11.0, apps: (pad, pad + top, w, h - top), gap }
        } else if h >= 58.0 {
            let emblem = (h * 0.3).clamp(20.0, 34.0).round();
            let top = emblem + (h * 0.09).clamp(6.0, 12.0).round();
            let name = if emblem >= 26.0 { 14.0 } else { 13.0 };
            Self { form: Form::Stacked, pad, emblem, name, apps: (pad, pad + top, w, h - top), gap }
        } else if h >= 38.0 {
            let emblem = (h * 0.72).round();
            let (left, top) = (emblem + 8.0, 16.0);
            Self { form: Form::Beside, pad, emblem, name: 12.0, apps: (pad + left, pad + top, w - left, h - top), gap }
        } else {
            let left = h + 8.0;
            Self { form: Form::Bare, pad, emblem: h, name: 12.0, apps: (pad + left, pad, w - left, h), gap }
        }
    }

    /// How many lines `count` apps read best in: the biggest icons, then the fullest box.
    fn lines(&self, count: usize) -> usize {
        let (_, _, width, height) = self.apps;
        let score = |lines: usize| {
            let columns = count.max(1).div_ceil(lines) as f32;
            let w = (width - self.gap * (columns - 1.0)) / columns;
            let h = (height - self.gap * (lines as f32 - 1.0)) / lines as f32;
            // A tall sliver or a long bar wastes the room its icon does not use.
            let stretch = (w / h).max(h / w);
            w.min(h).min(56.0) - 2.0 * stretch
        };
        (1..=4).fold(1, |best, lines| if score(lines) > score(best) + 0.1 { lines } else { best })
    }

    /// Places there are for apps when they do not all fit.
    fn slots(&self) -> usize {
        let (_, _, width, height) = self.apps;
        let fit = |room: f32| ((room + self.gap) / (LEAST + self.gap)).floor().max(1.0) as usize;
        fit(width) * fit(height).max(1)
    }

    /// The places of `count` apps. They fill the box, with lines as even as they can be, so no line
    /// leaves a hole.
    fn cells(&self, count: usize) -> Vec<Cell> {
        let (left, top, width, height) = self.apps;
        let lines = self.lines(count).min(count.max(1));
        let (each, longer) = (count / lines, count % lines);
        let h = (height - self.gap * (lines - 1) as f32) / lines as f32;
        (0..lines)
            .flat_map(|line| {
                let columns = each + usize::from(line < longer);
                let w = (width - self.gap * columns.saturating_sub(1) as f32) / columns.max(1) as f32;
                // Crowded apps are narrow: a key much taller than its icon looks like a slot.
                let tall = h.min(w * 1.5);
                let y = top + line as f32 * (h + self.gap) + (h - tall) / 2.0;
                (0..columns).map(move |column| (left + column as f32 * (w + self.gap), y, w, tall))
            })
            .collect()
    }
}

// ---- Card --------------------------------------------------------------------------------------

pub fn body(
    sets: &[RunningSetView],
    size: WidgetSize,
    live: Live,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let theme = Theme::for_window(window, cx).clone();
    let desktop = matches!(live.host, Host::Desktop(_));
    let surface = if desktop { "sets-d" } else { "sets-p" };
    let shown = motion::swap(format!("{surface}:swap"), sets.is_empty(), sets.to_vec(), window, cx);
    let content = match (shown.value.is_empty(), desktop) {
        (true, true) => idle(size, &live, &theme, window, cx),
        (true, false) => at_rest(size, &live, &theme, window, cx),
        (false, true) => list(&shown.value, surface, size, room(size, true), true, &live, &theme, window, cx),
        (false, false) => {
            // The whole picture has the sets that rest under the ones in use.
            let resting = if size == WidgetSize::Large { resting(&shown.value, cx) } else { Vec::new() };
            let (width, mut height) = room(size, false);
            if !resting.is_empty() {
                height -= SHELF + SHELF_GAP;
            }
            let sets = list(&shown.value, surface, size, (width, height), false, &live, &theme, window, cx);
            div()
                .size_full()
                .flex()
                .flex_col()
                .gap(theme.px(SHELF_GAP))
                .child(div().flex_1().min_h_0().w_full().flex().flex_col().child(sets))
                .when(!resting.is_empty(), |el| el.child(shelf(&resting, width, &live, &theme, window, cx)))
                .into_any_element()
        }
    };
    vec![
        div()
            .w_full()
            .min_w_0()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .opacity(shown.opacity)
            .child(content)
            .into_any_element(),
    ]
}

/// No set in use: the user's sets at rest, one click away in the hub.
fn idle(size: WidgetSize, live: &Live, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let side = match size {
        WidgetSize::Small => 30.0,
        WidgetSize::Medium => 34.0,
        WidgetSize::Large => 42.0,
    };
    let sets: Vec<_> = resting(&[], cx).into_iter().take(4).collect();
    let mut marks: Vec<AnyElement> =
        sets.iter().map(|set| resting_mark("sets-idle", set, side, live, theme, window, cx)).collect();
    if marks.is_empty() {
        marks.push(Glyph::new(SPEC.glyph).size(side * 0.7).color(hsla(c.text_tertiary)).into_any_element());
    }
    div()
        .w_full()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(theme.px(8.0))
        .child(div().flex().gap(theme.px(8.0)).children(marks))
        .child(
            div()
                .text_size(theme.px(if size == WidgetSize::Large { 12.0 } else { 11.0 }))
                .text_color(hsla(c.text_secondary))
                .child(t(cx, "widgets.running.none")),
        )
        .into_any_element()
}

/// A set not in use: its id and its name.
type Resting = (String, String);

/// The user's sets but the ones in use.
fn resting(used: &[RunningSetView], cx: &App) -> Vec<Resting> {
    let sets = Store::of(cx).config.sets.iter();
    sets.filter(|s| !used.iter().any(|u| u.set_id == s.id)).map(|s| (s.id.clone(), s.name.clone())).collect()
}

/// A resting set's emblem: a click opens the set in the hub, a right click its menu.
fn resting_mark(
    surface: &str,
    (set_id, name): &Resting,
    side: f32,
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: ElementId = SharedString::from(format!("{surface}:{set_id}")).into();
    let (el, i) = interactive(id.clone(), name.clone(), Some(opener(set_id, live)), window, cx);
    let el = set_menu(el, set_id, live)
        .cursor_pointer()
        .tooltip(Tooltip::text(name.clone()))
        .child(emblem(set_id, side, 0.4 + 0.6 * i.hover, theme, cx))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    ui::measure(&id, el, window, cx).flex_none().into_any_element()
}

/// Opens the set, unless the click ended a drag of the card.
fn opener(set_id: &str, live: &Live) -> Handler {
    let (open, clicked, set) = (live.actions.open_set.clone(), live.actions.clicked.clone(), set_id.to_string());
    handler(move |window, cx| {
        if clicked(cx) {
            open(set.clone(), window, cx);
        }
    })
}

/// Gives `el` the set's menu, by mouse and by keyboard.
fn set_menu(el: Stateful<Div>, set_id: &str, live: &Live) -> Stateful<Div> {
    let (menu, key_menu) = (live.on_menu.clone(), live.on_menu.clone());
    let (target, key_target) = (MenuTarget::Set(set_id.to_string()), MenuTarget::Set(set_id.to_string()));
    el.on_mouse_down(MouseButton::Right, move |e, window, cx| {
        cx.stop_propagation();
        menu(e.position, Some(target.clone()), window, cx);
    })
    .on_action(move |_: &ShowContextMenu, window, cx| {
        key_menu(window.mouse_position(), Some(key_target.clone()), window, cx);
    })
}

/// Height of the line of resting sets under the ones in use, and the gap above it.
const SHELF: f32 = 32.0;
const SHELF_GAP: f32 = 10.0;

/// The sets that rest, as a line: one or two with their names, more as emblems.
fn shelf(sets: &[Resting], width: f32, live: &Live, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let gap = 8.0;
    if sets.len() <= 2 {
        let w = (width - gap * (sets.len() - 1) as f32) / sets.len() as f32;
        let mut line = div().flex_none().w_full().h(theme.px(SHELF)).flex().gap(theme.px(gap));
        for set in sets {
            line = line.child(div().flex_1().min_w_0().child(rest_tile(set, (w, SHELF), live, theme, window, cx)));
        }
        return line.into_any_element();
    }
    let places = ((width + gap) / (SHELF + gap)).floor() as usize;
    let shown = if sets.len() > places { places - 1 } else { sets.len() };
    let items = sets.iter().take(shown).map(|set| (set.0.clone(), set.clone())).collect();
    let mut marks: Vec<AnyElement> = Vec::new();
    for row in motion::rows("sets-p:shelf", items, window, cx) {
        let mark = resting_mark("sets-p:rest", &row.item, SHELF, live, theme, window, cx);
        marks.push(
            div()
                .absolute()
                .left(theme.px(row.place * (SHELF + gap)))
                .opacity(row.opacity)
                .child(mark)
                .into_any_element(),
        );
    }
    let more = (shown < sets.len()).then(|| {
        div()
            .absolute()
            .left(theme.px(shown as f32 * (SHELF + gap)))
            .size(theme.px(SHELF))
            .flex()
            .items_center()
            .justify_center()
            .child(Glyph::new("more").size(14.0).color(hsla(theme.tokens().colors.text_tertiary)))
    });
    div().relative().flex_none().w_full().h(theme.px(SHELF)).children(marks).children(more).into_any_element()
}

/// The panel with no set in use: the user's sets as calm tiles that open them.
fn at_rest(size: WidgetSize, live: &Live, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let sets = resting(&[], cx);
    let small = size == WidgetSize::Small;
    let caption = div()
        .flex_none()
        .w_full()
        .text_center()
        .text_size(s(11.0))
        .line_height(s(14.0))
        .text_color(hsla(c.text_secondary))
        .child(t(cx, "widgets.running.none"));
    if sets.is_empty() {
        // Where the tiles will be.
        let lines = if size == WidgetSize::Large { 3 } else { 1 };
        let ghost =
            |opacity: f32| div().flex_1().h_full().rounded(s(theme.corners(8.0))).bg(hsla(c.track)).opacity(opacity);
        let middle = div().absolute().inset_0().flex().items_center().justify_center();
        let glyph = Glyph::new(SPEC.glyph).size(if small { 22.0 } else { 34.0 }).color(hsla(c.text_tertiary));
        return div()
            .size_full()
            .flex()
            .flex_col()
            .gap(s(8.0))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(s(8.0))
                    .children((0..lines).map(|line| {
                        let strong = if line == lines / 2 { 0.9 } else { 0.45 };
                        let line = div().flex_1().min_h_0().w_full().flex().gap(s(8.0));
                        line.children([0.45, strong, 0.45].map(ghost))
                    }))
                    .child(middle.child(glyph)),
            )
            .child(caption)
            .into_any_element();
    }
    let (width, height) = room(size, false);
    // Beside the tiles, the words are only for the cards with room to spare.
    let height = if small { height } else { height - 22.0 };
    let gap = set_gap(size);
    let (columns, in_view) = match (size, sets.len()) {
        (WidgetSize::Small, n) => (n.min(4), 1),
        (_, 1) => (1, 1),
        (WidgetSize::Medium, _) => (2, 2),
        (WidgetSize::Large, _) => (2, 3),
    };
    let lines = sets.len().div_ceil(columns);
    let tile = (
        (width - gap * (columns - 1) as f32) / columns as f32,
        (height - gap * (lines.min(in_view) - 1) as f32) / lines.min(in_view) as f32,
    );
    let place = |i: usize| ((i % columns) as f32 * (tile.0 + gap), (i / columns) as f32 * (tile.1 + gap));
    let items = sets.iter().enumerate().map(|(i, set)| (set.0.clone(), (place(i), set.clone()))).collect();
    let moves = Transition::data(cx);
    let mut tiles: Vec<AnyElement> = Vec::new();
    for row in motion::rows(format!("sets-p:{size:?}:rest"), items, window, cx) {
        let ((x, y), set) = &row.item;
        let mut ease = |axis: &str, to: f32| {
            animate(SharedString::from(format!("sets-p:{size:?}:rest:{axis}:{}", set.0)), to, moves, window, cx)
        };
        let (x, y, w, h) = (ease("x", *x), ease("y", *y), ease("w", tile.0), ease("h", tile.1));
        let content = rest_tile(set, tile, live, theme, window, cx);
        tiles.push(
            div()
                .absolute()
                .left(s(x))
                .top(s(y))
                .w(s(w))
                .h(s(h))
                .opacity(row.opacity)
                .child(content)
                .into_any_element(),
        );
    }
    let grid = div().relative().w_full().h(s(lines as f32 * (tile.1 + gap) - gap)).children(tiles);
    let grid = if lines > in_view {
        scroll("running-sets-rest-scroll", grid, size, theme)
    } else {
        div().flex_1().min_h_0().w_full().child(grid).into_any_element()
    };
    div().size_full().flex().flex_col().gap(s(8.0)).child(grid).when(!small, |el| el.child(caption)).into_any_element()
}

/// One resting set: its emblem and its name on a faint tint of its colour.
fn rest_tile(
    set: &Resting,
    (w, h): (f32, f32),
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (set_id, name) = set;
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(format!("sets-p:tile:{set_id}")).into();
    let (el, i) = interactive(id.clone(), name.clone(), Some(opener(set_id, live)), window, cx);
    let tint = hsla(color(set_id, theme, cx));
    let radius = s(theme.corners(8.0));
    // A low, wide tile has the name beside the emblem.
    let beside = h < 70.0 && w >= 96.0;
    let side = if beside { (h - 20.0).clamp(20.0, 34.0) } else { (h * 0.44).clamp(26.0, 44.0) }.round();
    let el = set_menu(el, set_id, live)
        .size_full()
        .cursor_pointer()
        .rounded(radius)
        .border_1()
        .border_color(tint.opacity(0.14 + 0.3 * i.hover))
        .bg(slope(tint.opacity(0.09 + 0.08 * i.hover), tint.opacity(0.03 + 0.04 * i.hover)))
        .flex()
        .when(!beside, |el| el.flex_col())
        .items_center()
        .justify_center()
        .gap(s(if beside { 8.0 } else { 5.0 }))
        .px(s(5.0))
        .child(emblem(set_id, side, 0.4 + 0.6 * i.hover, theme, cx))
        .child(
            div()
                .min_w_0()
                .max_w_full()
                .truncate()
                .text_size(s(if h >= 70.0 { 12.0 } else { 11.0 }))
                .line_height(s(if h >= 70.0 { 17.0 } else { 14.0 }))
                .text_color(mix(hsla(c.text_secondary), hsla(c.text_primary), i.hover))
                .child(name.clone()),
        )
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 0.0)));
    ui::measure(&id, el, window, cx).size_full().into_any_element()
}

/// A card's list that scrolls, its bar over the card's padding.
fn scroll(id: &'static str, content: Div, size: WidgetSize, theme: &Theme) -> AnyElement {
    let pad = theme.px(card_pad(size));
    ScrollArea::new(id)
        .flex_1()
        .min_h_0()
        .mr(-pad)
        .child(div().w_full().min_w_0().pr(pad).child(content))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn list(
    sets: &[RunningSetView],
    surface: &'static str,
    size: WidgetSize,
    room: (f32, f32),
    desktop: bool,
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let s = |v: f32| theme.px(v);
    let grid = Grid::new(size, desktop, sets.len(), room);
    let key = |what: &str| SharedString::from(format!("{surface}:{size:?}:{what}"));
    let plan = Plan::new(grid.tile.0, grid.tile.1);
    let current = active_set(&Store::of(cx).config).map(|set| set.id.clone());
    let items = sets.iter().enumerate().map(|(i, set)| (set.set_id.clone(), (grid.at(i), set.clone()))).collect();
    let moves = Transition::data(cx);
    let width = animate(key("width"), grid.tile.0, moves, window, cx);
    let tile_h = animate(key("tile"), grid.tile.1, moves, window, cx);
    let mut tiles: Vec<AnyElement> = Vec::new();
    for row in motion::rows(key("rows"), items, window, cx) {
        let ((x, y), set) = &row.item;
        let x = animate(key(&format!("x:{}", set.set_id)), *x, moves, window, cx);
        let y = animate(key(&format!("y:{}", set.set_id)), *y, moves, window, cx);
        let now = current.as_ref() == Some(&set.set_id);
        let content = set_tile(set, surface, size, &plan, now, row.leaving, live, theme, window, cx);
        tiles.push(
            div()
                .absolute()
                .left(s(x))
                .top(s(y))
                .w(s(width))
                .h(s(tile_h))
                .opacity(row.opacity)
                .child(content)
                .into_any_element(),
        );
    }
    let height = animate(key("height"), grid.height(sets.len()), moves, window, cx);
    let tiles = div().relative().w_full().h(s(height)).children(tiles);
    if grid.scrolls {
        scroll(if desktop { "running-sets-desktop-scroll" } else { "running-sets-scroll" }, tiles, size, theme)
    } else {
        tiles.into_any_element()
    }
}

/// `color` as it is now: it eases when the set moves to another place, and so to another colour.
fn eased(id: &ElementId, color: Rgba, window: &mut Window, cx: &mut App) -> Rgba {
    let mut part = |name: &'static str, value: u8| {
        animate(motion::child_id(id, name), f32::from(value), Transition::data(cx), window, cx).round() as u8
    };
    Rgba { r: part("red", color.r), g: part("green", color.g), b: part("blue", color.b), ..color }
}

/// The set's mark on its tile: its glyph on its colour, solid for the dock's current set (`now` 1).
fn mark(color: Rgba, size: f32, now: f32, hover: f32, theme: &Theme) -> AnyElement {
    let c = &theme.tokens().colors;
    let tint = hsla(color);
    // Dark themes have light colours: a white glyph would be lost on them.
    let light = 0.3 * f32::from(color.r) + 0.59 * f32::from(color.g) + 0.11 * f32::from(color.b) > 140.0;
    let on = hsla(if light && theme.is_dark() { c.card_solid } else { c.text_on_accent });
    let radius = theme.px(theme.corners((size * 0.3).round()));
    let layer = |opacity: f32| div().absolute().inset_0().rounded(radius).opacity(opacity);
    div()
        .flex_none()
        .relative()
        .size(theme.px(size))
        .flex()
        .items_center()
        .justify_center()
        .child(layer(1.0 - now).bg(tint.opacity(0.2 + 0.08 * hover)))
        .child(layer(now).bg(slope(tint.opacity(0.82), tint)).shadow(theme.shadows(&theme.tokens().shadows.control)))
        .child(div().relative().child(Glyph::new(SPEC.glyph).size((size * 0.6).round()).color(mix(tint, on, now))))
        .into_any_element()
}

/// A soft diagonal from `from` to `to`.
fn slope(from: Hsla, to: Hsla) -> Background {
    linear_gradient(135.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0))
}

/// One set: a tile in its colour with its emblem, its name and its apps. The dock's current set
/// (`now`) stands out by a stronger tint, a ring and a solid emblem.
#[allow(clippy::too_many_arguments)]
fn set_tile(
    set: &RunningSetView,
    surface: &'static str,
    size: WidgetSize,
    plan: &Plan,
    now: bool,
    leaving: bool,
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(format!("{surface}:{}", set.set_id)).into();
    let on = (!leaving).then(|| opener(&set.set_id, live));
    let (el, i) = interactive(id.clone(), set.name.clone(), on, window, cx);
    let press =
        animate(motion::child_id(&id, "press"), f32::from(u8::from(i.pressed)), Transition::hover(cx), window, cx);
    let now = animate(motion::child_id(&id, "now"), f32::from(u8::from(now)), Transition::data(cx), window, cx);
    let color = eased(&id, color(&set.set_id, theme, cx), window, cx);
    let tint = hsla(color);
    let radius = s(theme.corners(if size == WidgetSize::Large { 10.0 } else { 8.0 }));

    // Dark cards swallow a tint that is plenty on a light one.
    let base = if theme.is_dark() { 0.17 } else { 0.13 };
    let strong = base + 0.15 * now + 0.05 * i.hover + 0.05 * press;
    let plate = div()
        .absolute()
        .inset_0()
        .rounded(radius)
        .bg(slope(tint.opacity(strong), tint.opacity(strong * 0.35)))
        .border(s(1.0 + 0.5 * now))
        .border_color(tint.opacity(0.24 + 0.56 * now + 0.12 * i.hover));

    let monitors = (set.monitors > 1 && plan.form == Form::Stacked).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(s(3.0))
            .child(Glyph::new("monitor").size(12.0).color(hsla(c.text_tertiary)))
            .child(div().text_size(s(10.0)).text_color(hsla(c.text_tertiary)).child(set.monitors.to_string()))
    });
    let title = div()
        .absolute()
        .right(s(plan.pad))
        .flex()
        .items_center()
        .gap(s(6.0))
        .child(
            ui::ellipsis(set.name.clone())
                .text_size(s(plan.name))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_primary)),
        )
        .child(Glyph::new("chevronRight").size(12.0).color(hsla(c.text_secondary).opacity(i.hover)))
        .children(monitors);
    let title = match plan.form {
        Form::Stacked => Some(title.left(s(plan.pad + plan.emblem + 8.0)).top(s(plan.pad)).h(s(plan.emblem))),
        Form::Beside => Some(title.left(s(plan.apps.0)).top(s(plan.pad - 2.0)).h(s(15.0))),
        Form::Bare => None,
    };
    let emblem_top = match plan.form {
        Form::Stacked => plan.pad,
        // In the middle of the tile.
        _ => (plan.apps.1 + plan.apps.3 + plan.pad - plan.emblem) / 2.0,
    };
    let emblem =
        div().absolute().left(s(plan.pad)).top(s(emblem_top)).child(mark(color, plan.emblem, now, i.hover, theme));

    let (apps, more) = fitting(&set.apps, plan.slots());
    let cells = plan.cells(apps.len() + usize::from(more > 0));
    let names = Names::of(&cells);
    let rest = (more > 0).then(|| cells[apps.len()]);
    let items = apps.into_iter().zip(cells).map(|(app, cell)| (app.id.clone(), (cell, app.clone()))).collect();
    let mut tiles: Vec<AnyElement> = Vec::new();
    for tile in motion::rows(format!("{surface}:{size:?}:apps:{}", set.set_id), items, window, cx) {
        let (cell, app) = &tile.item;
        let key = |axis: &str| SharedString::from(format!("{surface}:{size:?}:{axis}:{}:{}", set.set_id, app.id));
        let x = animate(key("x"), cell.0, Transition::data(cx), window, cx);
        let y = animate(key("y"), cell.1, Transition::data(cx), window, cx);
        let w = animate(key("w"), cell.2, Transition::data(cx), window, cx);
        let h = animate(key("h"), cell.3, Transition::data(cx), window, cx);
        let content =
            app_tile(set, app, surface, (w, h), names, tint, leaving || tile.leaving, live, theme, window, cx);
        tiles.push(div().absolute().left(s(x)).top(s(y)).opacity(tile.opacity).child(content).into_any_element());
    }
    let rest = rest.map(|(x, y, w, h)| {
        div()
            .absolute()
            .left(s(x))
            .top(s(y))
            .w(s(w))
            .h(s(h))
            .flex()
            .items_center()
            .justify_center()
            .rounded(app_radius(w, h, theme))
            .bg(tint.opacity(0.12))
            .child(Glyph::new("more").size(14.0).color(hsla(c.text_secondary)))
    });

    let el = set_menu(el, &set.set_id, live)
        .size_full()
        .when(!leaving, |el| el.cursor_pointer())
        .when(plan.form == Form::Bare, |el| el.tooltip(Tooltip::text(set.name.clone())))
        .child(plate)
        .child(emblem)
        .children(title)
        .children(tiles)
        .children(rest)
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 0.0)));
    ui::measure(&id, el, window, cx).size_full().into_any_element()
}

fn app_radius(w: f32, h: f32, theme: &Theme) -> Pixels {
    theme.px(theme.corners((w.min(h) * 0.24).clamp(5.0, 10.0).round()))
}

/// One app: a raised key with a live mark while it is open, a quiet grey icon on the set's own tint
/// otherwise. Its name shows where there is room for it.
#[allow(clippy::too_many_arguments)]
fn app_tile(
    set: &RunningSetView,
    app: &SetAppView,
    surface: &'static str,
    (w, h): (f32, f32),
    names: Names,
    tint: Hsla,
    leaving: bool,
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let lit = lit(surface, &set.set_id, app, window, cx);
    let id: ElementId = SharedString::from(format!("{surface}:app:{}:{}", set.set_id, app.id)).into();
    let clicked = live.actions.clicked.clone();
    let opened = app.clone();
    let on = (!leaving).then(|| {
        handler(move |_, cx| {
            cx.stop_propagation();
            if clicked(cx) {
                open_app(&opened, cx);
            }
        })
    });
    let (el, i) = interactive(id.clone(), app.name.clone(), on, window, cx);
    let press =
        animate(motion::child_id(&id, "press"), f32::from(u8::from(i.pressed)), Transition::hover(cx), window, cx);
    let radius = app_radius(w, h, theme);
    let (beside, under) = (names == Names::Beside, names == Names::Under);
    let tall = h - if under { LABEL } else { 0.0 };
    let glyph = (tall - if tall > 34.0 { 14.0 } else { 9.0 }).min(w - 4.0).clamp(12.0, 44.0).round();
    let bar = (glyph * 0.45).round().clamp(8.0, 16.0);
    // The icon rises a little to make room for its live mark.
    let rise = if beside { 0.0 } else { 2.0 * lit };
    let ink = mix(hsla(c.text_secondary), hsla(c.text_primary), lit);
    let raised = theme.shadows(&theme.tokens().shadows.control);
    let layer = || div().absolute().inset_0().rounded(radius);
    let label = (beside || under).then(|| {
        div()
            .min_w_0()
            .when(under, |el| el.w_full().text_center())
            .truncate()
            .text_size(s(if beside { 12.0 } else { 10.0 }))
            .line_height(s(if beside { 16.0 } else { 12.0 }))
            .text_color(ink)
            .child(app.name.clone())
    });
    let mark = div().absolute().left_0().right_0().bottom(s(2.0)).flex().justify_center().child(
        div()
            .h(s(3.0))
            .w(s(motion::lerp(3.0, bar, lit)))
            .rounded_full()
            .bg(hsla(c.success))
            .shadow(theme.shadows(&theme.tokens().shadows.success))
            .opacity(lit),
    );
    // The live mark stays under the icon, also when the name is beside it.
    let (own, shared) = if beside { (Some(mark), None) } else { (None, Some(mark)) };
    let el = el
        .relative()
        .size_full()
        .when(!leaving, |el| el.cursor_pointer())
        .rounded(radius)
        .child(layer().bg(tint.opacity(0.07)).opacity(1.0 - lit))
        .child(layer().bg(hsla(c.control)).shadow([vec![theme.ring(c.card_stroke)], raised].concat()).opacity(lit))
        .child(layer().bg(hsla(c.subtle_hover)).opacity(i.hover))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .when(!beside, |el| el.flex_col())
                .items_center()
                .justify_center()
                .gap(s(if beside { 8.0 } else { 2.0 }))
                .px(s(3.0))
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .when(beside, |el| el.h_full())
                        .flex()
                        .items_center()
                        .child(
                            div()
                                .relative()
                                .top(s(1.5 * press - rise))
                                .opacity(1.0 - 0.25 * press)
                                .child(icon(app, glyph, lit, theme)),
                        )
                        .children(own),
                )
                .children(label),
        )
        .children(shared)
        .when(names == Names::Hidden, |el| el.tooltip(Tooltip::text(app.name.clone())))
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 0.0)));
    ui::measure(&id, el, window, cx).w(s(w)).h(s(h)).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps(open: &[bool]) -> Vec<SetAppView> {
        open.iter()
            .enumerate()
            .map(|(i, open)| SetAppView {
                id: i.to_string(),
                name: i.to_string(),
                kind: "app",
                icon: None,
                window: open.then_some(1),
            })
            .collect()
    }

    #[test]
    fn open_apps_keep_a_place_when_not_all_fit() {
        let all = apps(&[false, false, true, false, true]);
        let ids = |list: Vec<&SetAppView>| list.iter().map(|a| a.id.clone()).collect::<Vec<_>>().join("");
        let (list, more) = fitting(&all, 5);
        assert_eq!((ids(list).as_str(), more), ("01234", 0));
        let (list, more) = fitting(&all, 4);
        assert_eq!((ids(list).as_str(), more), ("024", 2), "in the set's order, the last place counts the rest");
    }

    #[test]
    fn apps_fill_their_tile_and_stay_inside_it() {
        for (size, desktop) in WidgetSize::ALL.into_iter().flat_map(|size| [(size, true), (size, false)]) {
            for sets in 1..=4 {
                let (width, height) = Grid::new(size, desktop, sets, room(size, desktop)).tile;
                let plan = Plan::new(width, height);
                for count in 1..=24 {
                    let at = format!("{size:?} desktop {desktop} {sets} {count}: {plan:?}");
                    let shown = count.min(plan.slots());
                    let cells = plan.cells(shown);
                    assert_eq!(cells.len(), shown);
                    let right = cells.iter().map(|c| c.0 + c.2).fold(0.0, f32::max);
                    let bottom = cells.iter().map(|c| c.1 + c.3).fold(0.0, f32::max);
                    assert!((right - (width - plan.pad)).abs() < 0.5, "{at}");
                    assert!(bottom <= height - plan.pad + 0.5, "{at}");
                    let least = cells.iter().map(|c| c.2.min(c.3)).fold(f32::MAX, f32::min);
                    assert!(least >= LEAST - 2.0, "{at}: {least}");
                }
            }
        }
    }

    #[test]
    fn sets_fill_the_room_of_their_card() {
        for (size, desktop) in WidgetSize::ALL.into_iter().flat_map(|size| [(size, true), (size, false)]) {
            let room = room(size, desktop);
            for sets in 1..=6 {
                let grid = Grid::new(size, desktop, sets, room);
                let last = grid.at(grid.columns - 1).0 + grid.tile.0;
                assert!((last - room.0).abs() < 0.5, "{size:?} {sets}: {grid:?}");
                let height = grid.height(sets);
                assert!(if grid.scrolls { height > room.1 } else { (height - room.1).abs() < 0.5 }, "{sets}: {grid:?}");
            }
        }
    }

    #[test]
    fn eight_apps_fit_two_sets_of_a_medium_card_and_three_of_a_large_one() {
        for (size, sets) in [(WidgetSize::Medium, 2), (WidgetSize::Large, 3)] {
            let (width, height) = Grid::new(size, true, sets, room(size, true)).tile;
            assert!(Plan::new(width, height).slots() >= 8, "{size:?}");
        }
    }
}
