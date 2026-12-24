//! Running sets: each set in use as its emblem and its apps, the open ones lit. A set keeps the dock
//! organised, so its closed apps are only calm, never missing. An app's icon brings its window
//! forward or opens it, the set opens in the hub, and "Open all" lives in the menu.

use zuno_core::{
    hub::{RunningSetView, SetAppView},
    tokens::Rgba,
    widgets::WidgetSize,
    window::desktop,
};
use zuno_shell::gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, div, img,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    actions::ShowContextMenu,
    components::{AppIcon, Badge, Glyph, ItemKind, ScrollArea, Tooltip},
    i18n::t,
    motion::{self, Transition, animate},
    style::focus_ring,
    theme::hsla,
};

use super::super::{Host, Live, MenuTarget, Spec};
use crate::{
    hub::ui::{self, handler, interactive},
    picture,
    state::Store,
};

pub const SPEC: Spec = Spec { key: "runningSets", label: "widgets.kind.runningSets", glyph: "layers" };

/// Width of the shared card's scrollbar room, taken from its right padding.
const GUTTER: f32 = 14.0;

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

/// Where everything of one set goes, logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Plan {
    /// Height of one set.
    row: f32,
    emblem: f32,
    name: f32,
    /// Where the apps start in the row, one place's size, and its tile.
    left: f32,
    top: f32,
    cell: (f32, f32),
    tile: f32,
    columns: usize,
    lines: usize,
    /// Names under the icons.
    labels: bool,
    /// The emblem stands beside the name and the apps instead of leading the name.
    beside: bool,
}

/// Sets shown at once; more scroll.
fn sets_in_view(size: WidgetSize) -> usize {
    match size {
        WidgetSize::Small => 2,
        WidgetSize::Medium => 2,
        WidgetSize::Large => 3,
    }
}

/// Room inside a desktop card.
fn room(size: WidgetSize) -> (f32, f32) {
    let pad = card_pad(size);
    let (w, h) = size.size_for(zuno_core::widgets::WidgetKind::RunningSets);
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

const TILE_GAP: f32 = 5.0;
const MIN_TILE: f32 = 26.0;
/// A line of names under the icons.
const LABEL: f32 = 14.0;

/// The biggest tiles that fit the most crowded set in `width` × `row`.
fn plan(row: f32, width: f32, apps: usize, max_tile: f32, labels: bool, beside: bool) -> Plan {
    let emblem = if beside { (row * 0.5).clamp(26.0, 40.0) } else { (row * 0.3).clamp(18.0, 26.0) }.round();
    let name = if row >= 60.0 { 13.0 } else { 12.0 };
    // Several sets share the card: air under each one keeps them apart.
    let (left, top, air) = if beside { (emblem + 10.0, name + 7.0, row * 0.14) } else { (0.0, emblem + 8.0, 0.0) };
    let (width, height) = (width - left, row - top - air);
    let label = if labels { LABEL } else { 0.0 };
    let mut tile = 0.0_f32;
    let mut lines = 1;
    for try_lines in 1..=4 {
        let columns = apps.max(1).div_ceil(try_lines);
        let across = (width - TILE_GAP * (columns - 1) as f32) / columns as f32;
        let down = (height - TILE_GAP * (try_lines - 1) as f32) / try_lines as f32 - label;
        let fit = across.min(down).min(max_tile);
        if fit > tile + 0.5 {
            (tile, lines) = (fit, try_lines);
        }
    }
    let mut columns = apps.max(1).div_ceil(lines);
    let least = if row >= 60.0 { 30.0 } else { MIN_TILE };
    if tile < least {
        tile = least.min(height - label);
        lines = ((height + TILE_GAP) / (tile + label + TILE_GAP)).floor().max(1.0) as usize;
        columns = 1;
    }
    let tile = tile.floor();
    if !labels {
        // Bare icons sit together from the left, as many as fit in a line.
        columns = columns.max(((width + TILE_GAP) / (tile + TILE_GAP)).floor() as usize);
    }
    let used = lines as f32 * (tile + label + TILE_GAP) - TILE_GAP;
    // Room to spare goes evenly above and below a single set's apps.
    let top = if beside { top } else { top + ((height - used) / 2.0).max(0.0).floor() };
    let across = if labels { width / columns as f32 } else { tile + TILE_GAP };
    Plan { row, emblem, name, left, top, cell: (across, tile + label + TILE_GAP), tile, columns, lines, labels, beside }
}

impl Plan {
    /// Space above a set that shows `count` places, so that it stands in the middle of its row.
    fn rise(&self, count: usize) -> f32 {
        let lines = count.div_ceil(self.columns).clamp(1, self.lines) as f32;
        let used = self.top + lines * self.cell.1 - TILE_GAP;
        if self.beside { ((self.row - used) / 2.0).max(0.0).floor() } else { 0.0 }
    }

    fn slots(&self) -> usize {
        self.columns * self.lines
    }

    fn at(&self, slot: usize) -> (f32, f32) {
        let (column, line) = (slot % self.columns, slot / self.columns);
        let inset = if self.labels { (self.cell.0 - self.tile) / 2.0 } else { 0.0 };
        (self.left + column as f32 * self.cell.0 + inset, self.top + line as f32 * self.cell.1)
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
    let content = if shown.value.is_empty() {
        idle(size, desktop, &live, &theme, window, cx)
    } else {
        list(&shown.value, surface, size, desktop, &live, &theme, window, cx)
    };
    vec![
        div()
            .w_full()
            .min_w_0()
            .when(desktop, |el| el.flex_1().min_h_0())
            .flex()
            .flex_col()
            .opacity(shown.opacity)
            .child(content)
            .into_any_element(),
    ]
}

/// No set in use: the user's sets at rest, one click away in the hub.
fn idle(size: WidgetSize, desktop: bool, live: &Live, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let side = match size {
        WidgetSize::Small => 30.0,
        WidgetSize::Medium => 34.0,
        WidgetSize::Large => 42.0,
    };
    let sets: Vec<(String, String)> =
        Store::of(cx).config.sets.iter().take(4).map(|s| (s.id.clone(), s.name.clone())).collect();
    let mut marks: Vec<AnyElement> = Vec::new();
    for (set_id, name) in sets {
        let id: ElementId = SharedString::from(format!("sets-idle:{set_id}")).into();
        let (open, set) = (live.actions.open_set.clone(), set_id.clone());
        let on = handler(move |window, cx| open(set.clone(), window, cx));
        let (el, i) = interactive(id.clone(), name.clone(), Some(on), window, cx);
        let menu = live.on_menu.clone();
        let target = set_id.clone();
        let el = el
            .cursor_pointer()
            .tooltip(Tooltip::text(name))
            .on_mouse_down(MouseButton::Right, move |e, window, cx| {
                cx.stop_propagation();
                menu(e.position, Some(MenuTarget::Set(target.clone())), window, cx);
            })
            .child(emblem(&set_id, side, i.hover, theme, cx))
            .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
        marks.push(ui::measure(&id, el, window, cx).flex_none().into_any_element());
    }
    if marks.is_empty() {
        marks.push(Glyph::new(SPEC.glyph).size(side * 0.7).color(hsla(c.text_tertiary)).into_any_element());
    }
    div()
        .w_full()
        .when(desktop, |el| el.flex_1().min_h_0())
        .when(!desktop, |el| el.py(theme.px(4.0)))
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

#[allow(clippy::too_many_arguments)]
fn list(
    sets: &[RunningSetView],
    surface: &'static str,
    size: WidgetSize,
    desktop: bool,
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let s = |v: f32| theme.px(v);
    let crowd = sets.iter().map(|set| set.apps.len()).max().unwrap_or(1);
    let plan = if desktop {
        let (width, height) = room(size);
        let view = sets.len().min(sets_in_view(size));
        let max_tile = match size {
            WidgetSize::Small => 52.0,
            WidgetSize::Medium => 62.0,
            WidgetSize::Large => 72.0,
        };
        plan(height / view as f32, width, crowd, max_tile, view == 1 && size != WidgetSize::Small, view > 1)
    } else {
        plan(68.0, WidgetSize::Medium.width() - 24.0, 5, 34.0, false, true)
    };
    let row_h = animate(format!("{surface}:{size:?}:row"), plan.row, Transition::data(cx), window, cx);
    let items = sets.iter().map(|set| (set.set_id.clone(), set.clone())).collect();
    let mut rows: Vec<AnyElement> = Vec::new();
    for row in motion::rows(format!("{surface}:{size:?}:rows"), items, window, cx) {
        let content = set_row(&row.item, surface, size, &plan, row.leaving, live, theme, window, cx);
        rows.push(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(s(row.place * row_h))
                .h(s(row_h))
                .opacity(row.opacity)
                .child(content)
                .into_any_element(),
        );
    }
    let height =
        animate(format!("{surface}:{size:?}:height"), plan.row * sets.len() as f32, Transition::data(cx), window, cx);
    let rows = div().relative().w_full().h(s(height)).children(rows);
    if !desktop {
        return rows.into_any_element();
    }
    ScrollArea::new("running-sets-desktop-scroll")
        .flex_1()
        .min_h_0()
        .mr(s(-card_pad(size)))
        .child(div().w_full().min_w_0().pr(s(card_pad(size).min(GUTTER))).child(rows))
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn set_row(
    set: &RunningSetView,
    surface: &'static str,
    size: WidgetSize,
    plan: &Plan,
    leaving: bool,
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(format!("{surface}:{}", set.set_id)).into();
    let (open_set, clicked) = (live.actions.open_set.clone(), live.actions.clicked.clone());
    let set_id = set.set_id.clone();
    let on = (!leaving).then(|| {
        handler(move |window, cx| {
            if clicked(cx) {
                open_set(set_id.clone(), window, cx);
            }
        })
    });
    let (el, i) = interactive(id.clone(), set.name.clone(), on, window, cx);

    let monitors = (set.monitors > 1).then(|| {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(s(3.0))
            .child(Glyph::new("monitor").size(12.0).color(hsla(c.text_tertiary)))
            .child(div().text_size(s(10.0)).text_color(hsla(c.text_tertiary)).child(set.monitors.to_string()))
    });
    let (apps, more) = fitting(&set.apps, plan.slots());
    let count = apps.len();
    let rise = animate(
        SharedString::from(format!("{surface}:{size:?}:rise:{}", set.set_id)),
        plan.rise(count + usize::from(more > 0)),
        Transition::data(cx),
        window,
        cx,
    );
    let mark = emblem(&set.set_id, plan.emblem, 1.0 + i.hover, theme, cx);
    let head = div()
        .h(s(if plan.beside { plan.name + 4.0 } else { plan.emblem }))
        .when(plan.beside, |el| el.pl(s(plan.left)))
        .flex()
        .items_center()
        .gap(s(8.0));
    let (head, aside) = if plan.beside {
        // Level with the name and the first line of apps.
        let middle = (plan.top + plan.tile - plan.emblem) / 2.0;
        (head, Some(div().absolute().left_0().top(s(middle.max(0.0))).child(mark)))
    } else {
        (head.child(mark), None)
    };
    let head = head
        .child(
            ui::ellipsis(set.name.clone())
                .flex_1()
                .text_size(s(plan.name))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_primary)),
        )
        .child(Glyph::new("chevronRight").size(12.0).color(hsla(c.text_secondary).opacity(i.hover)))
        .children(monitors);

    let items = apps.into_iter().enumerate().map(|(slot, app)| (app.id.clone(), (slot, app.clone()))).collect();
    let mut tiles: Vec<AnyElement> = Vec::new();
    for tile in motion::rows(format!("{surface}:{size:?}:apps:{}", set.set_id), items, window, cx) {
        let (slot, app) = &tile.item;
        let (x, y) = plan.at(*slot);
        let key = |axis: &str| SharedString::from(format!("{surface}:{size:?}:{axis}:{}:{}", set.set_id, app.id));
        let x = animate(key("x"), x, Transition::data(cx), window, cx);
        let y = animate(key("y"), y, Transition::data(cx), window, cx);
        let content = app_tile(set, app, surface, plan, leaving || tile.leaving, live, theme, window, cx);
        tiles.push(div().absolute().left(s(x)).top(s(y)).opacity(tile.opacity).child(content).into_any_element());
    }
    if more > 0 {
        let (x, y) = plan.at(count);
        tiles.push(
            div()
                .absolute()
                .left(s(x))
                .top(s(y))
                .size(s(plan.tile))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tile_radius(plan.tile, theme))
                .bg(hsla(c.subtle))
                .text_size(s(11.0))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_secondary))
                .child(format!("+{more}"))
                .into_any_element(),
        );
    }

    let (menu, key_menu) = (live.on_menu.clone(), live.on_menu.clone());
    let (target, key_target) = (MenuTarget::Set(set.set_id.clone()), MenuTarget::Set(set.set_id.clone()));
    let el = el
        .size_full()
        .when(!leaving, |el| el.cursor_pointer())
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            menu(e.position, Some(target.clone()), window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| {
            key_menu(window.mouse_position(), Some(key_target.clone()), window, cx);
        })
        .child(div().absolute().left_0().right_0().top(s(rise)).child(head).children(aside).children(tiles))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
    ui::measure(&id, el, window, cx).size_full().into_any_element()
}

fn tile_radius(size: f32, theme: &Theme) -> Pixels {
    theme.px(theme.corners((size * 0.26).round()))
}

/// One app: a raised tile with a live mark while it is open, a bare quiet icon otherwise.
#[allow(clippy::too_many_arguments)]
fn app_tile(
    set: &RunningSetView,
    app: &SetAppView,
    surface: &'static str,
    plan: &Plan,
    leaving: bool,
    live: &Live,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let size = plan.tile;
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
    let radius = tile_radius(size, theme);
    let glyph = (size * 0.64).round();
    let mark = (size * 0.3).round().max(8.0);
    // The icon rises a little to make room for its live mark.
    let rise = (size * 0.06).max(2.0) * lit;
    let raised = theme.shadows(&theme.tokens().shadows.control);
    let face = div()
        .relative()
        .size(s(size))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(hsla(c.control))
                .shadow([vec![theme.ring(c.card_stroke)], raised].concat())
                .opacity(lit),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .bg(hsla(c.subtle_hover))
                .opacity(i.hover.max(0.35 * (1.0 - lit))),
        )
        .child(
            div()
                .relative()
                .top(s(-rise + 1.5 * press))
                .opacity(1.0 - 0.25 * press)
                .child(icon(app, glyph, lit, theme)),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(s((size * 0.08).round().max(2.0)))
                .flex()
                .justify_center()
                .child(
                    div()
                        .h(s(3.0))
                        .w(s(motion::lerp(3.0, mark, lit)))
                        .rounded_full()
                        .bg(hsla(c.success))
                        .shadow(theme.shadows(&theme.tokens().shadows.success))
                        .opacity(lit),
                ),
        );
    let el = el
        .when(!leaving, |el| el.cursor_pointer())
        .rounded(radius)
        .child(face)
        .when(!plan.labels, |el| el.tooltip(Tooltip::text(app.name.clone())))
        .when(plan.labels, |el| {
            let ink = zuno_ui::style::mix(hsla(c.text_tertiary), hsla(c.text_secondary), lit);
            el.child(
                div()
                    .absolute()
                    .top(s(size + 2.0))
                    .left(s((size - plan.cell.0) / 2.0))
                    .w(s(plan.cell.0))
                    .px(s(2.0))
                    .child(
                        div()
                            .truncate()
                            .text_center()
                            .text_size(s(10.0))
                            .line_height(s(12.0))
                            .text_color(ink)
                            .child(app.name.clone()),
                    ),
            )
        })
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    ui::measure(&id, el, window, cx).size(s(size)).into_any_element()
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
    fn every_plan_stays_inside_its_row() {
        for size in WidgetSize::ALL {
            let (width, height) = room(size);
            for view in 1..=sets_in_view(size) {
                for count in 1..=24 {
                    let plan = plan(
                        height / view as f32,
                        width,
                        count,
                        72.0,
                        view == 1 && size != WidgetSize::Small,
                        view > 1,
                    );
                    for slot in 0..plan.slots().min(count) {
                        let (x, y) = plan.at(slot);
                        let bottom = plan.rise(count) + y + plan.tile + if plan.labels { LABEL } else { 0.0 };
                        assert!(x >= 0.0 && x + plan.tile <= width + 0.5, "{size:?} {view} {count}: {plan:?}");
                        assert!(bottom <= plan.row + 0.5, "{size:?} {view} {count}: {plan:?}");
                    }
                }
            }
        }
    }
}
