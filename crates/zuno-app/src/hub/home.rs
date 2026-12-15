//! The hub's left column (`.left` in `Main.svelte`): the search row, the Home layer (Pinned grid
//! with drag reorder, or search results, plus the optional All apps section) with the All apps
//! column that opens on its right, the Recent drawer that opens upward above the footer, and the
//! footer.

use zuno_core::{
    dialog::PickKind,
    hub::{ItemKind as Kind, ItemView, PinnedView, SearchResult, relative_time},
    tokens::{DurationToken, EasingToken},
};
use zuno_shell::gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    Point, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, deferred, div, point,
    prelude::FluentBuilder as _, px, relative,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind, ScrollArea, SearchInput, Section, Tile},
    i18n::{plural, t, t_with},
    motion::{Transition, animate, child_id},
    style::{bounds_state, focus_ring, measured, measured_anchor, presence},
    theme::{TextSize, hsla},
};

use super::{
    Hub, MenuSpec, Page,
    sort::{Drag, Grid},
    tile_id,
    ui::{self, handler, interactive, nav},
};
use crate::state::Store;

/// Recent shows about four rows; the rest scrolls.
const RECENT_MAX: f32 = 164.0;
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

    // ---- Search row ------------------------------------------------------------------------------
    let search = ui::measure(
        &"hub-search".into(),
        SearchInput::new("hub-search-field", &hub.search, t(cx, "search.placeholder")),
        window,
        cx,
    )
    .flex_1()
    .min_w_0()
    .flex();
    let all_apps = {
        let id: ElementId = "hub-all-apps".into();
        let (el, i) = interactive(
            id.clone(),
            t(cx, "section.allApps.link"),
            Some(handler(on_hub(cx, |hub, window, cx| {
                if hub.page == Page::AllApps {
                    hub.close_all_apps(window, cx);
                } else {
                    hub.page = Page::AllApps;
                    cx.notify();
                }
            }))),
            window,
            cx,
        );
        let on = hub.page == Page::AllApps;
        let el = el
            .flex_none()
            .h(s(34.0))
            .px(s(8.0))
            .flex()
            .items_center()
            .rounded(theme.radius_control())
            .text_size(theme.text_size(TextSize::Caption))
            .text_color(zuno_ui::style::mix(
                hsla(c.text_secondary),
                hsla(c.text_primary),
                if on { 1.0 } else { i.hover },
            ))
            .child(t(cx, "section.allApps.link"))
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
        ui::measure(&id, el, window, cx)
    };
    let more_open = hub.more_open;
    let more = ui::square(
        "hub-more",
        "more",
        t(cx, "header.more"),
        34.0,
        more_open,
        handler(on_hub(cx, |hub, _, cx| {
            hub.more_open = !hub.more_open;
            cx.notify();
        })),
        window,
        cx,
    );
    let bar = div().flex_none().flex().items_center().gap(s(8.0)).child(search).child(all_apps).child(more);

    // ---- Layers ----------------------------------------------------------------------------------
    let to_apps = hub.page == Page::AllApps;
    let page_t = animate(
        "hub-page",
        f32::from(u8::from(to_apps)),
        if to_apps { Transition::bounce(cx) } else { Transition::token(cx, DurationToken::Fast, EasingToken::Exit) },
        window,
        cx,
    );
    let home_layer = {
        let content = if searching { results(hub, window, cx) } else { home(hub, &config, window, cx) };
        let (tile_width, ..) = cell(cx);
        div()
            .flex_1()
            .min_w(px(tile_width))
            .h_full()
            .child(ScrollArea::new("hub-home-scroll").size_full().child(content))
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
    let footer = footer(hub, &config, window, cx);
    let more_menu = more_menu(hub, &config, window, cx);

    let left = div()
        .id("hub-left")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .gap(s(12.0))
        .pt(s(12.0))
        .px(s(24.0))
        .pb(s(16.0))
        .child(bar)
        .child(views)
        .children(recent)
        .child(div().flex_none().h(px(1.)).bg(hsla(c.stroke)))
        .child(footer)
        .children(more_menu);
    ui::measure(&"hub-left".into(), left, window, cx).size_full().into_any_element()
}

/// The Home layer without a search: the Pinned grid (or its empty hint) and the All apps section.
fn home(
    hub: &mut Hub,
    config: &zuno_core::config::HubConfig,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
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
        content = content.child(section.child(app_list(hub, "section", window, cx)));
    }
    content.into_any_element()
}

fn empty(text: SharedString, center: bool, cx: &App) -> AnyElement {
    let theme = Theme::of(cx);
    let s = |v: f32| theme.px(v);
    div()
        .text_size(theme.text_size(TextSize::Caption))
        .text_color(hsla(theme.tokens().colors.text_tertiary))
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
        window.request_animation_frame();
    }
    let mut cells: Vec<AnyElement> = Vec::new();
    let mut lifted: Option<AnyElement> = None;
    for (index, key) in keys.iter().enumerate() {
        let Some(pin) = hub.model.pinned.iter().find(|p| &p.key() == key).cloned() else { continue };
        let tile = pinned_tile(&pin, index, cx);
        if dragging.as_ref().is_some_and(|d| &d.key == key) {
            // The slot stays as an accent drop indicator; the tile follows the pointer on top.
            cells.push(
                div()
                    .flex_none()
                    .w(px(w))
                    .h(px(h))
                    .rounded(theme.radius_control())
                    .bg(hsla(c.accent_glow))
                    .shadow(vec![theme.ring(c.accent)])
                    .opacity(0.7)
                    .into_any_element(),
            );
            if let (Some(drag), Some(bounds)) = (&dragging, measured_bounds) {
                let at = drag.pointer - drag.grab - bounds.origin;
                let mut shadows = theme.popup_shadows(8.0, 14.0, c.shadow_popup);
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
                .id(SharedString::from(format!("cell:{key}")))
                .role(Role::ListItem)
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
        .children(cells)
        .children(lifted);
    measured_anchor(&"hub-grid".into(), grid_el, &grid_bounds, window).w_full().into_any_element()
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
fn results(hub: &mut Hub, _window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    if hub.results.is_empty() {
        let query = hub.query.trim().to_string();
        return empty(t_with(cx, "search.empty", &[("query", &query)]), true, cx);
    }
    let (_, _, gap) = cell(cx);
    let tiles: Vec<AnyElement> = hub
        .results
        .clone()
        .into_iter()
        .map(|result| {
            let id: ElementId = SharedString::from(format!("res:{}", result.key())).into();
            match result {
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
            }
        })
        .collect();
    let _ = theme;
    div().w_full().flex().flex_wrap().content_start().gap(px(gap)).children(tiles).into_any_element()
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
    let rows: Vec<AnyElement> =
        hub.model
            .apps
            .clone()
            .into_iter()
            .map(|app| {
                let id: ElementId = SharedString::from(format!("{scope}-app:{}", app.id)).into();
                let (item_id, name) = (app.id.clone(), app.name.clone());
                let item = app.as_item();
                let active = hub.menu.as_ref().is_some_and(|m| {
                    m.open && matches!(&m.spec, MenuSpec::Item { item: m_item, .. } if m_item == &item)
                });
                let (el, _, _) = ui::row(
                    id.clone(),
                    app.name.clone(),
                    row_h,
                    active,
                    handler(on_hub(cx, move |hub, window, cx| hub.launch(&item_id, &name, window, cx))),
                    window,
                    cx,
                );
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
    div()
        .flex()
        .flex_col()
        .id(SharedString::from(format!("{scope}-app-list")))
        .role(Role::List)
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
        return div().flex_none().mt(s(-12.0)).into_any_element();
    }
    let row_h = theme.tokens().layout.row_height;
    let row_gap = theme.tokens().layout.row_gap;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let body: AnyElement = if hub.model.recent.is_empty() {
        empty(t(cx, "recent.empty"), false, cx)
    } else {
        let rows: Vec<AnyElement> = hub
            .model
            .recent
            .clone()
            .into_iter()
            .map(|recent| {
                let item = recent.item;
                let id: ElementId = SharedString::from(format!("recent:{}", item.id)).into();
                let (item_id, name) = (item.id.clone(), item.name.clone());
                let active = hub.menu.as_ref().is_some_and(|m| {
                    m.open && matches!(&m.spec, MenuSpec::Item { item: m_item, .. } if m_item == &item)
                });
                let (el, _, _) = ui::row(
                    id.clone(),
                    item.name.clone(),
                    row_h,
                    active,
                    handler(on_hub(cx, move |hub, window, cx| hub.launch(&item_id, &name, window, cx))),
                    window,
                    cx,
                );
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
        div()
            .flex()
            .flex_col()
            .gap(px(row_gap))
            .id("results")
            .role(Role::List)
            .aria_label(t(cx, "section.recent"))
            .children(rows)
            .into_any_element()
    };
    let content = measured(div().pt(s(12.0)).child(body), &body_bounds);
    let height = full.min(f32::from(s(RECENT_MAX)));
    if full <= 0.0 {
        window.request_animation_frame();
    }
    div()
        .flex_none()
        .mt(s(-12.0))
        .h(px(height * t_open.max(0.0)))
        .overflow_hidden()
        .opacity(t_open.clamp(0.0, 1.0))
        .child(ScrollArea::new("hub-recent-scroll").h(px(height.max(1.0))).child(content))
        .into_any_element()
}

fn footer(
    hub: &mut Hub,
    config: &zuno_core::config::HubConfig,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let recent_toggle = config.recent.visible.then(|| {
        let collapsed = config.recent.collapsed;
        let open = !collapsed;
        let label = t_with(
            cx,
            if collapsed { "section.expand" } else { "section.collapse" },
            &[("name", &t(cx, "section.recent"))],
        );
        let id: ElementId = "hub-recent-toggle".into();
        let (el, i) = interactive(
            id.clone(),
            label,
            Some(handler(on_hub(cx, move |hub, _, cx| hub.set_section(true, |p| p.collapsed = !collapsed, cx)))),
            window,
            cx,
        );
        let chevron = animate(
            child_id(&id, "chevron"),
            f32::from(u8::from(open)),
            Transition::token(cx, DurationToken::Normal, EasingToken::Enter),
            window,
            cx,
        );
        let lift = ui::eased(&id, "lift", if i.pressed { 0.0 } else { -i.hover }, window, cx);
        let count = hub.model.recent.len() as u64;
        let el = el
            .flex_none()
            .ml(s(-8.0))
            .top(s(lift))
            .h(s(30.0))
            .flex()
            .items_center()
            .gap(s(6.0))
            .px(s(8.0))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .text_size(theme.text_size(TextSize::Caption))
            .text_color(hsla(c.text_secondary))
            .aria_expanded(open)
            // Points up while closed: the list opens upward.
            .child(Glyph::new("chevronDown").size(12.0).color(hsla(c.glyph)).rotated(180.0 * (1.0 - chevron)))
            .child(div().font_weight(theme.semibold()).text_color(hsla(c.text_primary)).child(t(cx, "section.recent")))
            .when(count > 0, |el| {
                el.child(
                    div()
                        .text_color(hsla(c.text_tertiary))
                        .child(format!("· {}", plural(cx, "section.items", count, &[]))),
                )
            })
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
        ui::measure(&id, el, window, cx)
    });
    let notice = hub.notice.clone().map(|notice| {
        div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_right()
            .text_size(theme.text_size(TextSize::Caption))
            .text_color(hsla(c.danger))
            .id("hub-notice")
            .role(Role::Status)
            .child(notice)
    });
    let gear = ui::square(
        "hub-settings",
        "settings",
        t(cx, "quick.title"),
        30.0,
        false,
        handler(on_hub(cx, |hub, _, cx| hub.toggle_quick_settings(cx))),
        window,
        cx,
    );
    div()
        .flex_none()
        .h(s(30.0))
        .flex()
        .items_center()
        .gap(s(8.0))
        .children(recent_toggle)
        .children(notice)
        .child(div().flex_1())
        .child(gear)
        .into_any_element()
}

/// The ⋯ flyout (`SectionMenu.svelte`): New set, Pin a folder, Pin a script, and the optional
/// sections as checks.
fn more_menu(
    hub: &mut Hub,
    config: &zuno_core::config::HubConfig,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Option<AnyElement> {
    let id: ElementId = "hub-more-menu".into();
    let t_open = presence(&id, hub.more_open, window, cx)?;
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    type Run = Box<dyn Fn(&mut Hub, &mut Window, &mut Context<Hub>)>;
    let mut rows: Vec<(ElementId, &'static str, Option<bool>, SharedString, Run)> = vec![
        (
            "more-new-set".into(),
            "plus",
            None,
            t(cx, "header.more.newSet"),
            Box::new(|hub, window, cx| {
                hub.more_open = false;
                let set_id = hub.create_set(cx);
                hub.refresh(cx);
                hub.open_set(&set_id, None, true, window, cx);
            }),
        ),
        (
            "more-folder".into(),
            "folder",
            None,
            t(cx, "header.more.addFolder"),
            Box::new(|hub, window, cx| {
                hub.more_open = false;
                hub.add_path(PickKind::Folder, None, window, cx);
            }),
        ),
        (
            "more-script".into(),
            "script",
            None,
            t(cx, "header.more.addScript"),
            Box::new(|hub, window, cx| {
                hub.more_open = false;
                hub.add_path(PickKind::Script, None, window, cx);
            }),
        ),
    ];
    let (recent, all) = (config.recent.visible, config.all_apps.visible);
    rows.push((
        "more-recent".into(),
        "",
        Some(recent),
        t(cx, "section.recent"),
        Box::new(move |hub, _, cx| hub.set_section(true, |p| p.visible = !recent, cx)),
    ));
    rows.push((
        "more-all".into(),
        "",
        Some(all),
        t(cx, "sections.allAppsAz"),
        Box::new(move |hub, _, cx| hub.set_section(false, |p| p.visible = !all, cx)),
    ));
    let mut items: Vec<AnyElement> = Vec::new();
    for (i, (row_id, glyph, checked, label, run)) in rows.into_iter().enumerate() {
        if i == 3 {
            items.push(div().h(px(1.)).bg(hsla(c.stroke)).into_any_element());
        }
        let run = std::rc::Rc::new(run);
        let (el, it) = interactive(
            row_id.clone(),
            label.clone(),
            Some(handler(on_hub(cx, move |hub, window, cx| {
                run(hub, window, cx);
                cx.notify();
            }))),
            window,
            cx,
        );
        let slide = ui::eased(&row_id, "slide", 2.0 * it.hover, window, cx);
        let lead = match checked {
            Some(true) => Glyph::new("check").size(14.0).color(hsla(c.accent)).into_any_element(),
            Some(false) => div().flex_none().size(s(14.0)).into_any_element(),
            None => Glyph::new(glyph).size(14.0).color(hsla(c.glyph)).into_any_element(),
        };
        let el = el
            .role(if checked.is_some() { Role::MenuItemCheckBox } else { Role::MenuItem })
            .when_some(checked, |el, on| el.aria_toggled(if on { Toggled::True } else { Toggled::False }))
            .h(s(32.0))
            .flex()
            .items_center()
            .gap(s(10.0))
            .px(s(10.0))
            .left(s(slide))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle).opacity(it.hover.max(f32::from(u8::from(it.ring)))))
            .text_size(theme.text_size(TextSize::Control))
            .child(lead)
            .child(label);
        items.push(ui::measure(&row_id, el, window, cx).into_any_element());
    }
    let mut shadows = vec![theme.ring(c.window_stroke)];
    shadows.push(theme.shadow(&zuno_core::tokens::Shadow::inset(0.0, 1.0, 0.0, c.highlight)));
    shadows.extend(theme.popup_shadows(8.0, 24.0, c.shadow_menu));
    let view = cx.entity().downgrade();
    let panel = div()
        .id(id.clone())
        .role(Role::Menu)
        .aria_label(t(cx, "header.more"))
        .absolute()
        .top(s(64.0 - 8.0 * (1.0 - t_open)))
        .right(s(16.0))
        .w(s(230.0))
        .flex()
        .flex_col()
        .gap(s(2.0))
        .p(s(6.0))
        .opacity((t_open * 1.6).min(1.0))
        .rounded(theme.radius_window())
        .bg(theme.gradient(&theme.tokens().gradients.popup))
        .shadow(shadows)
        .children(items)
        .when(hub.more_open, |el| {
            el.occlude().on_mouse_down_out(move |_, window, cx| {
                // A press on the ⋯ button is left to the button, which toggles.
                if ui::pressed_on(&"hub-more".into(), window, cx) {
                    return;
                }
                let _ = view.update(cx, |hub, cx| {
                    hub.more_open = false;
                    cx.notify();
                });
            })
        });
    Some(deferred(panel).with_priority(2).into_any_element())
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
