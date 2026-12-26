//! Zuno actions: the key grid in the panel, rail and desktop card, the words for its keys and what
//! pressing one does. The widget has no source of its own: keys show the config.

use std::rc::Rc;

use zuno_core::{
    config::{DockShape, Item},
    platform,
    theme::ThemeChoice,
    tokens::Shadow,
    widgets::{
        WidgetKind, WidgetSize,
        zuno_actions::{Action, Command, Key, State, View},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, ElementId, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Svg, Window, div, prelude::FluentBuilder as _,
    relative, svg,
};
use zuno_ui::{
    Theme,
    actions::{CONTEXT, ShowContextMenu},
    components::{Glyph, ScrollArea, Tooltip},
    i18n::{t, t_with},
    motion::{self, Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, mix, press as press_again, press_bounce, press_clock},
    theme::hsla,
};

use super::super::{MenuTarget, Spec, TargetMenuAction};
use crate::{
    app::{Input, Inputs, Modules},
    hub::{
        self,
        ui::{self, handler, interactive},
    },
    state::{Changes, Store},
};

pub const SPEC: Spec = Spec { key: "zunoActions", label: "widgets.kind.zunoActions", glyph: "dock" };

/// Most keys in a row.
pub const COLUMNS: usize = 4;

/// A glyph of the widget's own set, `size` logical px.
pub fn glyph(name: &str, size: f32, color: Hsla, theme: &Theme) -> Svg {
    svg()
        .path(zuno_core::icons::style_path(theme.tokens().icons, "actions", name))
        .flex_none()
        .size(theme.px(size))
        .text_color(color)
}

/// Asks the app to run a command (any surface, any thread of the UI).
pub fn send(command: Command, cx: &mut App) {
    cx.global::<Inputs>().send(Input::ZunoActions(command));
}

// ---- Words -------------------------------------------------------------------------------------

pub fn action_name(action: &Action, cx: &App) -> SharedString {
    t(cx, &format!("widgets.zunoActions.action.{}", action.slug()))
}

/// `full` is the desktop card's wording ("Tight notch" rather than "Notch").
fn shape_name(shape: DockShape, full: bool, cx: &App) -> SharedString {
    let key = match shape {
        DockShape::TightNotch => "notch",
        DockShape::FloatingIsland => "island",
        DockShape::FlushTab => "tab",
    };
    let form = if full { "full" } else { "short" };
    t(cx, &format!("widgets.zunoActions.shape.{key}.{form}"))
}

/// Last part of a path or the host of an address, to name a Run key.
fn tail(target: &str) -> Option<String> {
    let target = target.trim().trim_end_matches(['\\', '/']);
    let name = match target.split_once("://") {
        Some((_, rest)) => rest.split('/').next().unwrap_or(rest),
        None => target.rsplit(['\\', '/']).next().unwrap_or(target),
    };
    (!name.is_empty()).then(|| name.to_string())
}

/// The label a key has when the user gave none.
pub fn automatic_label(key: &Key, state: &State, cx: &App) -> SharedString {
    let own = || t(cx, &format!("widgets.zunoActions.key.{}", key.action.slug()));
    match &key.action {
        Action::Shape if key.state_label => shape_name(state.shape, false, cx),
        Action::RunSet { set } => Store::of(cx).config.set(set).map_or_else(own, |s| s.name.clone().into()),
        Action::OpenFolder { path } | Action::RunScript { path } => tail(path).map_or_else(own, Into::into),
        Action::OpenUrl { url } => tail(url).map_or_else(own, Into::into),
        _ => own(),
    }
}

pub fn label(key: &Key, state: &State, cx: &App) -> SharedString {
    match key.label.as_deref().map(str::trim).filter(|l| !l.is_empty()) {
        Some(label) => label.to_string().into(),
        None => automatic_label(key, state, cx),
    }
}

/// "Notch · Dev set": the dock the keys control; no `shape` leaves its name out.
pub fn status(state: &State, shape: Option<bool>, cx: &App) -> SharedString {
    let mut parts = Vec::new();
    if let Some(full) = shape {
        parts.push(shape_name(state.shape, full, cx).to_string());
    }
    if let Some(set) = &state.set {
        parts.push(t_with(cx, "widgets.zunoActions.set", &[("name", set)]).to_string());
    }
    parts.join(" · ").into()
}

// ---- The key grid ------------------------------------------------------------------------------

/// Sizes of one key, logical px.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub icon: f32,
    pub text: f32,
    /// Between icon and label.
    pub label_gap: f32,
    /// Between keys.
    pub gap: f32,
    /// Height of a key; one with room to spare grows up to `max`.
    pub tile: f32,
    pub max: f32,
    /// Most keys in a row.
    pub columns: usize,
    pub label: Label,
}

/// Where a key has its label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Under,
    Beside,
    /// In the tooltip.
    Hidden,
}

impl Metrics {
    pub const PREVIEW: Self =
        Self { icon: 18.0, text: 10.0, label_gap: 4.0, gap: 6.0, tile: 52.0, max: 52.0, ..Self::BASE };
    const SMALL: Self = Self { icon: 15.0, text: 9.0, label_gap: 2.0, gap: 5.0, tile: 40.0, max: 86.0, ..Self::BASE };
    const MEDIUM: Self = Self { icon: 17.0, text: 9.0, label_gap: 3.0, gap: 6.0, tile: 46.0, max: 96.0, ..Self::BASE };
    const LARGE: Self = Self { icon: 24.0, text: 11.0, label_gap: 5.0, gap: 8.0, tile: 68.0, max: 110.0, ..Self::BASE };
    const BASE: Self = Self {
        icon: 0.0,
        text: 0.0,
        label_gap: 0.0,
        gap: 0.0,
        tile: 0.0,
        max: 0.0,
        columns: COLUMNS,
        label: Label::Under,
    };

    /// The keys of a card in the hub panel: they fill it, so fewer keys are bigger ones.
    fn panel(size: WidgetSize, keys: usize) -> Self {
        let base = Self { gap: 6.0, max: f32::MAX, ..Self::BASE };
        match (size, keys) {
            // One row high: a row of keys, then two rows of low ones, then icons alone.
            (WidgetSize::Small, ..=4) => Self { icon: 20.0, text: 9.5, label_gap: 4.0, tile: 64.0, ..base },
            (WidgetSize::Small, 5..=6) => {
                Self { icon: 14.0, text: 9.0, label_gap: 4.0, tile: 29.0, columns: 3, label: Label::Beside, ..base }
            }
            (WidgetSize::Small, _) => Self { icon: 16.0, tile: 29.0, columns: 6, label: Label::Hidden, ..base },
            (_, ..=4) => Self { icon: 24.0, text: 11.0, label_gap: 5.0, tile: 46.0, columns: 2, ..base },
            (WidgetSize::Medium, 5..=6) => {
                Self { icon: 21.0, text: 10.0, label_gap: 5.0, tile: 46.0, columns: 3, ..base }
            }
            (WidgetSize::Large, 5..=9) => {
                Self { icon: 20.0, text: 10.0, label_gap: 4.0, tile: 46.0, columns: 3, ..base }
            }
            _ => Self { icon: 17.0, text: 9.0, label_gap: 3.0, tile: 46.0, ..base },
        }
    }
}

/// Each key's row and its place in it, `(row, column, keys in the row)`: rows of up to
/// `most` keys as even as they can be, so no row leaves a hole.
fn places(count: usize, most: usize) -> Vec<(usize, usize, usize)> {
    let rows = count.div_ceil(most).max(1);
    let (each, longer) = (count / rows, count % rows);
    (0..rows)
        .flat_map(|row| {
            let columns = each + usize::from(row < longer);
            (0..columns).map(move |column| (row, column, columns))
        })
        .collect()
}

/// What a press on a key does in the place that shows it.
pub type Press = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// A press that goes straight to the app.
pub fn press() -> Press {
    Rc::new(|id, _, cx| send(Command::Run(id), cx))
}

/// One key: a tile that fills with the accent while it is on, its icon, its label and, for the keys
/// that switch something, a light. Right-click opens the widget menu with "Edit key" at the top.
#[allow(clippy::too_many_arguments)]
fn tile(
    id: ElementId,
    key: &Key,
    leaving: bool,
    view: &View,
    metrics: Metrics,
    on_press: &Press,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let name = label(key, &view.state, cx);
    // The window theme decides: the dock may draw with another one.
    let on = key.is_on(&view.state, Theme::of(cx).is_dark());
    let clock = press_clock(&id, window, cx);
    let (run, run_id, pressed) = (on_press.clone(), key.id.clone(), clock.clone());
    let run = (!leaving).then(|| {
        handler(move |window, cx| {
            press_again(&pressed, cx);
            run(run_id.clone(), window, cx);
        })
    });
    let (el, i) = interactive(id.clone(), action_name(&key.action, cx), run, window, cx);
    let lit = animate(child_id(&id, "on"), f32::from(u8::from(on)), Transition::spring(cx), window, cx);
    let held = animate(child_id(&id, "held"), f32::from(u8::from(i.pressed)), Transition::hover(cx), window, cx);
    // Holding the key sinks it; letting go plays the short bounce even for a quick click.
    let scale = (1.0 - 0.06 * held).min(press_bounce(&clock, window, cx));
    let filled = if view.settings.highlight { lit.clamp(0.0, 1.0) } else { 0.0 };
    // The icon swells while the key changes state.
    let pop = 1.0 + 0.8 * (lit * (1.0 - lit)).max(0.0);
    let icon = metrics.icon * (1.0 + 0.08 * i.hover) * pop * scale;
    let ink = mix(mix(hsla(c.text_secondary), hsla(c.text_primary), i.hover), hsla(c.text_on_accent), filled);
    let radius = s(theme.corners((metrics.icon * 0.5).round().max(7.0)));
    let light = key.is_toggle().then(|| {
        let side = if metrics.icon > 20.0 {
            6.0
        } else if metrics.tile < 40.0 {
            4.0
        } else {
            5.0
        };
        let glow = if view.settings.highlight { hsla(c.text_on_accent) } else { hsla(c.accent) };
        div().absolute().top(s(side)).right(s(side)).size(s(side)).rounded_full().bg(mix(
            hsla(c.stroke_strong),
            glow,
            lit.clamp(0.0, 1.0),
        ))
    });
    let raised = [
        vec![theme.shadow(&Shadow::new(0.0, 2.0, 8.0, c.accent_glow))],
        theme.shadows(&theme.tokens().shadows.control),
    ];
    let face = div()
        .absolute()
        .inset(s((1.0 - scale) * metrics.icon * 1.4))
        .rounded(radius)
        .child(div().absolute().inset_0().rounded(radius).bg(hsla(c.subtle)).shadow(vec![theme.ring(c.stroke)]))
        .child(div().absolute().inset_0().rounded(radius).bg(hsla(c.subtle_hover)).opacity(i.hover))
        .when(filled > 0.0, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(radius)
                    .bg(theme.gradient(&theme.tokens().gradients.accent))
                    .shadow(raised.concat())
                    .opacity(filled * (1.0 - 0.08 * i.hover)),
            )
        })
        .children(light);
    let labelled = view.settings.labels && metrics.label != Label::Hidden;
    let (edit_id, key_edit_id) = (key.id.clone(), key.id.clone());
    let (right_menu, key_menu) = (on_menu.clone(), on_menu.clone());
    let el = el
        .size_full()
        .flex()
        .when(metrics.label != Label::Beside, |el| el.flex_col())
        .items_center()
        .justify_center()
        .gap(s(metrics.label_gap))
        .when(!leaving, |el| el.cursor_pointer())
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            right_menu(e.position, Some(MenuTarget::ActionKey(edit_id.clone())), window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| {
            key_menu(window.mouse_position(), Some(MenuTarget::ActionKey(key_edit_id.clone())), window, cx);
        })
        .child(face)
        .child(div().relative().flex_none().size(s(metrics.icon)).flex().items_center().justify_center().child(glyph(
            key.glyph(),
            icon,
            ink,
            theme,
        )))
        .when(labelled, |el| {
            el.child(
                div()
                    .relative()
                    .min_w_0()
                    .max_w_full()
                    .when(metrics.label == Label::Under, |el| el.px(s(4.0)))
                    .truncate()
                    .text_size(s(metrics.text))
                    .line_height(s(metrics.text + 3.0))
                    .text_color(ink)
                    .child(name.clone()),
            )
        })
        .when(!labelled, |el| el.tooltip(Tooltip::text(name)))
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    ui::measure(&id, el, window, cx).size_full().into_any_element()
}

/// The keys as tiles that share the width of their row. With a `room` (logical px) the rows also
/// share its height. Keys that come, go or change place move there.
#[allow(clippy::too_many_arguments)]
pub fn grid(
    prefix: &str,
    view: &View,
    metrics: Metrics,
    room: Option<f32>,
    on_press: &Press,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let s = |v: f32| theme.px(v);
    let keys: Vec<&Key> = view.settings.visible().collect();
    let places = places(keys.len(), metrics.columns);
    let rows = places.last().map_or(1, |p| p.0 + 1) as f32;
    let shared = room.map_or(0.0, |room| (room + metrics.gap) / rows - metrics.gap);
    let height = shared.clamp(metrics.tile, metrics.max);
    let empty = keys.is_empty();
    let items = keys.into_iter().zip(places).map(|(key, at)| (key.id.clone(), (key.clone(), at))).collect();
    let mut tiles = Vec::new();
    for row in motion::rows(SharedString::from(format!("{prefix}:grid")), items, window, cx) {
        let (key, (line, column, columns)) = &row.item;
        let id: ElementId = SharedString::from(format!("{prefix}:{}", key.id)).into();
        let mut ease = |name: &'static str, to: f32| animate(child_id(&id, name), to, Transition::data(cx), window, cx);
        let left = ease("x", *column as f32 / *columns as f32);
        let width = ease("w", 1.0 / *columns as f32);
        let top = ease("y", *line as f32 * (height + metrics.gap));
        let height = ease("h", height);
        let content = tile(id, key, row.leaving, view, metrics, on_press, on_menu, theme, window, cx);
        tiles.push(
            div()
                .absolute()
                .left(relative(left))
                .w(relative(width))
                .top(s(top))
                .h(s(height))
                .px(s(metrics.gap / 2.0))
                .opacity(row.opacity)
                .child(content),
        );
    }
    let total = animate(
        SharedString::from(format!("{prefix}:grid-height")),
        rows * (height + metrics.gap) - metrics.gap,
        Transition::data(cx),
        window,
        cx,
    );
    div()
        .relative()
        .w_full()
        .h(s(total))
        .flex()
        .items_center()
        .justify_center()
        .when(empty, |el| {
            el.child(
                div()
                    .text_size(s(metrics.text + 1.0))
                    .text_color(hsla(theme.tokens().colors.text_secondary))
                    .child(t(cx, "widgets.zunoActions.empty")),
            )
        })
        // Half a gap hangs over each side, so the outer keys end at the edges.
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(s(-metrics.gap / 2.0))
                .right(s(-metrics.gap / 2.0))
                .children(tiles),
        )
        .into_any_element()
}

// ---- Card, rail --------------------------------------------------------------------------------

/// Corner radius of the card (the desktop window paints its base and shadow with it).
pub fn radius(size: WidgetSize) -> f32 {
    match size {
        WidgetSize::Large => 14.0,
        _ => 8.0,
    }
}

/// Room of the dock drawn over the keys of a Large panel card.
const SCENE: f32 = 58.0;

/// The dock the keys control, drawn small: its shape at the top of a screen (sunk into the edge while
/// it hides by itself), then the words.
fn scene(view: &View, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let shape = view.state.shape;
    let mut ease = |name: &'static str, to: f32| animate(name, to, Transition::data(cx), window, cx);
    // Off the edge, the corners at the edge, those below and how wide it is.
    let (off, above, below, wide) = match shape {
        DockShape::TightNotch => (0.0, 0.0, 5.0, 46.0),
        DockShape::FloatingIsland => (4.0, 7.0, 7.0, 46.0),
        DockShape::FlushTab => (0.0, 0.0, 7.0, 40.0),
    };
    let (off, above, below, wide) = (
        ease("actions-scene:off", off),
        ease("actions-scene:above", above),
        ease("actions-scene:below", below),
        ease("actions-scene:wide", wide),
    );
    let shoulders = ease("actions-scene:shoulders", f32::from(u8::from(shape == DockShape::TightNotch)));
    let hidden = ease("actions-scene:hidden", f32::from(u8::from(view.state.auto_hide)));
    let full = ease("actions-scene:full", f32::from(u8::from(view.state.over_fullscreen)));
    let (screen_w, screen_h, tall) = (88.0, SCENE - 4.0, 15.0);
    let ink = hsla(c.text_primary);
    let dock = div()
        .absolute()
        .top(s(off - (tall - 5.0 + off) * hidden))
        .left(s((screen_w - wide) / 2.0))
        .w(s(wide))
        .h(s(tall))
        .rounded_t(s(above))
        .rounded_b(s(below))
        .bg(theme.gradient(&theme.tokens().gradients.accent))
        .flex()
        .items_center()
        .justify_center()
        .gap(s(3.0))
        .children((0..4).map(|_| div().size(s(5.0)).rounded(s(1.5)).bg(hsla(c.text_on_accent).opacity(0.9))));
    // The notch widens where it meets the edge.
    let shoulder = div()
        .absolute()
        .top_0()
        .left(s((screen_w - wide) / 2.0 - 5.0))
        .w(s(wide + 10.0))
        .h(s(2.5))
        .rounded_b(s(2.5))
        .bg(hsla(c.accent))
        .opacity(shoulders);
    // The window under the dock: a frame that reaches the edges while the dock stays over full screen.
    let inset = motion::lerp(12.0, 0.0, full);
    let app = div()
        .absolute()
        .left(s(inset))
        .right(s(inset))
        .bottom(s(motion::lerp(6.0, 0.0, full)))
        .top(s(motion::lerp(22.0, 0.0, full)))
        .rounded(s(3.0))
        .bg(ink.opacity(0.07))
        .border_1()
        .border_color(ink.opacity(0.08));
    let screen = div()
        .flex_none()
        .relative()
        .w(s(screen_w))
        .h(s(screen_h))
        .rounded(s(theme.corners(7.0)))
        .overflow_hidden()
        .bg(hsla(c.subtle))
        .child(app)
        .child(shoulder)
        .child(dock)
        .child(
            div()
                .absolute()
                .inset_0()
                .rounded(s(theme.corners(7.0)))
                .border(s(1.5))
                .border_color(hsla(c.stroke_strong)),
        );
    let line = |text: SharedString, size: f32| {
        div().w_full().truncate().text_size(s(size)).line_height(s(size + 5.0)).child(text)
    };
    let words = (shape_name(shape, true, cx), status(&view.state, None, cx));
    let words = motion::swap("actions-scene:words", words.clone(), words, window, cx);
    div()
        .flex_none()
        .w_full()
        .h(s(SCENE))
        .flex()
        .items_center()
        .gap(s(12.0))
        .child(screen)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .opacity(words.opacity)
                .child(line(words.value.0.clone(), 13.0).font_weight(theme.semibold()))
                .child(line(words.value.1.clone(), 11.0).text_color(hsla(c.text_secondary))),
        )
        .into_any_element()
}

/// A panel card with no keys: their places, one of them asking to be filled.
fn no_keys(prefix: &str, size: WidgetSize, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(format!("{prefix}:none")).into();
    let edit = handler(|_, cx| send(Command::Edit(None), cx));
    let (el, i) = interactive(id.clone(), t(cx, "widgets.zunoActions.empty"), Some(edit), window, cx);
    let radius = s(theme.corners(8.0));
    let rows = match size {
        WidgetSize::Small => 1,
        WidgetSize::Medium => 2,
        WidgetSize::Large => 3,
    };
    let key = |first: bool| {
        let el = div().absolute().inset_0().rounded(radius).flex().items_center().justify_center();
        let face = if first {
            el.border(s(1.5))
                .border_dashed()
                .border_color(mix(hsla(c.stroke_strong), hsla(c.accent), i.hover))
                .bg(hsla(c.accent).opacity(0.08 + 0.1 * i.hover))
                .child(Glyph::new("plus").size(16.0 * (1.0 + 0.1 * i.hover)).color(hsla(c.accent_glyph)))
        } else {
            el.bg(hsla(c.subtle)).shadow(vec![theme.ring(c.stroke)]).opacity(0.6)
        };
        div().relative().flex_1().h_full().child(face)
    };
    let el = el
        .size_full()
        .cursor_pointer()
        .flex()
        .flex_col()
        .gap(s(6.0))
        .children((0..rows).map(|row| {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .gap(s(6.0))
                .children((0..COLUMNS).map(|column| key(row == 0 && column == 0)))
        }))
        .child(
            div()
                .flex_none()
                .w_full()
                .text_center()
                .text_size(s(11.0))
                .line_height(s(14.0))
                .text_color(mix(hsla(c.text_secondary), hsla(c.text_primary), i.hover))
                .child(t(cx, "widgets.zunoActions.empty")),
        )
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    ui::measure(&id, el, window, cx).size_full().into_any_element()
}

/// The keys of a panel card, filling its height under the dock drawn small in a Large one.
#[allow(clippy::too_many_arguments)]
fn panel_content(
    prefix: &str,
    view: &View,
    size: WidgetSize,
    on_press: &Press,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let s = |v: f32| theme.px(v);
    let count = view.settings.visible().count();
    let shown = motion::swap(SharedString::from(format!("{prefix}:any")), count == 0, count == 0, window, cx);
    let content = if shown.value {
        no_keys(prefix, size, theme, window, cx)
    } else {
        let (pad, gap) = (panel_pad(size), 10.0);
        let scene = (size == WidgetSize::Large && view.settings.status).then(|| scene(view, theme, window, cx));
        let room = size.panel_height() - 2.0 * pad - if scene.is_some() { SCENE + gap } else { 0.0 };
        let metrics = Metrics::panel(size, count);
        let lines = count.div_ceil(metrics.columns) as f32;
        let scrolls = lines * (metrics.tile + metrics.gap) - metrics.gap > room + 0.5;
        let keys = grid(prefix, view, metrics, Some(room), on_press, on_menu, theme, window, cx);
        let keys = if scrolls {
            ScrollArea::new("zuno-actions-panel-scroll")
                .flex_1()
                .min_h_0()
                .mr(s(-pad))
                .child(div().w_full().min_w_0().pr(s(pad)).child(keys))
                .into_any_element()
        } else {
            div().flex_1().min_h_0().w_full().child(keys).into_any_element()
        };
        div().size_full().flex().flex_col().gap(s(gap)).children(scene).child(keys).into_any_element()
    };
    div().flex_1().min_h_0().w_full().opacity(shown.opacity).child(content).into_any_element()
}

fn panel_pad(size: WidgetSize) -> f32 {
    match size {
        WidgetSize::Small => 10.0,
        WidgetSize::Medium => 12.0,
        WidgetSize::Large => 14.0,
    }
}

/// A desktop card's title, dock status and keys.
#[allow(clippy::too_many_arguments)]
fn desktop_content(
    prefix: &str,
    view: &View,
    size: WidgetSize,
    on_press: &Press,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> (AnyElement, f32) {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let large = size == WidgetSize::Large;
    let (metrics, pad, gap) = match size {
        WidgetSize::Small => (Metrics::SMALL, 10.0, 8.0),
        WidgetSize::Medium => (Metrics::MEDIUM, 12.0, 10.0),
        WidgetSize::Large => (Metrics::LARGE, 16.0, 12.0),
    };
    let line_h = if large { 18.0 } else { 14.0 };
    let title = div()
        .flex_none()
        .text_size(s(if large { 14.0 } else { 11.0 }))
        .line_height(s(line_h))
        .font_weight(if large { zuno_shell::gpui::FontWeight::BOLD } else { theme.semibold() })
        .child(t(cx, "widgets.zunoActions.title"));
    let line = view.settings.status.then(|| {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(s(if large { 11.0 } else { 10.0 }))
            .line_height(s(line_h))
            .text_color(hsla(c.text_tertiary))
            .child(status(&view.state, Some(large), cx))
    });
    let header = div()
        .flex_none()
        .h(s(line_h))
        .flex()
        .items_baseline()
        .gap(s(if large { 8.0 } else { 6.0 }))
        .child(title)
        .children(line);
    let room = size.size_for(WidgetKind::ZunoActions).1 - 2.0 * pad - line_h - gap;
    let keys = grid(prefix, view, metrics, Some(room), on_press, on_menu, theme, window, cx);
    let content = if view.settings.visible().next().is_none() {
        div().w_full().flex_1().min_h_0().flex().items_center().justify_center().child(keys).into_any_element()
    } else {
        let (mr, pr) = match size {
            WidgetSize::Small => (-8.0, 10.0),
            WidgetSize::Medium => (-10.0, 12.0),
            WidgetSize::Large => (-14.0, 14.0),
        };
        ScrollArea::new("zuno-actions-desktop-scroll")
            .flex_1()
            .min_h_0()
            .mr(s(mr))
            .child(div().w_full().min_w_0().pr(s(pr)).child(keys))
            .into_any_element()
    };
    let content = div().size_full().flex().flex_col().gap(s(gap)).child(header).child(content).into_any_element();
    (content, pad)
}

/// The widget's own card: no title row of the shared card and no ⋯ button; right-click opens the
/// widget menu.
#[allow(clippy::too_many_arguments)]
pub fn card(
    prefix: &str,
    view: &View,
    size: WidgetSize,
    desktop: bool,
    on_press: Press,
    on_menu: TargetMenuAction,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = Theme::for_window(window, cx).clone();
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let (content, pad) = if desktop {
        desktop_content(prefix, view, size, &on_press, &on_menu, &theme, window, cx)
    } else {
        (panel_content(prefix, view, size, &on_press, &on_menu, &theme, window, cx), panel_pad(size))
    };
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    shadows.push(theme.shadow(&Shadow::inset(0.0, 1.0, 0.0, c.highlight)));
    let id: ElementId = SharedString::from(format!("{prefix}:card")).into();
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let corner = s(if desktop { theme.corners(radius(size)) } else { theme.card_radius() });
    let key_menu = on_menu.clone();
    div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .w_full()
        .min_w_0()
        .h_full()
        .min_h_0()
        .overflow_hidden()
        .flex()
        .flex_col()
        .p(s(pad))
        .rounded(corner)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .role(Role::Group)
        .aria_label(t(cx, SPEC.label))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, None, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key_menu(window.mouse_position(), None, window, cx))
        .child(content)
        .when(ring, |el| el.child(focus_ring(&theme, corner, 1.0)))
        .into_any_element()
}

/// The rail's live icon: the first four keys as a 2 × 2 grid inside the 48 px circular card.
pub fn rail(view: &View, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let icons: Vec<_> = view
        .settings
        .visible()
        .take(4)
        .map(|key| {
            let on = key.is_on(&view.state, theme.is_dark()) && view.settings.highlight;
            let id = SharedString::from(format!("rail-key:{}", key.id));
            let lit = animate(id, f32::from(u8::from(on)), Transition::hover(cx), window, cx);
            let ink = mix(hsla(c.text_secondary), hsla(c.accent), lit);
            glyph(key.glyph(), 13.0, ink, theme).into_any_element()
        })
        .collect();
    if icons.is_empty() {
        return Glyph::new(SPEC.glyph).size(18.0).color(hsla(c.text_secondary)).into_any_element();
    }
    let mut icons = icons.into_iter();
    let rows = std::iter::from_fn(|| {
        let pair: Vec<_> = icons.by_ref().take(2).collect();
        (!pair.is_empty()).then(|| div().flex().justify_center().gap(s(4.0)).children(pair))
    });
    div().flex().flex_col().gap(s(4.0)).children(rows).into_any_element()
}

// ---- Running keys ------------------------------------------------------------------------------

/// Whether a theme id draws dark right now.
fn theme_is_dark(id: &str, cx: &App) -> bool {
    let users = &Store::of(cx).user_themes;
    ThemeChoice::parse(id, users).resolve(platform::uses_dark_mode(true), users).is_dark()
}

fn run_item(item: Item) {
    // ShellExecute can block on slow shell extensions: keep the UI thread free.
    std::thread::spawn(move || {
        if let Err(e) = zuno_core::launch::launch(&item) {
            eprintln!("action key {} failed: {e}", item.name);
        }
    });
}

fn run(modules: &Modules, action: &Action, cx: &mut App) {
    match action {
        Action::AutoHide | Action::Fullscreen | Action::Shape => {
            hub::edit(cx, |c| c.press_dock_key(action));
        }
        Action::Theme => {
            let dark = Theme::of(cx).is_dark();
            let remembered = Store::of(cx).config.zuno_actions().and_then(|s| s.other_theme.clone());
            let remembered_dark = remembered.as_deref().map(|id| theme_is_dark(id, cx));
            hub::edit(cx, |c| c.press_theme_key(dark, |_| remembered_dark.unwrap_or(!dark)));
        }
        Action::NextSet => modules.dock(cx, |d, w, cx| d.step_section(1, w, cx)),
        Action::PreviousSet => modules.dock(cx, |d, w, cx| d.step_section(-1, w, cx)),
        Action::HideDock => modules.dock(cx, |d, w, cx| d.hide_now(w, cx)),
        Action::OpenZuno => modules.hub(cx, |h, w, cx| h.show(w, cx)),
        Action::Search => modules.hub(cx, |h, w, cx| h.show_search(w, cx)),
        Action::Settings => modules.hub(cx, |h, w, cx| h.show_settings(w, cx)),
        Action::RunSet { set } => modules.hub(cx, |h, _, cx| h.launch_set(set, cx)),
        Action::OpenFolder { path } => run_item(Item::folder(path)),
        Action::RunScript { path } => run_item(Item::script(path)),
        Action::OpenUrl { url } => {
            let url = url.clone();
            std::thread::spawn(move || {
                if let Err(e) = zuno_core::launch::open_url(&url) {
                    eprintln!("action key failed: {e}");
                }
            });
        }
        Action::MoveEdge | Action::Lock | Action::NewDock => {}
    }
}

/// The app side of [`Command`].
pub fn handle(modules: &Modules, command: Command, cx: &mut App) {
    match command {
        Command::Run(id) => {
            let config = &Store::of(cx).config;
            if !config.widget_active(WidgetKind::ZunoActions) {
                return;
            }
            let key = config.zuno_actions().and_then(|s| s.key(&id)).map(|k| k.action.clone());
            if let Some(action) = key {
                run(modules, &action, cx);
            }
        }
        Command::Edit(key) => {
            modules.hub(cx, |h, w, cx| {
                h.show_widget_settings(WidgetKind::ZunoActions, w, cx);
                if let Some(key) = key {
                    h.select_action_key(&key, w, cx);
                }
            });
        }
        Command::Refresh => {
            let changes = Changes { config: true, ..Changes::default() };
            modules.hub(cx, |h, w, cx| h.store_changed(changes, w, cx));
            modules.desktop(cx, |d, cx| d.sync(cx));
        }
        // Answered by the input loop, which owns the hotkeys.
        Command::Probe(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_even_and_leave_no_hole() {
        let rows = |count| {
            let places = places(count, COLUMNS);
            assert_eq!(places.len(), count);
            let mut rows: Vec<usize> = Vec::new();
            for (row, column, columns) in places {
                rows.resize(rows.len().max(row + 1), columns);
                assert!(column < columns && columns == rows[row] && columns <= COLUMNS);
            }
            rows
        };
        assert_eq!(rows(0), [0usize; 0]);
        assert_eq!(rows(3), [3]);
        assert_eq!(rows(5), [3, 2]);
        assert_eq!(rows(7), [4, 3]);
        assert_eq!(rows(10), [4, 3, 3]);
    }

    #[test]
    fn a_panel_card_shows_a_dozen_keys_without_scrolling() {
        for size in WidgetSize::ALL {
            for count in 1..=12 {
                let metrics = Metrics::panel(size, count);
                let rows = count.div_ceil(metrics.columns) as f32;
                let scene = if size == WidgetSize::Large { SCENE + 10.0 } else { 0.0 };
                let room = size.panel_height() - 2.0 * panel_pad(size) - scene;
                assert!(rows * (metrics.tile + metrics.gap) - metrics.gap <= room + 0.5, "{size:?} {count}");
            }
        }
    }

    #[test]
    fn run_keys_are_named_after_their_target() {
        assert_eq!(tail(r"C:\work\tools\").as_deref(), Some("tools"));
        assert_eq!(tail(r"C:\s\build.ps1").as_deref(), Some("build.ps1"));
        assert_eq!(tail("https://github.com/Morphy137").as_deref(), Some("github.com"));
        assert_eq!(tail("  ").as_deref(), None);
    }
}
