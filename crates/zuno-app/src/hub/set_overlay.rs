//! The set overlay (`SetDialog.svelte`): a Windows 11 Start folder that grows out of its tile
//! over a dimmed hub. Its centred title is renamed in place (same box, no pencil); below it the
//! items grid with an add tile and Launch set / Edit layout / ⋯, or the app picker, or the
//! layout panel (each item's saved monitor and size, Save current layout, Clear position).
//!
//! GPUI 0.3 has no element transforms, so the growth is a clip box moving from the tile's rect
//! to the popup's with the popup's content centred in it (no scaling).

use std::time::Instant;

use zuno_core::{
    dialog::PickKind,
    hub::{self as model, ItemLayoutView, SetView},
    placement::session::{Failure, Outcome, Stage},
    tokens::{DurationToken, EasingToken, TileMetrics},
};
use zuno_shell::gpui::{
    AnyElement, Bounds, Context, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, deferred, div, point,
    prelude::FluentBuilder as _, px, size,
};
use zuno_ui::{
    Theme,
    actions::ShowContextMenu,
    components::{AppIcon, Button, Dialog, Glyph, ItemKind, ScrollArea, Tile, TileStatus},
    i18n::{t, t_with},
    marker::cascade,
    motion::{Transition, animate, animate_from, lerp, swap},
    style::{bounds_state, focus_ring, measured, mix, presence},
    theme::{TextSize, hsla},
};

use super::{
    Hub, MenuSpec, PANEL_WIDTH, RAIL_WIDTH, SetMode, edit,
    home::{footer_overlay_bottom, kind, on_hub},
    launch::ItemProgress,
    ui::{self, handler, interactive},
};

/// Popup width, padding and the item tiles inside it (fixed, not Personalization › Layout): four
/// 84 × 78 tiles 6 px apart in a 20 px padding, as in the design's «Set folder · open».
const POPUP_WIDTH: f32 = 394.0;
const POPUP_PAD: f32 = 20.0;
/// The title and its rename box share this height, so renaming shifts nothing.
const TITLE_HEIGHT: f32 = 32.0;
const ITEM_TILE: TileMetrics =
    TileMetrics { width: 84.0, height: 78.0, icon: 30.0, folder: 0.0, mini: 0.0, folder_pad: 0.0, gap: 6.0 };

pub fn render(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let open = hub.set.open.is_some();
    let transition = if open {
        Transition::token(cx, DurationToken::Normal, EasingToken::Enter)
    } else {
        Transition::token(cx, DurationToken::Fast, EasingToken::Exit)
    };
    let t = animate_from("hub-set", 0.0, f32::from(u8::from(open)), transition, window, cx);
    if !open && t <= 0.001 {
        hub.set.shown = None;
        return None;
    }
    let set = hub.open_set_view()?.clone();
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    // The popup stays clear of the widgets area on the right.
    let inset = if hub.widgets_collapsed(cx) { RAIL_WIDTH } else { PANEL_WIDTH };

    let content = popup(hub, &set, window, cx);
    // Registered as an anchor: the arrow keys stay inside the popup.
    let content_bounds = ui::bounds(&"hub-set-content".into(), window, cx);
    let view = cx.entity().downgrade();
    let scrim = div()
        .id("hub-set-scrim")
        .absolute()
        .top(s(34.0))
        .left_0()
        .right_0()
        .bottom_0()
        .flex()
        .justify_center()
        .items_start()
        .pt(s(32.0))
        .pr(s(inset))
        .child(div().absolute().inset_0().bg(hsla(c.scrim)).opacity(t.clamp(0.0, 1.0)))
        .when(open, |el| {
            el.occlude().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let _ = view.update(cx, |hub, cx| hub.close_set(window, cx));
            })
        });
    let slot_bounds = bounds_state(&("hub-set-slot", hub.set.opening).into(), window, cx);
    let (Some(full), Some(slot)) = (*content_bounds.read(cx), *slot_bounds.read(cx)) else {
        // Measure the resting layout before painting any surface, border or shadow.
        zuno_ui::motion::frame(window, cx);
        let probe = measured(measured(content, &content_bounds), &slot_bounds).opacity(0.0);
        return Some(deferred(scrim.child(probe)).with_priority(1).into_any_element());
    };
    // Another mode is taller or shorter: the popup grows or folds to it.
    let height = animate(
        ("hub-set-height", hub.set.opening),
        f32::from(full.size.height),
        Transition::token(cx, DurationToken::Fast, EasingToken::Enter),
        window,
        cx,
    );
    let full_size = size(full.size.width, px(height));
    // The clip box: from the tile's rect (window px) to the popup's.
    let clip: Bounds<Pixels> = match hub.set.tile {
        Some(tile) => {
            let p = t.clamp(0.0, 1.0);
            let x = lerp(f32::from(tile.origin.x), f32::from(slot.origin.x), p);
            let y = lerp(f32::from(tile.origin.y), f32::from(slot.origin.y), p);
            let w = lerp(f32::from(tile.size.width), f32::from(full_size.width), p);
            let h = lerp(f32::from(tile.size.height), f32::from(full_size.height), p);
            Bounds::new(point(px(x) - slot.origin.x, px(y) - slot.origin.y), size(px(w), px(h)))
        }
        None => Bounds::new(point(px(0.), s(8.0 * (1.0 - t))), full_size),
    };
    let radius = lerp(f32::from(theme.radius_control()), f32::from(theme.radius_window()), t.clamp(0.0, 1.0));
    let mut shadows = vec![theme.ring(c.window_stroke)];
    shadows.push(theme.shadow(&zuno_core::tokens::Shadow::inset(0.0, 1.0, 0.0, c.highlight)));
    shadows.extend(theme.popup_shadows(6.0, 20.0, c.shadow_popup));
    let popup_box = div()
        .id("hub-set-clip")
        .absolute()
        .left(clip.origin.x)
        .top(clip.origin.y)
        .w(clip.size.width)
        .h(clip.size.height)
        .overflow_hidden()
        .rounded(px(radius))
        .bg(theme.gradient(&theme.tokens().gradients.popup))
        .shadow(shadows)
        // It comes out of the tile and turns back into it.
        .opacity((t * 4.0).clamp(0.0, 1.0))
        .role(Role::Dialog)
        .aria_label(SharedString::from(set.name.clone()))
        .when(open, |el| {
            let (view, set_id) = (cx.entity().downgrade(), set.id.clone());
            el.occlude().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_mouse_down(
                MouseButton::Right,
                move |e, _, cx| {
                    cx.stop_propagation();
                    let _ = view.update(cx, |hub, cx| {
                        if !hub.set.renaming {
                            hub.open_set_menu(e.position, &set_id, cx);
                        }
                    });
                },
            )
        })
        .child(
            div()
                .absolute()
                // Centred in the box, so it travels with it.
                .left((clip.size.width - full_size.width) / 2.0)
                .top_0()
                .w(full_size.width)
                .opacity((t * 1.4).clamp(0.0, 1.0))
                .child(measured(content, &content_bounds)),
        );
    // The slot holds the popup's resting place in the layout.
    let slot_el = measured(div().w(full_size.width).h(full_size.height), &slot_bounds).relative().child(popup_box);
    Some(deferred(scrim.child(slot_el)).with_priority(1).into_any_element())
}

/// The popup's content at rest: title, subtitle and the current mode.
fn popup(hub: &mut Hub, set: &SetView, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let progress = hub.runtime.progress.get(&set.id).cloned();
    let launching = hub.runtime.is_busy(&set.id);

    // Display and edit share one box (same font, padding and size): no layout shift.
    let title: AnyElement = if hub.set.renaming {
        ui::field(
            &hub.set.rename,
            t(cx, if hub.set.draft.is_some() { "set.new" } else { "set.rename" }),
            TITLE_HEIGHT,
            window,
            cx,
        )
        .line_height(s(22.0))
        .overflow_hidden()
        .w(s(280.0))
        .text_size(theme.text_size(TextSize::Subtitle))
        .font_weight(theme.semibold())
        .into_any_element()
    } else {
        let id: ElementId = "set-title".into();
        let (el, i) = interactive(
            id.clone(),
            t_with(cx, "set.renameNamed", &[("name", &set.name)]),
            Some(handler(on_hub(cx, |hub, window, cx| hub.start_rename(window, cx)))),
            window,
            cx,
        );
        let menu_set = set.id.clone();
        let view = cx.entity().downgrade();
        let el = el
            .on_action(move |_: &ShowContextMenu, window, cx| {
                let at = window.mouse_position();
                let _ = view.update(cx, |hub, cx| hub.open_set_menu(at, &menu_set, cx));
            })
            .w(s(280.0))
            .h(s(TITLE_HEIGHT))
            .line_height(s(22.0))
            .justify_center()
            .px(s(8.0))
            .flex()
            .items_center()
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .text_size(theme.text_size(TextSize::Subtitle))
            .font_weight(theme.semibold())
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(set.name.clone())
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), -1.0)));
        ui::measure(&id, el, window, cx).into_any_element()
    };
    if hub.set.renaming {
        let empty = hub.set.rename.read(cx).value().trim().is_empty();
        return div()
            .w(s(POPUP_WIDTH))
            .flex()
            .flex_col()
            .items_center()
            .gap(s(14.0))
            .p(s(POPUP_PAD))
            .text_color(hsla(c.text_primary))
            .child(title)
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(s(8.0))
                    .child(
                        Button::secondary("set-cancel", t(cx, "set.cancel"))
                            .wide()
                            .on_click(on_hub(cx, Hub::cancel_rename)),
                    )
                    .child(
                        Button::primary("set-save", t(cx, "set.save"))
                            .wide()
                            .disabled(empty)
                            .on_click(on_hub(cx, Hub::commit_rename)),
                    ),
            )
            .into_any_element();
    }
    let subtitle = subtitle(set, progress.as_ref(), launching, cx);
    let head =
        div().w_full().flex().flex_col().items_center().gap(s(2.0)).child(title).child(
            div().text_size(theme.text_size(TextSize::Caption)).text_color(hsla(c.text_secondary)).child(subtitle),
        );

    let body = match hub.set.mode {
        SetMode::Items => items(hub.set.opening, set, progress.as_ref(), window, cx),
        SetMode::Picker => picker(hub, set, window, cx),
        SetMode::Layout => layout(hub, set, window, cx),
    };
    // Directional slide only on deliberate mode switches within the same opening (zero mount-flash).
    let mode_state = window
        .use_keyed_state("hub-set-mode-state", cx, |_, _| (hub.set.mode, hub.set.opening, 0.0_f32, None::<Instant>));
    let (prev_mode, prev_opening, mut dir, mut started) = *mode_state.read(cx);
    if prev_opening != hub.set.opening {
        dir = 0.0;
        started = None;
        mode_state.update(cx, |state, _| *state = (hub.set.mode, hub.set.opening, dir, started));
    } else if prev_mode != hub.set.mode {
        dir = if hub.set.mode == SetMode::Items { -1.0 } else { 1.0 };
        started = Some(Instant::now());
        mode_state.update(cx, |state, _| *state = (hub.set.mode, hub.set.opening, dir, started));
    }
    let come = started.map_or(1.0, |since| Transition::enter(cx).progress(since.elapsed()));
    if come < 1.0 {
        zuno_ui::motion::frame(window, cx);
    }
    let body = if come < 1.0 && dir != 0.0 {
        div().w_full().relative().left(s(18.0 * dir * (1.0 - come))).opacity(come).child(body).into_any_element()
    } else {
        body
    };
    div()
        .w(s(POPUP_WIDTH))
        .flex()
        .flex_col()
        .items_center()
        .gap(s(14.0))
        .p(s(POPUP_PAD))
        .text_color(hsla(c.text_primary))
        .child(head)
        .child(body)
        .into_any_element()
}

fn subtitle(
    set: &SetView,
    progress: Option<&std::collections::HashMap<String, ItemProgress>>,
    launching: bool,
    cx: &mut Context<Hub>,
) -> SharedString {
    if let Some(progress) = progress {
        let entries: Vec<&ItemProgress> = set.items.iter().filter_map(|i| progress.get(&i.id)).collect();
        let total = entries.len();
        let done = entries.iter().filter(|p| p.is_done() && p.outcome != Some(Outcome::Failed)).count();
        let failed = entries.iter().filter(|p| p.outcome == Some(Outcome::Failed)).count();
        let values: [(&str, &dyn std::fmt::Display); 3] = [("done", &done), ("total", &total), ("failed", &failed)];
        return if launching {
            t_with(cx, "set.launching", &values)
        } else if failed > 0 {
            t_with(cx, "set.launched.failed", &values)
        } else {
            t_with(cx, "set.launched", &values)
        };
    }
    let count = set.items.len();
    let count_text = if count == 1 { t(cx, "set.items.one") } else { t_with(cx, "set.items", &[("count", &count)]) };
    match set.layout_monitors {
        0 => count_text,
        1 => format!("{count_text} · {}", t(cx, "set.layout.saved.one")).into(),
        n => format!("{count_text} · {}", t_with(cx, "set.layout.saved", &[("count", &n)])).into(),
    }
}

fn status(progress: Option<&ItemProgress>, cx: &mut Context<Hub>) -> Option<TileStatus> {
    let p = progress?;
    let stage = |s: Stage| match s {
        Stage::Waiting => "launch.waiting",
        Stage::Launching => "launch.launching",
        Stage::Placing => "launch.placing",
        Stage::Done => "launch.launched",
    };
    if p.stage != Stage::Done {
        return Some(TileStatus::Busy(t(cx, stage(p.stage))));
    }
    Some(match p.outcome {
        Some(Outcome::Failed) => {
            let key = match p.failure.unwrap_or(Failure::LaunchFailed) {
                Failure::LaunchFailed => "launch.failure.launchFailed",
                Failure::NoWindow => "launch.failure.noWindow",
                Failure::Denied => "launch.failure.denied",
                Failure::Closed => "launch.failure.closed",
                Failure::NotOpen => "launch.failure.notOpen",
            };
            TileStatus::Failed(t(cx, key))
        }
        Some(Outcome::Placed) => TileStatus::Done(t(cx, "launch.placed")),
        Some(Outcome::Clamped) => TileStatus::Done(t(cx, "launch.clamped")),
        _ => TileStatus::Done(t(cx, "launch.launched")),
    })
}

/// The items grid with its add tile. There is no action row: Launch set is the Zuno actions key
/// "Run a set", and Edit layout is in the folder's right-click menu.
fn items(
    opening: usize,
    set: &SetView,
    progress: Option<&std::collections::HashMap<String, ItemProgress>>,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    // They follow the popup out of its tile, one after the other.
    let come = cascade(("set-items", opening), Transition::enter(cx), window, cx);
    let enter = |index: usize, tile: AnyElement| {
        let t = come.at(index);
        div().flex_none().relative().top(s(8.0 * (1.0 - t))).opacity(t).child(tile).into_any_element()
    };
    let mut tiles: Vec<AnyElement> = set
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let id: ElementId = SharedString::from(format!("set-item:{}", item.id)).into();
            ui::nav(&id, cx);
            let (item_id, name) = (item.id.clone(), item.name.clone());
            let (menu_set, menu_item) = (set.id.clone(), item.clone());
            let view = cx.entity().downgrade();
            let tile = Tile::item(id, item.name.clone(), kind(item.kind), item.icon.clone().map(SharedString::from))
                .metrics(ITEM_TILE)
                .missing(item.missing)
                .status(status(progress.and_then(|p| p.get(&item.id)), cx))
                .on_open(on_hub(cx, move |hub, window, cx| hub.launch(&item_id, &name, window, cx)))
                .on_context(move |at, _, cx| {
                    let spec = MenuSpec::SetItem { set_id: menu_set.clone(), item: menu_item.clone() };
                    let _ = view.update(cx, |hub, cx| hub.open_menu(at, spec, cx));
                });
            enter(index, tile.into_any_element())
        })
        .collect();
    // The add tile: a bare 36 px plus like an app icon.
    let add_id: ElementId = "set-add".into();
    let (el, i) = interactive(
        add_id.clone(),
        t(cx, "set.add"),
        Some(handler(on_hub(cx, |hub, window, cx| {
            hub.set.mode = SetMode::Picker;
            hub.set.pick.update(cx, |s, cx| {
                s.set_value("", window, cx);
                s.focus(window, cx);
            });
            cx.notify();
        }))),
        window,
        cx,
    );
    let grow = 1.0 + 0.08 * i.hover;
    let add = el
        .flex_none()
        .w(s(ITEM_TILE.width))
        .h(s(ITEM_TILE.height))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius_control())
        .bg(mix(hsla(c.card).opacity(0.0), hsla(c.card), i.hover))
        .child(Glyph::new("plus").size(36.0 * grow).color(mix(hsla(c.text_secondary), hsla(c.text_primary), i.hover)))
        .when(i.ring, |el| el.bg(hsla(c.card_solid)).shadow(vec![theme.ring(c.text_primary)]));
    tiles.push(enter(set.items.len(), ui::measure(&add_id, add, window, cx).into_any_element()));
    let rows = tiles.len().div_ceil(4).max(1);
    let natural_h = rows as f32 * ITEM_TILE.height + (rows - 1) as f32 * ITEM_TILE.gap;
    let grid_h = natural_h.min(176.0);
    let grid = ScrollArea::new("set-grid").w(s(4.0 * ITEM_TILE.width + 3.0 * ITEM_TILE.gap)).h(s(grid_h)).child(
        div().id("set-grid-list").w_full().flex().flex_wrap().gap(s(ITEM_TILE.gap)).role(Role::List).children(tiles),
    );

    grid.into_any_element()
}

/// The app picker: search, the most used apps not in the set yet, and folder / script.
fn picker(hub: &mut Hub, set: &SetView, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let back =
        Button::icon("picker-back", "chevronLeft", t(cx, "picker.back")).on_click(on_hub(cx, |hub, window, cx| {
            hub.set.mode = SetMode::Items;
            window.focus(&hub.root_focus, cx);
            cx.notify();
        }));
    let search = ui::field(&hub.set.pick, t(cx, "picker.search"), 32.0, window, cx).flex_1();
    let bar = div().w_full().flex().gap(s(8.0)).child(back).child(search);
    let query = hub.set.pick.read(cx).value().to_string();
    let candidates: Vec<model::AppView> =
        model::picker_candidates(&hub.model.apps, &set.items, &query).into_iter().cloned().collect();
    let rows: Vec<AnyElement> = if candidates.is_empty() {
        vec![
            div()
                .m(s(12.0))
                .w_full()
                .text_center()
                .text_size(theme.text_size(TextSize::Caption))
                .text_color(hsla(c.text_tertiary))
                .child(t(cx, "picker.empty"))
                .into_any_element(),
        ]
    } else {
        candidates
            .into_iter()
            .map(|app| {
                let id: ElementId = SharedString::from(format!("pick:{}", app.id)).into();
                let (set_id, app_id) = (set.id.clone(), app.id.clone());
                let (el, i) = interactive(
                    id.clone(),
                    app.name.clone(),
                    Some(handler(on_hub(cx, move |hub, _, cx| hub.add_to_set(&set_id, &app_id, cx)))),
                    window,
                    cx,
                );
                let el = el
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(s(10.0))
                    .px(s(8.0))
                    .py(s(4.0))
                    .rounded(theme.radius_control())
                    .text_size(theme.text_size(TextSize::Caption))
                    .bg(hsla(c.card).opacity(i.hover))
                    .child(AppIcon::new(ItemKind::App, app.icon.clone().map(SharedString::from)).size(20.0))
                    .child(ui::ellipsis(app.name.clone()))
                    .child(Glyph::new("plus").size(14.0).color(hsla(c.glyph)))
                    .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), -2.0)));
                ui::measure(&id, el, window, cx).into_any_element()
            })
            .collect()
    };
    let list = ScrollArea::new("picker-list").w_full().h(s(150.0)).child(div().flex().flex_col().children(rows));
    let folder_set = set.id.clone();
    let script_set = set.id.clone();
    let actions = div()
        .flex()
        .gap(s(8.0))
        .child(
            Button::secondary("picker-folder", t(cx, "picker.addFolder"))
                .glyph("folder")
                .on_click(on_hub(cx, move |hub, window, cx| {
                    hub.add_path(PickKind::Folder, Some(folder_set.clone()), window, cx)
                })),
        )
        .child(
            Button::secondary("picker-script", t(cx, "picker.addScript"))
                .glyph("script")
                .on_click(on_hub(cx, move |hub, window, cx| {
                    hub.add_path(PickKind::Script, Some(script_set.clone()), window, cx)
                })),
        );
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(s(10.0))
        .child(bar)
        .child(list)
        .child(actions)
        .into_any_element()
}

fn layout_meta(layout: Option<&ItemLayoutView>, cx: &mut Context<Hub>) -> SharedString {
    let Some(layout) = layout else { return t(cx, "layout.notSaved") };
    let place = match layout.monitor {
        Some(index) => t_with(cx, "layout.monitor", &[("index", &index)]),
        None => t(cx, "layout.monitorMissing"),
    };
    let size = if layout.maximized {
        t(cx, "layout.maximized")
    } else {
        t_with(cx, "layout.size", &[("width", &layout.width), ("height", &layout.height)])
    };
    format!("{place} · {size}").into()
}

/// The layout panel: each item's saved position, Clear position, Save current layout.
fn layout(hub: &mut Hub, set: &SetView, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let back =
        Button::icon("layout-back", "chevronLeft", t(cx, "layout.back")).on_click(on_hub(cx, |hub, window, cx| {
            hub.set.mode = SetMode::Items;
            hub.set.save_note = None;
            window.focus(&hub.root_focus, cx);
            cx.notify();
        }));
    ui::nav(&"layout-back".into(), cx);
    let bar = div().w_full().flex().gap(s(8.0)).child(back).child(
        div()
            .flex_1()
            .self_center()
            .text_size(theme.text_size(TextSize::Control))
            .font_weight(theme.semibold())
            .child(t(cx, "layout.title")),
    );
    let rows: Vec<AnyElement> = set
        .items
        .iter()
        .map(|item| {
            let saved = set.layout.iter().find(|l| l.item_id == item.id);
            let meta = layout_meta(saved, cx);
            let clear = saved.map(|_| {
                let id: ElementId = SharedString::from(format!("layout-clear:{}", item.id)).into();
                let (set_id, item_id) = (set.id.clone(), item.id.clone());
                let (el, i) = interactive(
                    id.clone(),
                    t(cx, "layout.clear"),
                    Some(handler(on_hub(cx, move |_, _, cx| {
                        edit(cx, |c| c.clear_layout(&set_id, Some(&item_id)));
                    }))),
                    window,
                    cx,
                );
                let el = el
                    .flex_none()
                    .size(s(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius_control())
                    .bg(hsla(c.card).opacity(i.hover))
                    .child(Glyph::new("close").size(12.0).color(mix(
                        hsla(c.text_secondary),
                        hsla(c.text_primary),
                        i.hover,
                    )))
                    .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)));
                ui::measure(&id, el, window, cx)
            });
            div()
                .flex_none()
                .min_h(s(32.0))
                .flex()
                .items_center()
                .gap(s(10.0))
                .px(s(8.0))
                .py(s(4.0))
                .text_size(theme.text_size(TextSize::Caption))
                .child(AppIcon::new(kind(item.kind), item.icon.clone().map(SharedString::from)).size(20.0))
                .child(ui::ellipsis(item.name.clone()))
                .child(
                    div()
                        .flex_none()
                        .text_color(hsla(if saved.is_some() { c.text_secondary } else { c.text_tertiary }))
                        .child(meta),
                )
                .children(clear)
                .into_any_element()
        })
        .collect();
    let list = ScrollArea::new("layout-list").w_full().h(s(150.0)).child(div().flex().flex_col().children(rows));
    let note = hub.set.save_note.clone().unwrap_or_else(|| t(cx, "layout.hint"));
    let hint = div()
        .max_w_full()
        .text_center()
        .text_size(theme.text_size(TextSize::Caption))
        .text_color(hsla(c.text_secondary))
        .id("layout-hint")
        .role(Role::Status)
        .child(note);
    let set_id = set.id.clone();
    let save = Button::primary("layout-save", t(cx, "layout.save"))
        .glyph("layout")
        .disabled(set.items.is_empty())
        .on_click(on_hub(cx, move |hub, _, cx| hub.save_layout(&set_id, cx)));
    ui::nav(&"layout-save".into(), cx);
    div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(s(10.0))
        .child(bar)
        .child(list)
        .child(hint)
        .child(div().flex().gap(s(8.0)).child(save))
        .into_any_element()
}

pub fn deletion(hub: &Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let open = hub.set.deleting.is_some();
    let last_state = window.use_keyed_state("set-delete-shown", cx, |_, _| None::<(String, String)>);
    if let Some(id) = &hub.set.deleting
        && let Some(set) = hub.model.sets.iter().find(|s| &s.id == id)
    {
        last_state.update(cx, |last, _| *last = Some((set.id.clone(), set.name.clone())));
    }
    let dialog_active = presence(&"set-delete".into(), open, window, cx).is_some();
    if !open && !dialog_active {
        last_state.update(cx, |last, _| *last = None);
    }
    if (open || dialog_active)
        && let Some((_, name)) = last_state.read(cx).clone()
    {
        let cancel = |hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>| {
            hub.set.deleting = None;
            window.focus(&hub.root_focus, cx);
            cx.notify();
        };
        out.push(
            Dialog::new("set-delete", open, t(cx, "menu.deleteSet"), on_hub(cx, cancel))
                .description(t_with(cx, "set.confirm", &[("name", &name)]))
                .actions([
                    Button::secondary("set-delete-cancel", t(cx, "set.cancel"))
                        .wide()
                        .on_click(on_hub(cx, cancel))
                        .into_any_element(),
                    Button::destructive("set-delete-confirm", t(cx, "menu.deleteSet"))
                        .wide()
                        .on_click(on_hub(cx, |hub, window, cx| {
                            if let Some(id) = hub.set.deleting.take() {
                                hub.set.deleted = edit(cx, |c| c.take_set(&id));
                                hub.close_set(window, cx);
                            }
                        }))
                        .into_any_element(),
                ])
                .into_any_element(),
        );
    }
    let covered = hub.set.open.is_some()
        || hub.settings.open
        || hub.menu.as_ref().is_some_and(|m| m.open)
        || hub.settings.quick.open;
    let name = hub.set.deleted.as_ref().filter(|_| !covered && !open).map(|deleted| deleted.set.name.clone());
    let bar = swap("set-deleted", name.is_some(), name, window, cx);
    let Some(name) = bar.value else { return out };
    let theme = Theme::of(cx);
    let s = |v| theme.px(v);
    let c = &theme.tokens().colors;
    out.push(
        div()
            .absolute()
            .bottom(s(footer_overlay_bottom(1.0) - 8.0 * (1.0 - bar.opacity)))
            .opacity(bar.opacity)
            .left(s(16.))
            .w(s(394.))
            .p(s(8.))
            .flex()
            .items_center()
            .gap(s(8.))
            .rounded(theme.radius_control())
            .bg(theme.gradient(&theme.tokens().gradients.popup))
            .shadow(vec![theme.ring(c.stroke_strong)])
            .occlude()
            .child(div().flex_1().min_w_0().truncate().child(t_with(cx, "set.deleted", &[("name", &name)])))
            .child(Button::secondary("set-undo", t(cx, "set.undo")).on_click(on_hub(cx, |hub, _, cx| {
                if let Some(deleted) = hub.set.deleted.take() {
                    edit(cx, |c| c.restore_set(deleted));
                    cx.notify();
                }
            })))
            .child(Button::icon("set-dismiss", "close", t(cx, "set.dismiss")).on_click(on_hub(cx, |hub, _, cx| {
                hub.set.deleted = None;
                cx.notify();
            })))
            .into_any_element(),
    );
    out
}
