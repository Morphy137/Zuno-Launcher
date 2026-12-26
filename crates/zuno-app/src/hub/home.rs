//! Pinned grid and results, optional All apps column, Recent drawer and bottom search bar.

use std::time::Instant;

use zuno_core::{
    hub::{ItemKind as Kind, ItemView, PinnedView, SearchResult, relative_time},
    tokens::{DurationToken, EasingToken},
};
use zuno_shell::gpui::{
    AnyElement, App, Context, Div, ElementId, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    point, prelude::FluentBuilder as _, px, relative,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind, ScrollArea, SearchInput, Section, Tile},
    i18n::{plural, t, t_with},
    marker::marker,
    motion::{Transition, animate, animate_from, swap},
    style::{bounds_state, measured, measured_anchor},
    theme::{TextSize, hsla},
};

use super::{
    Hub, MenuSpec, Page,
    sort::{Comers, Drag, Gone, Grid},
    tile_id,
    ui::{self, handler, nav},
};
use crate::{
    app::{Input, Inputs},
    state::Store,
};

/// Recent shows about four rows; the rest scrolls.
const RECENT_MAX: f32 = 164.0;
pub(super) const COLUMN_GAP: f32 = 8.0;
/// The All apps column: its share of the left column, its widest, and the gutter left for its
/// scrollbar (logical px). The Home layer keeps at least one tile beside it.
const APPS_SHARE: f32 = 0.45;
const APPS_MAX: f32 = 280.0;
const APPS_SCROLL_GUTTER: f32 = 14.0;

pub fn kind(kind: Kind) -> ItemKind {
    match kind {
        Kind::App => ItemKind::App,
        Kind::Folder => ItemKind::Folder,
        Kind::Script => ItemKind::Script,
    }
}

fn icon(item: &ItemView) -> Option<SharedString> {
    item.icon.clone().map(SharedString::from)
}

/// A callback into the hub from a component.
pub fn on_hub<F: Fn(&mut Hub, &mut Window, &mut Context<Hub>) + 'static>(
    cx: &Context<Hub>,
    f: F,
) -> impl Fn(&mut Window, &mut App) + 'static + use<F> {
    let view = cx.entity().downgrade();
    move |window, cx| {
        let _ = view.update(cx, |hub, cx| f(hub, window, cx));
    }
}

pub fn render(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let config = Store::of(cx).config.hub.clone();
    let searching = hub.searching();

    // ---- Layers ----------------------------------------------------------------------------------
    let to_apps = hub.page == Page::AllApps;
    let page_t = animate(
        "hub-page",
        f32::from(u8::from(to_apps)),
        if to_apps { Transition::enter(cx) } else { Transition::token(cx, DurationToken::Fast, EasingToken::Exit) },
        window,
        cx,
    );
    // The results and the grid take each other's place: the one that comes fades in.
    let layer = window.use_keyed_state("hub-layer", cx, |_, _| (searching, None::<Instant>));
    if layer.read(cx).0 != searching {
        layer.update(cx, |layer, _| *layer = (searching, Some(Instant::now())));
    }
    let enter = Transition::enter(cx);
    let layer_t = layer.read(cx).1.map_or(1.0, |since| enter.progress(since.elapsed()));
    if layer_t < 1.0 {
        zuno_ui::motion::frame(window, cx);
    }
    if !searching {
        hub.result_comers = Comers::default();
        hub.result_flip.reset();
    }
    let home_layer = {
        let content = if searching { results(hub, window, cx) } else { home(hub, &config, window, cx) };
        let (tile_width, ..) = cell(cx);
        div()
            .flex_1()
            .min_w(px(tile_width))
            .h_full()
            .when(!searching, |layer| {
                layer.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|hub, e: &MouseDownEvent, _, cx| {
                        hub.open_menu(e.position, MenuSpec::Grid, cx);
                    }),
                )
            })
            .child(ScrollArea::new("hub-home-scroll").size_full().child(content.opacity(layer_t)))
    };
    let apps_layer = (page_t > 0.001).then(|| {
        let count = hub.model.apps.len() as u64;
        let back = ui::square(
            "hub-apps-back",
            "back",
            t(cx, "allApps.back"),
            32.0,
            false,
            handler(on_hub(cx, |hub, window, cx| hub.close_all_apps(window, cx))),
            window,
            cx,
        );
        let head = div()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .h(s(32.0))
            .flex()
            .items_center()
            .gap(s(8.0))
            .child(back)
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(theme.text_size(TextSize::Body))
                    .font_weight(theme.semibold())
                    .child(t(cx, "section.allApps")),
            )
            .when(count > 0, |el| {
                el.child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(theme.text_size(TextSize::Caption))
                        .text_color(hsla(c.text_tertiary))
                        .child(format!("· {}", plural(cx, "section.items", count, &[]))),
                )
            });
        let list = app_list(hub, "apps", window, cx);
        div()
            .relative()
            .track_focus(&hub.apps_focus)
            .flex_basis(relative(APPS_SHARE))
            .flex_shrink(1.0)
            .min_w_0()
            .max_w(s(APPS_MAX))
            .h_full()
            .pl(s(8.0))
            .border_l_1()
            .border_color(hsla(c.stroke))
            .left(s(24.0 * (1.0 - page_t)))
            .opacity(page_t.clamp(0.0, 1.0))
            .child(
                ScrollArea::new("hub-apps-scroll").size_full().child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(s(12.0))
                        .pr(s(APPS_SCROLL_GUTTER))
                        .child(head)
                        .child(list),
                ),
            )
    });
    let views = div().flex_1().min_h_0().overflow_hidden().flex().gap(s(8.0)).child(home_layer).children(apps_layer);

    // ---- Recent drawer and footer ----------------------------------------------------------------
    let recent_open = config.recent.visible && !config.recent.collapsed && !searching;
    let recent = config.recent.visible.then(|| recent_drawer(hub, recent_open, window, cx));
    let footer = footer(hub, config.recent.visible, recent_open, window, cx);
    let has_notice = hub.notice.is_some();
    let notice = swap("hub-notice-text", has_notice, hub.notice.clone(), window, cx);
    let notice_t = animate("hub-notice-room", f32::from(u8::from(has_notice)), Transition::enter(cx), window, cx);
    let notice = (notice_t > 0.0).then(|| {
        div()
            .flex_none()
            // Without one it takes neither its line nor the gap above it.
            .mt(s(-COLUMN_GAP * (1.0 - notice_t)))
            .h(s(18.0 * notice_t))
            .line_height(s(18.0))
            .opacity(notice.opacity * notice_t)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_size(theme.text_size(TextSize::Control))
            .text_color(hsla(c.danger))
            .id("hub-notice")
            .role(Role::Status)
            .children(notice.value)
    });

    let left = div()
        .id("hub-left")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .gap(s(COLUMN_GAP))
        .pt(s(8.0))
        .px(s(16.0))
        .pb(s(FOOTER_INSET))
        .child(views)
        .children(recent)
        .children(notice)
        .child(div().flex_none().h(px(1.)).bg(hsla(c.stroke)))
        .child(footer);
    ui::measure(&"hub-left".into(), left, window, cx).size_full().into_any_element()
}

/// The Home layer without a search: the Pinned grid (or its empty hint) and the All apps section.
fn home(hub: &mut Hub, config: &zuno_core::config::HubConfig, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let mut content = div().flex().flex_col().gap(s(12.0));
    content = if hub.model.pinned.is_empty() {
        content.child(empty(t(cx, "pinned.empty"), false, cx))
    } else {
        content.child(pinned_grid(hub, window, cx))
    };
    if config.all_apps.visible {
        let collapsed = config.all_apps.collapsed;
        let count = hub.model.apps.len() as u64;
        let mut section = Section::new("hub-all-apps-section", t(cx, "section.allApps"), collapsed)
            .on_toggle(on_hub(cx, move |hub, _, cx| hub.set_section(false, |p| p.collapsed = !collapsed, cx)));
        if count > 0 {
            section = section.hint(plural(cx, "section.items", count, &[]));
        }
        content = content.child(
            div()
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .child(section.child(app_list(hub, "section", window, cx))),
        );
    }
    content
}

fn empty(text: SharedString, center: bool, cx: &App) -> AnyElement {
    let theme = Theme::of(cx);
    let s = |v: f32| theme.px(v);
    div()
        .text_size(theme.text_size(TextSize::Body))
        .text_color(hsla(theme.tokens().colors.text_primary))
        .overflow_hidden()
        .line_clamp(2)
        .map(|el| if center { el.my(s(40.0)).w_full().text_center() } else { el.mx(s(4.0)) })
        .child(text)
        .into_any_element()
}

/// Tile metrics in logical px: width, height, gap.
fn cell(cx: &App) -> (f32, f32, f32) {
    let theme = Theme::of(cx);
    let m = theme.tokens().layout.tile;
    (f32::from(theme.px(m.width)), f32::from(theme.px(m.height)), f32::from(theme.px(m.gap)))
}

/// The Pinned grid: tiles and set folders in the saved order; dragging one reorders the grid
/// live (the others glide with the spring token) and saves the order on drop.
fn pinned_grid(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let (w, h, gap) = cell(cx);
    let grid_bounds = ui::bounds(&"hub-grid".into(), window, cx);
    let measured_bounds = *grid_bounds.read(cx);
    let width = measured_bounds.map_or(530.0, |b| f32::from(b.size.width));
    let grid = Grid::new(width, w, h, gap);
    let dragging = hub.pin_drag.as_ref().filter(|d| d.active).cloned();
    let keys: Vec<String> = match &dragging {
        Some(drag) => drag.order.clone(),
        None => hub.model.pinned.iter().map(PinnedView::key).collect(),
    };
    let slots: Vec<(String, (f32, f32))> = keys.iter().enumerate().map(|(i, k)| (k.clone(), grid.slot(i))).collect();
    let spring = Transition::token(cx, DurationToken::Normal, EasingToken::Spring);
    let (offsets, running) = hub.pin_flip.offsets(&slots, dragging.as_ref().map(|d| d.key.as_str()), spring);
    if running {
        zuno_ui::motion::frame(window, cx);
    }
    let entries: Vec<(String, PinnedView, (f32, f32))> = slots
        .iter()
        .filter_map(|(k, at)| Some((k.clone(), hub.model.pinned.iter().find(|p| &p.key() == k)?.clone(), *at)))
        .collect();
    let (enter, exit) = (Transition::enter(cx), Transition::exit(cx));
    let (come, gone, coming) = hub.pin_comers.step(entries, false, enter, exit, Instant::now());
    if coming {
        zuno_ui::motion::frame(window, cx);
    }
    let gone: Vec<AnyElement> = gone.into_iter().map(gone_tile).collect();
    let mut cells: Vec<AnyElement> = Vec::new();
    let mut lifted: Option<AnyElement> = None;
    for (index, key) in keys.iter().enumerate() {
        let Some(pin) = hub.model.pinned.iter().find(|p| &p.key() == key).cloned() else { continue };
        let tile = pinned_tile(&pin, index, cx);
        if dragging.as_ref().is_some_and(|d| &d.key == key) {
            // The slot stays as an accent drop indicator, which glides to the next one; the tile
            // follows the pointer on top.
            let rise = animate_from("pin-lift", 0.0, 1.0, Transition::enter(cx), window, cx);
            let drop = div()
                .size_full()
                .rounded(theme.radius_control())
                .bg(hsla(c.accent_glow))
                .shadow(vec![theme.ring(c.accent)])
                .opacity(0.7 * rise);
            let drop = marker("pin-drop", index as u64, drop, window, cx);
            cells.push(div().relative().flex_none().w(px(w)).h(px(h)).child(drop).into_any_element());
            if let (Some(drag), Some(bounds)) = (&dragging, measured_bounds) {
                let at = drag.pointer - drag.grab - bounds.origin;
                let slot = grid.slot(index);
                let at = drawn_to(at, point(px(slot.0), px(slot.1)), h.min(w) / 2.0);
                let mut shadows = theme.popup_shadows(8.0 * rise, 14.0 * rise, c.shadow_popup);
                shadows.truncate(1);
                lifted = Some(
                    div()
                        .absolute()
                        .left(at.x)
                        .top(at.y)
                        .rounded(theme.radius_control())
                        .shadow(shadows)
                        .child(tile)
                        .into_any_element(),
                );
            }
            continue;
        }
        let offset = offsets.get(key).copied().unwrap_or(point(px(0.), px(0.)));
        let key_down = key.clone();
        let id = tile_id(key);
        let view = cx.entity().downgrade();
        cells.push(
            div()
                .relative()
                .flex_none()
                .left(offset.x)
                .top(offset.y)
                .opacity(come.get(key).copied().unwrap_or(1.0))
                .id(SharedString::from(format!("cell:{key}")))
                .role(Role::ListItem)
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, move |e, window, cx| {
                    let origin = ui::anchor_bounds(&id, window, cx).map_or(e.position, |b| b.origin);
                    let _ = view.update(cx, |hub, _| {
                        if hub.searching() {
                            return;
                        }
                        let order = hub.model.pinned.iter().map(PinnedView::key).collect();
                        hub.pin_drag = Some(Drag::new(key_down.clone(), index, e.position, e.position - origin, order));
                    });
                })
                .child(tile)
                .into_any_element(),
        );
    }
    let grid_el = div()
        .relative()
        .w_full()
        .flex()
        .flex_wrap()
        .content_start()
        .gap(px(gap))
        .id("pinned-grid")
        .role(Role::List)
        .aria_label(t(cx, "section.pinned"))
        .children(gone)
        .children(cells)
        .children(lifted);
    measured_anchor(&"hub-grid".into(), grid_el, &grid_bounds, window).w_full().into_any_element()
}

/// A tile dragged to `at` leans towards the `slot` that waits for it once it is within `reach`.
fn drawn_to(at: Point<Pixels>, slot: Point<Pixels>, reach: f32) -> Point<Pixels> {
    let away = slot - at;
    let near = 1.0 - (f32::from(away.x).hypot(f32::from(away.y)) / reach).min(1.0);
    at + point(away.x * (0.45 * near), away.y * (0.45 * near))
}

/// The dragged tile was let go: it slides from under the pointer into its slot.
pub fn release_pinned(hub: &mut Hub, cx: &App) {
    let Some(drag) = hub.pin_drag.as_ref().filter(|d| d.active) else { return };
    let Some(bounds) = ui::anchor(&"hub-grid".into(), cx) else { return };
    let (w, h, gap) = cell(cx);
    let slot = Grid::new(f32::from(bounds.size.width), w, h, gap).slot(drag.index());
    let slot = point(px(slot.0), px(slot.1));
    let away = drawn_to(drag.pointer - drag.grab - bounds.origin, slot, h.min(w) / 2.0) - slot;
    hub.pin_flip.release(drag.key.clone(), (f32::from(away.x), f32::from(away.y)));
}

/// A tile that is no longer pinned, on its way out.
fn gone_tile(gone: Gone<PinnedView>) -> AnyElement {
    let id = SharedString::from(format!("gone:{}", gone.entry.key()));
    let tile = match gone.entry {
        PinnedView::Item { item } => Tile::item(id, item.name.clone(), kind(item.kind), icon(&item)),
        PinnedView::Set { name, preview, .. } => {
            Tile::set(id, name, preview.iter().map(|i| (kind(i.kind), icon(i))).collect())
        }
    };
    div().absolute().left(px(gone.at.0)).top(px(gone.at.1)).opacity(gone.opacity).child(tile).into_any_element()
}

/// One Pinned tile (an item or a set folder) with its open and context-menu handlers.
fn pinned_tile(pin: &PinnedView, index: usize, cx: &mut Context<Hub>) -> AnyElement {
    let key = pin.key();
    match pin {
        PinnedView::Item { item } => {
            let (id, name) = (item.id.clone(), item.name.clone());
            nav(&tile_id(&key), cx);
            let menu_item = item.clone();
            Tile::item(tile_id(&key), item.name.clone(), kind(item.kind), icon(item))
                .missing(item.missing)
                .on_open(on_hub(cx, move |hub, window, cx| hub.launch(&id, &name, window, cx)))
                .on_context({
                    let view = cx.entity().downgrade();
                    move |at, _, cx| {
                        let spec = MenuSpec::Item { item: menu_item.clone(), pinned: Some(index) };
                        let _ = view.update(cx, |hub, cx| hub.open_menu(at, spec, cx));
                    }
                })
                .into_any_element()
        }
        PinnedView::Set { set_id, name, preview, .. } => {
            set_tile(tile_id(&key), set_id, name, preview, Some(index), cx)
        }
    }
}

fn set_tile(
    id: ElementId,
    set_id: &str,
    name: &str,
    preview: &[ItemView],
    pinned: Option<usize>,
    cx: &mut Context<Hub>,
) -> AnyElement {
    nav(&id, cx);
    let open_id = set_id.to_string();
    let menu_id = set_id.to_string();
    let tile = id.clone();
    Tile::set(id, name.to_string(), preview.iter().map(|i| (kind(i.kind), icon(i))).collect())
        .on_open(on_hub(cx, move |hub, window, cx| {
            let bounds = ui::anchor_bounds(&tile, window, cx);
            hub.open_set(&open_id, bounds, false, window, cx);
        }))
        .on_context({
            let view = cx.entity().downgrade();
            move |at, _, cx| {
                let spec = MenuSpec::Set { set_id: menu_id.clone(), pinned };
                let _ = view.update(cx, |hub, cx| hub.open_menu(at, spec, cx));
            }
        })
        .into_any_element()
}

/// Search results: one grid ranked by usage, or "No results".
fn results(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    if hub.results.is_empty() {
        let query = hub.query.trim().to_string();
        let come = animate_from("hub-no-results", 0.0, 1.0, Transition::enter(cx), window, cx);
        return div().opacity(come).child(empty(t_with(cx, "search.empty", &[("query", &query)]), true, cx));
    }
    // Another query: the ones that stay glide along their row and the new ones come in. One that
    // changes row comes in there rather than fly across the grid.
    let (w, h, gap) = cell(cx);
    let bounds = bounds_state(&"hub-results".into(), window, cx);
    let grid = Grid::new(bounds.read(cx).map_or(530.0, |b| f32::from(b.size.width)), w, h, gap);
    let place = |index: usize, result: &SearchResult| {
        let at = grid.slot(index);
        (format!("{}@{}", result.key(), at.1), at)
    };
    let slots: Vec<(String, (f32, f32))> = hub.results.iter().enumerate().map(|(i, r)| place(i, r)).collect();
    let enter = Transition::enter(cx);
    let (offsets, sliding) = hub.result_flip.offsets(&slots, None, enter);
    let entries = slots.into_iter().map(|(key, at)| (key, (), at)).collect();
    let (come, _, coming) = hub.result_comers.step(entries, true, enter, Transition::INSTANT, Instant::now());
    if sliding || coming {
        zuno_ui::motion::frame(window, cx);
    }
    let tiles: Vec<AnyElement> = hub
        .results
        .clone()
        .into_iter()
        .enumerate()
        .map(|(index, result)| {
            let id: ElementId = SharedString::from(format!("res:{}", result.key())).into();
            let (key, _) = place(index, &result);
            let offset = offsets.get(&key).copied().unwrap_or_default();
            let come = come.get(&key).copied().unwrap_or(1.0);
            let tile = match result {
                SearchResult::Set { set_id, name, preview, .. } => set_tile(id, &set_id, &name, &preview, None, cx),
                SearchResult::Item(item) => {
                    nav(&id, cx);
                    let (item_id, name) = (item.id.clone(), item.name.clone());
                    let menu_item = item.clone();
                    Tile::item(id, item.name.clone(), kind(item.kind), icon(&item))
                        .missing(item.missing)
                        .on_open(on_hub(cx, move |hub, window, cx| hub.launch(&item_id, &name, window, cx)))
                        .on_context({
                            let view = cx.entity().downgrade();
                            move |at, _, cx| {
                                let spec = MenuSpec::Item { item: menu_item.clone(), pinned: None };
                                let _ = view.update(cx, |hub, cx| hub.open_menu(at, spec, cx));
                            }
                        })
                        .into_any_element()
                }
            };
            div()
                .relative()
                .flex_none()
                .left(offset.x)
                .top(offset.y + px(8.0 * (1.0 - come)))
                .opacity(come)
                .child(tile)
                .into_any_element()
        })
        .collect();
    let tiles = div().w_full().flex().flex_wrap().content_start().gap(px(gap)).children(tiles);
    measured(tiles, &bounds).w_full()
}

/// The A–Z list of catalog apps (the All apps section and view).
fn app_list(hub: &mut Hub, scope: &'static str, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    if !hub.model.catalog_ready {
        return empty(t(cx, "allApps.loading"), false, cx);
    }
    if hub.model.apps.is_empty() {
        return empty(t(cx, "allApps.empty"), false, cx);
    }
    let row_h = theme.tokens().layout.row_height;
    let mut lit = None;
    let rows: Vec<AnyElement> =
        hub.model
            .apps
            .clone()
            .into_iter()
            .enumerate()
            .map(|(index, app)| {
                let id: ElementId = SharedString::from(format!("{scope}-app:{}", app.id)).into();
                let (item_id, name) = (app.id.clone(), app.name.clone());
                let item = app.as_item();
                let active = hub.menu.as_ref().is_some_and(|m| {
                    m.open && matches!(&m.spec, MenuSpec::Item { item: m_item, .. } if m_item == &item)
                });
                let (el, i, _) = ui::row(
                    id.clone(),
                    app.name.clone(),
                    row_h,
                    handler(on_hub(cx, move |hub, window, cx| hub.launch(&item_id, &name, window, cx))),
                    window,
                    cx,
                );
                if active || (i.hovered && lit.is_none()) {
                    lit = Some(index);
                }
                let view = cx.entity().downgrade();
                let el = el
                    .on_mouse_down(MouseButton::Right, move |e, _, cx| {
                        let spec = MenuSpec::Item { item: item.clone(), pinned: None };
                        let _ = view.update(cx, |hub, cx| hub.open_menu(e.position, spec, cx));
                    })
                    .child(AppIcon::new(ItemKind::App, app.icon.clone().map(SharedString::from)).size(20.0))
                    .child(ui::ellipsis(app.name.clone()))
                    .when(app.pinned, |el| el.child(Glyph::new("check").size(14.0).color(hsla(c.text_tertiary))));
                ui::measure(&id, el, window, cx).into_any_element()
            })
            .collect();
    let light = ui::rows_light(scope, lit, theme.px(row_h), px(0.0), window, cx);
    div()
        .relative()
        .flex()
        .flex_col()
        .id(SharedString::from(format!("{scope}-app-list")))
        .role(Role::List)
        .children(light)
        .children(rows)
        .into_any_element()
}

/// Recent: a drawer above the footer that opens upward (about four rows, the rest scrolls).
fn recent_drawer(hub: &mut Hub, open: bool, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let transition = if open {
        Transition::token(cx, DurationToken::Normal, EasingToken::Enter)
    } else {
        Transition::token(cx, DurationToken::Fast, EasingToken::Standard)
    };
    let t_open = animate("hub-recent", f32::from(u8::from(open)), transition, window, cx);
    let body_bounds = bounds_state(&"hub-recent-body".into(), window, cx);
    let full = body_bounds.read(cx).map_or(0.0, |b| f32::from(b.size.height));
    if t_open <= 0.001 && !open {
        // Collapsed: the drawer cancels the column gap and takes no room.
        return div().flex_none().mt(s(-COLUMN_GAP)).into_any_element();
    }
    let row_h = theme.tokens().layout.row_height;
    let row_gap = theme.tokens().layout.row_gap;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let body: AnyElement = if hub.model.recent.is_empty() {
        empty(t(cx, "recent.empty"), false, cx)
    } else {
        let mut lit = None;
        let rows: Vec<AnyElement> = hub
            .model
            .recent
            .clone()
            .into_iter()
            .enumerate()
            .map(|(index, recent)| {
                let item = recent.item;
                let id: ElementId = SharedString::from(format!("recent:{}", item.id)).into();
                let (item_id, name) = (item.id.clone(), item.name.clone());
                let active = hub.menu.as_ref().is_some_and(|m| {
                    m.open && matches!(&m.spec, MenuSpec::Item { item: m_item, .. } if m_item == &item)
                });
                let (el, i, _) = ui::row(
                    id.clone(),
                    item.name.clone(),
                    row_h,
                    handler(on_hub(cx, move |hub, window, cx| hub.launch(&item_id, &name, window, cx))),
                    window,
                    cx,
                );
                if active || (i.hovered && lit.is_none()) {
                    lit = Some(index);
                }
                let (key, count) = relative_time(now.saturating_sub(recent.at));
                let when = plural(cx, key, count, &[]);
                let menu_item = item.clone();
                let view = cx.entity().downgrade();
                let el = el
                    .on_mouse_down(MouseButton::Right, move |e, _, cx| {
                        let spec = MenuSpec::Item { item: menu_item.clone(), pinned: None };
                        let _ = view.update(cx, |hub, cx| hub.open_menu(e.position, spec, cx));
                    })
                    .child(AppIcon::new(kind(item.kind), icon(&item)).size(18.0))
                    .child(ui::ellipsis(item.name.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_size(theme.text_size(TextSize::Small))
                            .text_color(hsla(c.text_tertiary))
                            .child(when),
                    );
                ui::measure(&id, el, window, cx).into_any_element()
            })
            .collect();
        let light = ui::rows_light("hub-recent-light", lit, theme.px(row_h), px(row_gap), window, cx);
        div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(row_gap))
            .id("results")
            .role(Role::List)
            .aria_label(t(cx, "section.recent"))
            .children(light)
            .children(rows)
            .into_any_element()
    };
    let content = measured(div().pt(s(COLUMN_GAP)).child(body), &body_bounds);
    let height = full.min(f32::from(s(RECENT_MAX)));
    if full <= 0.0 {
        zuno_ui::motion::frame(window, cx);
    }
    div()
        .flex_none()
        .mt(s(-COLUMN_GAP))
        .h(px(height * t_open.max(0.0)))
        .overflow_hidden()
        .opacity(t_open.clamp(0.0, 1.0))
        .child(ScrollArea::new("hub-recent-scroll").h(px(height.max(1.0))).child(content))
        .into_any_element()
}

pub(super) const FOOTER_INSET: f32 = 12.0;
pub(super) const ACTION_SIZE: f32 = 34.0;

pub(super) fn footer_overlay_bottom(open: f32) -> f32 {
    FOOTER_INSET + ACTION_SIZE + 8.0 * open
}

fn footer(
    hub: &mut Hub,
    show_recent: bool,
    recent_open: bool,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let root_focus = hub.root_focus.clone();
    let search = ui::measure(
        &"hub-search".into(),
        SearchInput::new("hub-search-field", &hub.search, t(cx, "search.placeholder"))
            .on_blur(move |window, cx| window.focus(&root_focus, cx)),
        window,
        cx,
    )
    .flex_1()
    .min_w_0()
    .flex();
    let recent_toggle = show_recent.then(|| {
        let label = t_with(
            cx,
            if recent_open { "section.collapse" } else { "section.expand" },
            &[("name", &t(cx, "section.recent"))],
        );
        ui::square(
            "hub-recent-toggle",
            "clockLine",
            label,
            ACTION_SIZE,
            recent_open,
            handler(on_hub(cx, move |hub, window, cx| {
                if hub.searching() {
                    hub.search.update(cx, |s, cx| s.set_value("", window, cx));
                    hub.set_query(String::new(), cx);
                }
                hub.set_section(true, |p| p.collapsed = recent_open, cx);
            })),
            window,
            cx,
        )
    });
    let all_apps = ui::square(
        "hub-all-apps",
        "apps",
        t(cx, "section.allApps"),
        ACTION_SIZE,
        hub.page == Page::AllApps,
        handler(on_hub(cx, |hub, window, cx| {
            if hub.page == Page::AllApps {
                hub.close_all_apps(window, cx);
            } else {
                hub.page = Page::AllApps;
                cx.notify();
            }
        })),
        window,
        cx,
    );
    let gear = ui::square(
        "hub-settings",
        "settings",
        t(cx, "quick.title"),
        ACTION_SIZE,
        hub.settings.quick.open,
        handler(on_hub(cx, |hub, _, cx| hub.toggle_quick_settings(cx))),
        window,
        cx,
    );
    let update = update_button(window, cx);
    div()
        .flex_none()
        .h(s(ACTION_SIZE))
        .flex()
        .items_center()
        .gap(s(4.0))
        .child(search)
        .children(update)
        .children(recent_toggle)
        .child(all_apps)
        .child(gear)
        .into_any_element()
}

/// A new Zuno waits to be installed: the button grows into the bar, and out of it when it is done.
fn update_button(window: &mut Window, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let offer = crate::update::offer(cx);
    let target = f32::from(u8::from(offer.is_some()));
    let shown = animate_from("hub-update-shown", 0.0, target, Transition::enter(cx), window, cx);
    if offer.is_none() && shown < 0.01 {
        return None;
    }
    let label = match offer {
        Some(version) => t_with(cx, "update.label", &[("version", &version)]),
        None => t(cx, "update.title"),
    };
    let button = ui::square(
        "hub-update",
        "import",
        label,
        ACTION_SIZE,
        true,
        handler(on_hub(cx, |_, _, cx| cx.global::<Inputs>().send(Input::InstallUpdate))),
        window,
        cx,
    );
    let width = Theme::of(cx).px(ACTION_SIZE * shown);
    Some(div().flex_none().w(width).flex().justify_center().opacity(shown).child(button).into_any_element())
}

/// Live drag over the Pinned grid: the slot under the dragged tile's centre takes it.
pub fn drag_pinned(hub: &mut Hub, position: Point<Pixels>, cx: &mut Context<Hub>) {
    let Some(drag) = hub.pin_drag.as_mut() else { return };
    let was_active = drag.active;
    if !drag.moved(position) {
        return;
    }
    if !was_active {
        hub.menu = None;
    }
    let Some(bounds) = ui::anchor(&"hub-grid".into(), cx) else { return };
    let (w, h, gap) = cell(cx);
    let grid = Grid::new(f32::from(bounds.size.width), w, h, gap);
    let Some(drag) = hub.pin_drag.as_mut() else { return };
    let x = f32::from(position.x - drag.grab.x - bounds.origin.x) + w / 2.0;
    let y = f32::from(position.y - drag.grab.y - bounds.origin.y) + h / 2.0;
    let len = drag.order.len();
    drag.place(grid.slot_at(x, y, len));
    cx.notify();
}
