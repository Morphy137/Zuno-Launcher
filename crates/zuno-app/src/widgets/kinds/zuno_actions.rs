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
        zuno_actions::{Action, Command, DOCK_EDGE, Edge, Key, State, View},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, ElementId, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Svg, Window, div, prelude::FluentBuilder as _, svg,
};
use zuno_ui::{
    Theme,
    actions::{CONTEXT, ShowContextMenu},
    components::{ScrollArea, Tooltip},
    i18n::{t, t_with},
    motion::{Transition, animate},
    style::{focus_handle, focus_ring, focus_visible, pointer, track_pointer},
    theme::hsla,
};

use super::super::{MenuTarget, Spec, TargetMenuAction};
use crate::{
    app::{Input, Inputs, Modules},
    hub,
    state::{Changes, Store},
};

pub const SPEC: Spec = Spec { key: "zunoActions", label: "widgets.kind.zunoActions", glyph: "dock" };

/// Keys per row, as designed.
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

pub fn edge_name(edge: Edge, cx: &App) -> SharedString {
    t(
        cx,
        match edge {
            Edge::Bottom => "widgets.zunoActions.edge.bottom",
            Edge::Top => "widgets.zunoActions.edge.top",
            Edge::Left => "widgets.zunoActions.edge.left",
            Edge::Right => "widgets.zunoActions.edge.right",
        },
    )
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
        Action::MoveEdge if key.state_label => edge_name(DOCK_EDGE, cx),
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

/// "Top · Notch · Dev set": the dock the keys control. The panel leaves the shape out.
pub fn status(state: &State, shape: Option<bool>, cx: &App) -> SharedString {
    let mut parts = vec![edge_name(DOCK_EDGE, cx).to_string()];
    if let Some(full) = shape {
        parts.push(shape_name(state.shape, full, cx).to_string());
    }
    if let Some(set) = &state.set {
        parts.push(t_with(cx, "widgets.zunoActions.set", &[("name", set)]).to_string());
    }
    parts.join(" · ").into()
}

// ---- The key grid ------------------------------------------------------------------------------

/// Sizes of one key column, logical px.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    pub icon: f32,
    pub text: f32,
    /// Between icon, label and the "on" dot.
    pub gap: f32,
    pub row_gap: f32,
}

impl Metrics {
    pub const PREVIEW: Self = Self { icon: 18.0, text: 10.0, gap: 5.0, row_gap: 12.0 };
    const SMALL: Self = Self { icon: 15.0, text: 9.0, gap: 3.0, row_gap: 10.0 };
    const PANEL: Self = Self { icon: 16.0, text: 9.0, gap: 4.0, row_gap: 12.0 };
    const LARGE: Self = Self { icon: 24.0, text: 11.0, gap: 7.0, row_gap: 18.0 };
}

/// What a press on a key does in the place that shows it.
pub type Press = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// A press that goes straight to the app.
pub fn press() -> Press {
    Rc::new(|id, _, cx| send(Command::Run(id), cx))
}

/// One bare key: icon, label and the "on" dot. Right-click opens the widget menu with "Edit key" at the top.
#[allow(clippy::too_many_arguments)]
fn cell(
    id: ElementId,
    key: &Key,
    view: &View,
    metrics: Metrics,
    on_press: &Press,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = theme.tokens().colors.clone();
    let name = label(key, &view.state, cx);
    let available = key.action.available();
    // The window theme decides: the dock may draw with another one.
    let on = key.is_on(&view.state, Theme::of(cx).is_dark()) && view.settings.highlight;
    let state = pointer(&id, window, cx);
    let p = *state.read(cx);
    let hover = animate(
        zuno_ui::motion::child_id(&id, "hover"),
        f32::from(u8::from(available && p.hovered)),
        Transition::hover(cx),
        window,
        cx,
    );
    let focus = zuno_ui::style::focus_handle(&id, window, cx);
    let ring = zuno_ui::style::focus_visible(&focus, window);
    let accent = hsla(c.accent);
    let ink = if on { accent } else { hsla(c.text_secondary) };
    let size = metrics.icon * (1.0 + 0.1 * hover) * if p.pressed && available { 0.92 } else { 1.0 };
    let s = |v: f32| theme.px(v);
    let radius = theme.radius_control();
    let (edit_id, key_edit_id, run_id, key_id) = (key.id.clone(), key.id.clone(), key.id.clone(), key.id.clone());
    let (run, run_key) = (on_press.clone(), on_press.clone());
    let (right_menu, key_menu) = (on_menu.clone(), on_menu.clone());
    let accessible = action_name(&key.action, cx);
    let mut el = div()
        .id(id)
        .relative()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap(s(metrics.gap))
        .role(Role::Button)
        .aria_label(accessible)
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            right_menu(e.position, Some(MenuTarget::ActionKey(edit_id.clone())), window, cx);
        })
        .child(div().flex_none().size(s(metrics.icon)).flex().items_center().justify_center().child(glyph(
            key.glyph(),
            size,
            ink,
            theme,
        )))
        .when(view.settings.labels, |el| {
            el.child(
                div()
                    .max_w_full()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(s(metrics.text))
                    .line_height(s(metrics.text + 3.0))
                    .text_color(ink)
                    .when(on, |el| el.font_weight(theme.semibold()))
                    .child(name),
            )
        })
        .child(div().flex_none().size(s(3.0)).rounded(s(1.5)).when(on, |el| el.bg(accent)));
    if available {
        el = track_pointer(el, &state)
            .cursor_pointer()
            .track_focus(&focus)
            .key_context(CONTEXT)
            .on_click(move |_, window, cx| run(run_id.clone(), window, cx))
            .on_action(move |_: &zuno_ui::actions::Activate, window, cx| run_key(key_id.clone(), window, cx))
            .on_action(move |_: &ShowContextMenu, window, cx| {
                key_menu(window.mouse_position(), Some(MenuTarget::ActionKey(key_edit_id.clone())), window, cx);
            })
            .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    } else {
        // The dock cannot do this yet: the key stays in its place, dimmed.
        el = el.opacity(0.45).tooltip(Tooltip::text(t(cx, "widgets.zunoActions.unavailable")));
    }
    el.into_any_element()
}

/// The keys in rows of [`COLUMNS`].
#[allow(clippy::too_many_arguments)]
pub fn grid(
    prefix: &str,
    view: &View,
    metrics: Metrics,
    on_press: &Press,
    on_menu: &TargetMenuAction,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let s = |v: f32| theme.px(v);
    if view.settings.keys.is_empty() {
        return div()
            .text_size(s(metrics.text + 1.0))
            .text_color(hsla(theme.tokens().colors.text_secondary))
            .child(t(cx, "widgets.zunoActions.empty"))
            .into_any_element();
    }
    let mut rows = Vec::new();
    for chunk in view.settings.keys.chunks(COLUMNS) {
        let mut cells: Vec<AnyElement> = chunk
            .iter()
            .map(|key| {
                let id: ElementId = SharedString::from(format!("{prefix}:{}", key.id)).into();
                cell(id, key, view, metrics, on_press, on_menu, theme, window, cx)
            })
            .collect();
        // Short last rows keep the column width.
        cells.extend((chunk.len()..COLUMNS).map(|_| div().flex_1().min_w_0().into_any_element()));
        rows.push(div().w_full().flex().items_start().children(cells));
    }
    div().w_full().flex().flex_col().gap(s(metrics.row_gap)).children(rows).into_any_element()
}

// ---- Card, rail --------------------------------------------------------------------------------

/// Corner radius of the card (the desktop window paints its base and shadow with it).
pub fn radius(size: WidgetSize) -> f32 {
    match size {
        WidgetSize::Large => 14.0,
        _ => 8.0,
    }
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
    let large = size == WidgetSize::Large;
    let (metrics, pad, gap) = match size {
        WidgetSize::Small => (Metrics::SMALL, 10.0, 10.0),
        WidgetSize::Medium => (Metrics::PANEL, 12.0, 12.0),
        WidgetSize::Large => (Metrics::LARGE, 22.0, 20.0),
    };
    let title = div()
        .flex_none()
        .text_size(s(if large { 14.0 } else { 11.0 }))
        .font_weight(if large { zuno_shell::gpui::FontWeight::BOLD } else { theme.semibold() })
        .child(t(cx, "widgets.zunoActions.title"));
    // The desktop card has room for the long shape name; the panel leaves the shape out.
    let shape = desktop.then_some(large);
    let line = view.settings.status.then(|| {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(s(10.0))
            .text_color(hsla(c.text_tertiary))
            .child(status(&view.state, shape, cx))
    });
    let header = if large {
        div().flex_none().flex().flex_col().child(title).children(line)
    } else {
        div().flex_none().flex().items_baseline().gap(s(6.0)).child(title).children(line)
    };
    let keys = grid(prefix, view, metrics, &on_press, &on_menu, &theme, window, cx);
    let content = if !desktop {
        keys
    } else if view.settings.keys.is_empty() {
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
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    shadows.push(theme.shadow(&Shadow::inset(0.0, 1.0, 0.0, c.highlight)));
    let id: ElementId = SharedString::from(format!("{prefix}:card")).into();
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let corner = s(theme.corners(radius(size)));
    let key_menu = on_menu.clone();
    div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .w_full()
        .min_w_0()
        .when(desktop, |el| el.h_full().min_h_0().overflow_hidden())
        .flex()
        .flex_col()
        .gap(s(gap))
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
        .child(header)
        .child(content)
        .when(ring, |el| el.child(focus_ring(&theme, corner, 1.0)))
        .into_any_element()
}

/// The rail's live icon: the first four keys as a 2 × 2 grid inside the 48 px circular card.
pub fn rail(view: &View, theme: &Theme) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let icons: Vec<_> = view
        .settings
        .keys
        .iter()
        .take(4)
        .map(|key| {
            let on = key.is_on(&view.state, theme.is_dark()) && view.settings.highlight;
            let ink = if on { hsla(c.accent) } else { hsla(c.text_secondary) };
            glyph(key.glyph(), 13.0, ink, theme).into_any_element()
        })
        .collect();
    if icons.is_empty() {
        return zuno_ui::components::Glyph::new(SPEC.glyph).size(18.0).color(hsla(c.text_secondary)).into_any_element();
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
    fn run_keys_are_named_after_their_target() {
        assert_eq!(tail(r"C:\work\tools\").as_deref(), Some("tools"));
        assert_eq!(tail(r"C:\s\build.ps1").as_deref(), Some("build.ps1"));
        assert_eq!(tail("https://github.com/Morphy137").as_deref(), Some("github.com"));
        assert_eq!(tail("  ").as_deref(), None);
    }
}
