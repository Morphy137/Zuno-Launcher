//! The widgets panel (`WidgetsPanel.svelte` and `widgets/*`): a header with the add-widget
//! picker and the fold chevron, then the widget cards (Media, Running sets, Subscriptions) or,
//! folded, a rail of round live icons. Cards and rail icons reorder by dragging (5 px threshold,
//! accent drop slot, spring reflow, saved on drop); Alt+Up / Alt+Down move the focused one.

use std::rc::Rc;

use zuno_core::{
    hub::WidgetView,
    tokens::{DurationToken, EasingToken},
    widgets::{WidgetKind, WidgetSize, zuno_actions::Command},
};
use zuno_shell::gpui::{
    AnyElement, App, Context, ElementId, FocusHandle, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    deferred, div, point, prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    Theme,
    actions::ShowContextMenu,
    components::{Badge, Glyph, ScrollArea, Tooltip, WidgetCard},
    i18n::{t, t_with},
    motion::{Transition, animate, child_id},
    style::{Numeric as _, bounds_state, focus_ring, measured, mix, presence},
    theme::{TextSize, hsla},
};

use crate::widgets::{
    self,
    kinds::media,
    kinds::{open_apps, running_sets, subscriptions, zuno_actions},
};

use super::{
    Hub, MenuSpec, edit,
    home::on_hub,
    sort::{Drag, list_slot},
    ui::{self, handler, interactive},
};

/// Side of every rail tile, logical px: 48 × 48 as designed, whether the widget draws its own live
/// icon or sits on the round card.
const RAIL_TILE: f32 = zuno_core::tokens::sizes::RAIL_TILE;

/// Height of the title bar above the panel, and the picker's top inside the panel, logical px.
const TITLE_BAR: f32 = 34.0;
const PICKER_TOP: f32 = 50.0;

/// Space the cards leave at the right of the scroll area for its scrollbar, logical px. It is taken
/// from the panel's right margin, so the cards keep their place.
const CARD_GUTTER: f32 = 14.0;

pub fn kind_key(kind: WidgetKind) -> String {
    widgets::spec(kind).key.to_string()
}

fn label_key(kind: WidgetKind) -> &'static str {
    widgets::spec(kind).label
}

fn slot_id(kind: WidgetKind) -> ElementId {
    SharedString::from(format!("wslot:{}", kind_key(kind))).into()
}

/// A focus scope around one widget (card or rail icon), for Alt+Up / Alt+Down.
pub fn widget_focus(kind: WidgetKind, window: &mut Window, cx: &mut App) -> FocusHandle {
    ui::focus(&widget_focus_id(kind), window, cx)
}

pub fn widget_focus_id(kind: WidgetKind) -> ElementId {
    SharedString::from(format!("wfocus:{}", kind_key(kind))).into()
}

pub fn render(hub: &mut Hub, collapsed: bool, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);

    // ---- Header -------------------------------------------------------------------------------
    let toggle_id: ElementId = "widgets-toggle".into();
    let (el, i) = interactive(
        toggle_id.clone(),
        t(cx, if collapsed { "widgets.expand" } else { "widgets.collapse" }),
        Some(handler(on_hub(cx, move |hub, window, cx| hub.set_widgets_collapsed(!collapsed, window, cx)))),
        window,
        cx,
    );
    let turn = animate(child_id(&toggle_id, "turn"), f32::from(u8::from(collapsed)), Transition::enter(cx), window, cx);
    let toggle = el
        .flex_none()
        .ml_auto()
        .size(s(32.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius_control())
        .bg(hsla(c.subtle_hover).opacity(i.hover))
        // Expanded: < folds left. Collapsed: turned to > to expand.
        .child(
            Glyph::new("chevronLeft")
                .size(14.0 * (1.0 + 0.08 * i.hover))
                .color(hsla(c.text_secondary))
                .rotated(180.0 * turn),
        )
        .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
    let toggle = ui::measure(&toggle_id, toggle, window, cx);
    let header = div()
        .flex_none()
        .h(s(34.0))
        .when(collapsed, |el| el.px(s(23.0)))
        .flex()
        .items_center()
        .gap(s(8.0))
        .when(!collapsed, |el| {
            let add = ui::square(
                "widgets-add",
                "plus",
                t(cx, "widgets.add"),
                32.0,
                hub.picker_open,
                handler(on_hub(cx, |hub, _, cx| {
                    hub.picker_open = !hub.picker_open;
                    cx.notify();
                })),
                window,
                cx,
            );
            el.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(theme.text_size(TextSize::Body))
                    .font_weight(theme.semibold())
                    .child(t(cx, "widgets.title")),
            )
            .child(add)
        })
        .child(toggle);

    let list = if collapsed { rail(hub, window, cx) } else { cards(hub, window, cx) };
    let picker = (!collapsed).then(|| picker(hub, window, cx)).flatten();
    div()
        .id("widgets-panel")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .gap(s(12.0))
        .pt(s(12.0))
        .pb(s(16.0))
        .pl(s(if collapsed { 0.0 } else { 18.0 }))
        // Expanded, the scroll area runs on into the right margin so its bar has a gutter of its own.
        // Collapsed, the scroll area spans the full 80 px rail so 48 px tiles stay centered without clipping.
        .pr(s(if collapsed { 0.0 } else { 23.0 - CARD_GUTTER }))
        .role(Role::Complementary)
        .aria_label(t(cx, "widgets.title"))
        // Live numbers in every card and tile keep their width while they tick.
        .numeric()
        .child(header)
        .when(!collapsed && !hub.widgets.is_empty(), |el| {
            el.child(
                div()
                    .flex_none()
                    .pr(s(CARD_GUTTER))
                    .text_size(theme.text_size(TextSize::Caption))
                    .line_height(s(16.0))
                    .text_color(hsla(c.text_secondary))
                    .child(t(cx, "widgets.panelHint")),
            )
        })
        .child(list)
        .children(picker)
        .into_any_element()
}

/// Order to show: the provisional one while dragging.
fn shown(hub: &Hub) -> Vec<WidgetView> {
    match hub.widget_drag.as_ref().filter(|d| d.active) {
        Some(drag) => drag
            .order
            .iter()
            .filter_map(|key| hub.widgets.iter().find(|w| &kind_key(w.kind()) == key).cloned())
            .collect(),
        None => hub.widgets.iter().filter(|w| widgets::available(w.kind())).cloned().collect(),
    }
}

/// Slot offsets (FLIP) and the lifted entry's position, for the panel and the rail.
fn layout_slots(hub: &mut Hub, items: &[WidgetView], window: &mut Window, cx: &mut Context<Hub>) -> Vec<Point<Pixels>> {
    let keys: Vec<(String, (f32, f32))> = items
        .iter()
        .map(|w| {
            let y = bounds_state(&slot_id(w.kind()), window, cx).read(cx).map_or(0.0, |b| f32::from(b.origin.y));
            (kind_key(w.kind()), (0.0, y))
        })
        .collect();
    let hold = hub.widget_drag.as_ref().filter(|d| d.active).map(|d| d.key.clone());
    let spring = Transition::token(cx, DurationToken::Normal, EasingToken::Spring);
    let (offsets, running) = hub.widget_flip.offsets(&keys, hold.as_deref(), spring);
    if running {
        window.request_animation_frame();
    }
    keys.iter().map(|(k, _)| offsets.get(k).copied().unwrap_or(point(px(0.), px(0.)))).collect()
}

fn start_drag(
    kind: WidgetKind,
    index: usize,
    cx: &Context<Hub>,
) -> impl Fn(&zuno_shell::gpui::MouseDownEvent, &mut Window, &mut App) + use<> {
    let view = cx.entity().downgrade();
    move |e, _, cx| {
        let origin = ui::anchor(&slot_id(kind), cx).map_or(e.position, |b| b.origin);
        let _ = view.update(cx, |hub, _| {
            let order = hub.widgets.iter().map(|w| kind_key(w.kind())).collect();
            hub.widget_drag = Some(Drag::new(kind_key(kind), index, e.position, e.position - origin, order));
        });
    }
}

/// The lifted entry's top while dragging, relative to the list.
fn lifted_top(hub: &Hub, window: &mut Window, cx: &mut App) -> Option<(String, Pixels)> {
    // Outside the hub the card stays in its slot; its ghost follows the pointer on the desktop.
    let drag = hub.widget_drag.as_ref().filter(|d| d.active && !hub.widget_out)?;
    let list = (*bounds_state(&"widgets-list".into(), window, cx).read(cx))?;
    Some((drag.key.clone(), drag.pointer.y - drag.grab.y - list.origin.y))
}

fn cards(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let items = shown(hub);
    if items.is_empty() {
        return div().flex_1().into_any_element();
    }
    let offsets = layout_slots(hub, &items, window, cx);
    let lifted = lifted_top(hub, window, cx);
    let mut slots: Vec<AnyElement> = Vec::new();
    let mut top_layer: Option<AnyElement> = None;
    for (index, widget) in items.iter().enumerate() {
        let kind = widget.kind();
        let card = panel_card(hub, widget, window, cx);
        let is_lifted = lifted.as_ref().is_some_and(|(k, _)| *k == kind_key(kind));
        let slot_bounds = ui::bounds(&slot_id(kind), window, cx);
        let height = slot_bounds.read(cx).map(|b| b.size.height);
        if is_lifted {
            // The slot stays in the list as the accent drop indicator.
            slots.push(
                measured(
                    div()
                        .w_full()
                        .min_w_0()
                        .h(height.unwrap_or(s(80.0)))
                        .rounded(s(theme.card_radius()))
                        .bg(hsla(c.accent_glow))
                        .shadow(vec![theme.ring(c.accent)])
                        .opacity(0.7),
                    &slot_bounds,
                )
                .w_full()
                .min_w_0()
                .into_any_element(),
            );
            let top = lifted.as_ref().map(|(_, y)| *y).unwrap_or_default();
            let elevation = zuno_core::tokens::sizes::Elevation::LIFTED;
            let mut shadows = theme.popup_shadows(elevation.y, elevation.blur, c.shadow_popup);
            shadows.truncate(1);
            top_layer = Some(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(top)
                    .w_full()
                    .min_w_0()
                    .rounded(s(theme.card_radius()))
                    // Card tints are see-through: the lifted card covers what it passes over.
                    .bg(hsla(c.card_solid))
                    .shadow(shadows)
                    .child(card)
                    .into_any_element(),
            );
            continue;
        }
        let focus = widget_focus(kind, window, cx);
        let slot_menu = cx.entity().downgrade();
        slots.push(
            measured(
                div()
                    .w_full()
                    .min_w_0()
                    .relative()
                    .top(offsets[index].y)
                    .track_focus(&focus)
                    .id(SharedString::from(format!("widget-slot:{}", kind_key(kind))))
                    .role(Role::ListItem)
                    .on_mouse_down(MouseButton::Left, start_drag(kind, index, cx))
                    .on_mouse_down(MouseButton::Right, move |e, _, cx| {
                        cx.stop_propagation();
                        let _ = slot_menu.update(cx, |hub, cx| {
                            hub.open_menu(e.position, MenuSpec::Widget { kind, target: None }, cx)
                        });
                    })
                    .child(card),
                &slot_bounds,
            )
            .w_full()
            .min_w_0()
            .into_any_element(),
        );
    }
    let list = measured(
        div()
            .w_full()
            .min_w_0()
            .relative()
            .flex()
            .flex_col()
            .gap(s(10.0))
            .id("widget-list")
            .role(Role::List)
            .children(slots)
            .children(top_layer),
        &ui::bounds(&"widgets-list".into(), window, cx),
    )
    .w_full()
    .min_w_0();
    ScrollArea::new("widgets-scroll")
        .flex_1()
        .min_h_0()
        .child(div().w_full().min_w_0().pb(s(16.0)).pr(s(CARD_GUTTER)).child(list))
        .into_any_element()
}

/// The hub's widget bodies act in place.
fn actions(cx: &Context<Hub>) -> widgets::Actions {
    let sets = cx.entity().downgrade();
    widgets::Actions {
        open_set: Rc::new(move |set_id, window, cx| {
            let _ = sets.update(cx, |hub, cx| hub.open_set(&set_id, None, false, window, cx));
        }),
    }
}

fn panel_card(hub: &mut Hub, widget: &WidgetView, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let kind = widget.kind();
    let compact = crate::state::Store::of(cx).config.widget_surfaces(kind).compact;
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |n| theme.px(n);
    let title = t(cx, label_key(kind));
    let action = t_with(cx, if compact { "widgets.expandOne" } else { "widgets.compactOne" }, &[("name", &title)]);
    let id: ElementId = SharedString::from(format!("widget-toggle:{}", kind_key(kind))).into();
    let (button, i) = interactive(
        id.clone(),
        action.clone(),
        Some(handler(move |_, cx| {
            edit(cx, |config| config.toggle_widget_compact(kind));
        })),
        window,
        cx,
    );
    let button = button
        .flex_none()
        .size(s(32.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius_control())
        .bg(hsla(c.subtle_hover).opacity(i.hover))
        .cursor_pointer()
        .tooltip(Tooltip::text(action))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            Glyph::new("chevronDown")
                .size(if i.pressed { 15.0 } else { 16.0 })
                .rotated(if compact { 0.0 } else { 180.0 })
                .color(hsla(c.glyph)),
        )
        .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
    let mut text = div().flex_1().min_w_0().child(
        div()
            .truncate()
            .text_size(theme.text_size(TextSize::Body))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_primary))
            .child(title),
    );
    if compact {
        let summary = match widget {
            #[cfg(feature = "game-reminders")]
            WidgetView::GameReminders { data } => crate::widgets::kinds::game_reminders::rail::content(data, 1.0, cx).1,
            _ => rail_hint(hub, widget, cx),
        };
        text = text.child(
            div()
                .truncate()
                .text_size(theme.text_size(TextSize::Caption))
                .text_color(hsla(c.text_secondary))
                .child(summary.replace('\n', " · ")),
        );
    }
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(s(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(4.0))
                .pl(s(4.0))
                .child(text)
                .child(ui::measure(&id, button, window, cx).flex_none()),
        )
        .when(!compact, |el| el.child(card(hub, widget, window, cx)))
        .into_any_element()
}

fn card(hub: &mut Hub, widget: &WidgetView, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let kind = widget.kind();
    let view = cx.entity().downgrade();
    let on_menu: widgets::TargetMenuAction = Rc::new(move |at, target, _, cx| {
        let _ = view.update(cx, |hub, cx| hub.open_menu(at, MenuSpec::Widget { kind, target }, cx));
    });
    // Draws its own card: no shared title row, no menu button; right-click opens the menu.
    if let WidgetView::ZunoActions(view) = widget {
        let press = cx.entity().downgrade();
        return zuno_actions::card(
            "panel-actions",
            view,
            WidgetSize::Medium,
            false,
            Rc::new(move |id, _, cx| {
                // The click that ends a card drag is not a key press.
                let dragged = press.update(cx, |hub, _| std::mem::take(&mut hub.swallow_click)).unwrap_or(false);
                if !dragged {
                    zuno_actions::send(Command::Run(id), cx);
                }
            }),
            on_menu,
            window,
            cx,
        );
    }
    let label = t(cx, label_key(kind));
    if let Some(card) = widgets::own_card(widget, widgets::CardPlace::Panel, on_menu.clone(), window, cx) {
        return card;
    }
    let actions = actions(cx);
    let host = widgets::Host::Panel(hub.surface.raw_handle());
    let live = widgets::Live { media: hub.media.as_ref(), art: &mut hub.art, host, actions: &actions, on_menu: &on_menu };
    let size = WidgetSize::Medium;
    let body = widgets::body(widget, size, live, window, cx);
    let mut card = WidgetCard::new(SharedString::from(format!("wcard:{}", kind_key(kind))), label)
        .size(size)
        .on_menu(move |at, window, cx| on_menu(at, None, window, cx));
    card = widgets::dress(card, kind, Theme::of(cx).card_radius());
    for child in body {
        card = card.child(child);
    }
    card.into_any_element()
}

/// One-line live hint of a widget in the rail (its tooltip).
fn rail_hint(hub: &Hub, widget: &WidgetView, cx: &App) -> SharedString {
    match widget {
        WidgetView::Media => match &hub.media {
            Some(m) => [m.title.as_str(), m.artist.as_str()]
                .iter()
                .filter(|s| !s.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" — ")
                .into(),
            None => t(cx, "widgets.media.idle"),
        },
        WidgetView::RunningSets { sets } if sets.is_empty() => t(cx, "widgets.running.none"),
        WidgetView::RunningSets { sets } => sets
            .iter()
            .map(|s| {
                format!(
                    "{} · {}",
                    t_with(cx, "widgets.running.name", &[("name", &s.name)]),
                    t_with(cx, "widgets.running.detail", &[("open", &s.open), ("total", &s.total)])
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
            .into(),
        WidgetView::Subscriptions { data } => match data.next() {
            Some(next) => format!("{} · {}", next.name, subscriptions::renewal(next.days, cx)).into(),
            None => t(cx, "widgets.subscriptions.none"),
        },
        #[cfg(feature = "agent-usage")]
        WidgetView::AgentUsage { .. } => crate::widgets::kinds::agent_usage::hint(cx),
        #[cfg(not(feature = "agent-usage"))]
        WidgetView::AgentUsage { .. } => SharedString::default(),
        #[cfg(feature = "agents")]
        WidgetView::Agents { .. } => crate::widgets::kinds::agents::hint(cx),
        #[cfg(not(feature = "agents"))]
        WidgetView::Agents { .. } => SharedString::default(),
        #[cfg(feature = "service-status")]
        WidgetView::ServiceStatus { .. } => crate::widgets::kinds::service_status::hint(cx),
        #[cfg(not(feature = "service-status"))]
        WidgetView::ServiceStatus { .. } => SharedString::default(),
        #[cfg(feature = "github")]
        WidgetView::Github { .. } => crate::widgets::kinds::github::hint(cx),
        #[cfg(not(feature = "github"))]
        WidgetView::Github { .. } => SharedString::default(),
        WidgetView::OpenApps => open_apps::rail_hint(cx),
        #[cfg(feature = "focus")]
        WidgetView::Focus => crate::widgets::kinds::focus::hint(&crate::widgets::kinds::focus::snapshot(cx), cx),
        #[cfg(not(feature = "focus"))]
        WidgetView::Focus => SharedString::default(),
        // The rail builds this one's hint with its icon.
        WidgetView::GameReminders { .. } => SharedString::default(),
        WidgetView::ZunoActions(view) => zuno_actions::status(&view.state, Some(false), cx),
        #[cfg(feature = "discord")]
        WidgetView::Discord { .. } => crate::widgets::kinds::discord::hint(cx),
        #[cfg(not(feature = "discord"))]
        WidgetView::Discord { .. } => SharedString::default(),
    }
}

fn rail(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let items = shown(hub);
    let offsets = layout_slots(hub, &items, window, cx);
    let lifted = lifted_top(hub, window, cx);
    let badge = |count: usize| div().absolute().right(theme.px(-6.0)).bottom(theme.px(-4.0)).child(Badge::count(count));
    let mut slots: Vec<AnyElement> = Vec::new();
    let mut top_layer: Option<AnyElement> = None;
    for (index, widget) in items.iter().enumerate() {
        let kind = widget.kind();
        let id: ElementId = SharedString::from(format!("rail:{}", kind_key(kind))).into();
        #[cfg_attr(not(feature = "game-reminders"), allow(unused_mut))]
        let mut hint = rail_hint(hub, widget, cx);
        // A live ring as designed: 48 px and its own surface instead of the round card.
        #[cfg(feature = "game-reminders")]
        let mut ring = match widget {
            WidgetView::GameReminders { data } => {
                let (content, text) = crate::widgets::kinds::game_reminders::rail::content(data, 1.0, cx);
                hint = text;
                Some(content)
            }
            _ => None,
        };
        #[cfg(not(feature = "game-reminders"))]
        let mut ring: Option<Vec<AnyElement>> = None;
        let label: SharedString = format!("{}: {}", t(cx, label_key(kind)), hint).into();
        let tooltip: SharedString = format!("{}\n{}", t(cx, label_key(kind)), hint).into();
        let (el, i) = interactive(
            id.clone(),
            label,
            Some(handler(on_hub(cx, |hub, window, cx| hub.set_widgets_collapsed(false, window, cx)))),
            window,
            cx,
        );
        let mut live_icon = false;
        let content: Vec<AnyElement> = match widget {
            // The live cover (or, with nothing playing, an empty ring) replaces the round button.
            WidgetView::Media => {
                let hwnd = hub.surface.raw_handle();
                live_icon = true;
                vec![media::rail(hub.media.as_ref(), hwnd, &mut hub.art, window, cx)]
            }
            WidgetView::RunningSets { sets } => {
                let mut parts = vec![running_sets::dot(!sets.is_empty(), 10.0, cx)];
                if sets.len() > 1 {
                    parts.push(badge(sets.len()).into_any_element());
                }
                parts
            }
            // The ring is laid out at the tile's own size, so it does not grow with the hover.
            WidgetView::Subscriptions { data } => {
                live_icon = true;
                let (parts, _) = subscriptions::rail::content(data, 1.0, cx);
                vec![
                    div()
                        .relative()
                        .flex_none()
                        .size(theme.px(RAIL_TILE))
                        .flex()
                        .items_center()
                        .justify_center()
                        .children(parts)
                        .into_any_element(),
                ]
            }
            #[cfg(feature = "agent-usage")]
            WidgetView::AgentUsage { settings } => {
                vec![crate::widgets::kinds::agent_usage::rail(settings.rail, cx)]
            }
            #[cfg(not(feature = "agent-usage"))]
            WidgetView::AgentUsage { .. } => Vec::new(),
            #[cfg(feature = "agents")]
            WidgetView::Agents { .. } => {
                live_icon = true;
                vec![crate::widgets::kinds::agents::rail(cx)]
            }
            #[cfg(not(feature = "agents"))]
            WidgetView::Agents { .. } => Vec::new(),
            WidgetView::OpenApps => {
                live_icon = true;
                open_apps::rail(cx)
            }
            #[cfg(feature = "service-status")]
            WidgetView::ServiceStatus { .. } => {
                live_icon = true;
                crate::widgets::kinds::service_status::rail(cx)
            }
            #[cfg(not(feature = "service-status"))]
            WidgetView::ServiceStatus { .. } => Vec::new(),
            #[cfg(feature = "github")]
            WidgetView::Github { .. } => {
                live_icon = true;
                crate::widgets::kinds::github::rail(cx)
            }
            #[cfg(not(feature = "github"))]
            WidgetView::Github { .. } => Vec::new(),
            #[cfg(feature = "focus")]
            WidgetView::Focus => {
                use crate::widgets::kinds::focus;
                live_icon = true;
                vec![focus::rail_icon(&focus::snapshot(cx), &theme).into_any_element()]
            }
            #[cfg(not(feature = "focus"))]
            WidgetView::Focus => Vec::new(),
            WidgetView::GameReminders { .. } => match ring.take() {
                // The ring is laid out at the tile's own size, so it does not grow with the hover.
                Some(parts) => {
                    live_icon = true;
                    let side = theme.px(RAIL_TILE);
                    vec![
                        div()
                            .relative()
                            .flex_none()
                            .size(side)
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(parts)
                            .into_any_element(),
                    ]
                }
                None => Vec::new(),
            },
            WidgetView::ZunoActions(view) => {
                vec![zuno_actions::rail(view, &theme)]
            }
            #[cfg(feature = "discord")]
            WidgetView::Discord { .. } => {
                live_icon = true;
                vec![crate::widgets::kinds::discord::rail(cx)]
            }
            #[cfg(not(feature = "discord"))]
            WidgetView::Discord { .. } => Vec::new(),
        };
        let is_lifted = lifted.as_ref().is_some_and(|(k, _)| *k == kind_key(kind));
        let grow = animate(
            child_id(&id, "grow"),
            if is_lifted {
                1.12
            } else if i.pressed {
                0.92
            } else {
                1.0 + 0.1 * i.hover
            },
            Transition::enter(cx),
            window,
            cx,
        );
        let slot = RAIL_TILE;
        let size = slot * grow;
        let mut shadows = Vec::new();
        if !live_icon {
            shadows.push(theme.ring(c.card_stroke));
            shadows.extend(theme.shadows(&theme.tokens().shadows.card));
        }
        let icon_menu = cx.entity().downgrade();
        let icon_key_menu = cx.entity().downgrade();
        let key_id = id.clone();
        let icon = el
            .flex_none()
            .size(s(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .when(!live_icon, |el| el.bg(theme.gradient(&theme.tokens().gradients.card)))
            .when(is_lifted && !live_icon, |el| el.bg(hsla(c.card_solid)))
            .shadow(shadows)
            .tooltip(Tooltip::text(tooltip))
            .on_mouse_down(MouseButton::Right, move |e, _, cx| {
                cx.stop_propagation();
                let _ = icon_menu.update(cx, |hub, cx| {
                    hub.open_menu(e.position, MenuSpec::Widget { kind, target: None }, cx)
                });
            })
            .on_action(move |_: &ShowContextMenu, window, cx| {
                let at =
                    ui::anchor_bounds(&key_id, window, cx).map_or_else(|| window.mouse_position(), |b| b.bottom_left());
                let _ = icon_key_menu.update(cx, |hub, cx| {
                    hub.open_menu(at, MenuSpec::Widget { kind, target: None }, cx)
                });
            })
            .children(content)
            .when(i.ring, |el| el.child(focus_ring(&theme, s(size / 2.0), 1.0)));
        let icon = ui::measure(&id, icon, window, cx);
        let slot_bounds = ui::bounds(&slot_id(kind), window, cx);
        if is_lifted {
            slots.push(
                measured(
                    div()
                        .size(s(slot))
                        .rounded_full()
                        .bg(hsla(c.accent_glow))
                        .shadow(vec![theme.ring(c.accent)])
                        .opacity(0.7),
                    &slot_bounds,
                )
                .into_any_element(),
            );
            let top = lifted.as_ref().map(|(_, y)| *y).unwrap_or_default();
            top_layer = Some(
                div().absolute().top(top).left_0().right_0().flex().justify_center().child(icon).into_any_element(),
            );
            continue;
        }
        let focus = widget_focus(kind, window, cx);
        let menu_view = cx.entity().downgrade();
        slots.push(
            measured(
                div()
                    .relative()
                    .top(offsets[index].y)
                    .size(s(slot))
                    .flex()
                    .items_center()
                    .justify_center()
                    .track_focus(&focus)
                    .id(SharedString::from(format!("rail-slot:{}", kind_key(kind))))
                    .role(Role::ListItem)
                    .on_mouse_down(MouseButton::Left, start_drag(kind, index, cx))
                    .on_mouse_down(MouseButton::Right, move |e, _, cx| {
                        cx.stop_propagation();
                        let _ = menu_view.update(cx, |hub, cx| {
                            hub.open_menu(e.position, MenuSpec::Widget { kind, target: None }, cx)
                        });
                    })
                    .child(icon),
                &slot_bounds,
            )
            .into_any_element(),
        );
    }
    let list = measured(
        div()
            .w_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .gap(s(12.0))
            .id("rail-list")
            .role(Role::List)
            .aria_label(t(cx, "widgets.title"))
            .children(slots)
            .children(top_layer),
        &ui::bounds(&"widgets-list".into(), window, cx),
    )
    .w_full();
    ScrollArea::new("rail-scroll")
        .flex_1()
        .min_h_0()
        .child(div().w_full().pt(s(4.0)).pb(s(16.0)).child(list))
        .into_any_element()
}

/// The add-widget picker: a flyout under the + button toggling widgets in the hub panel.
fn picker(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let id: ElementId = "widgets-picker".into();
    let t_open = presence(&id, hub.picker_open, window, cx)?;
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let config = crate::state::Store::of(cx).config.clone();
    let heading = div()
        .flex_none()
        .px(s(8.0))
        .pt(s(4.0))
        .pb(s(6.0))
        .text_size(theme.text_size(TextSize::Small))
        .font_weight(theme.semibold())
        .text_color(hsla(c.text_secondary))
        .child(t(cx, "widgets.add"));
    let mut rows: Vec<AnyElement> = Vec::new();
    for kind in WidgetKind::ALL.into_iter().filter(|k| widgets::available(*k)) {
        let glyph = widgets::spec(kind).glyph;
        let in_panel = config.widget_in_panel(kind);
        let in_dock = config.widget_in_dock(kind);
        let on_desktop = config.widget_on_desktop(kind);
        let has_entry = config.widget_entry(kind);
        let row_id: ElementId = SharedString::from(format!("pick-widget:{}", kind_key(kind))).into();
        let run = Some(handler(on_hub(cx, move |_, _, cx| {
            edit(cx, |c| c.set_widget_panel(kind, !in_panel));
        })));
        let aria = SharedString::from(format!(
            "{}: {}",
            t(cx, label_key(kind)),
            t(cx, if in_panel { "widgets.menu.removeFromPanel" } else { "widgets.menu.showInPanel" })
        ));
        let (el, i) = interactive(row_id.clone(), aria, run, window, cx);
        let base = t(cx, &format!("{}.desc", label_key(kind)));
        let tag = match (in_dock, on_desktop) {
            (true, true) => Some(format!("{}, {}", t(cx, "widgets.surface.dock"), t(cx, "widgets.surface.desktop"))),
            (true, false) => Some(t(cx, "widgets.surface.dock").to_string()),
            (false, true) => Some(t(cx, "widgets.surface.desktop").to_string()),
            (false, false) if !in_panel && has_entry => Some(t(cx, "widgets.picker.saved").to_string()),
            (false, false) => None,
        };
        let subtitle = match tag {
            Some(tag) => t_with(cx, "widgets.picker.withTag", &[("desc", &base), ("tag", &tag)]),
            None => base,
        };
        let trailing = if in_panel {
            Glyph::new("check").size(14.0).color(hsla(c.accent_glyph))
        } else {
            Glyph::new("plus").size(14.0).color(mix(hsla(c.text_tertiary), hsla(c.text_primary), i.hover))
        };
        let main = el
            .w_full()
            .min_w_0()
            .flex()
            .items_center()
            .gap(s(10.0))
            .p(s(8.0))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .child(
                div()
                    .flex_none()
                    .size(s(32.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius_control())
                    .bg(hsla(c.card))
                    .shadow(vec![theme.ring(c.stroke)])
                    .child(Glyph::new(glyph).size(18.0).on(in_panel).color(hsla(c.glyph))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(s(1.0))
                    .child(
                        div()
                            .text_size(theme.text_size(TextSize::Caption))
                            .font_weight(theme.semibold())
                            .child(t(cx, label_key(kind))),
                    )
                    .child(
                        div()
                            .text_size(theme.text_size(TextSize::Small))
                            .text_color(hsla(c.text_secondary))
                            .child(subtitle),
                    ),
            )
            .child(trailing)
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
        rows.push(ui::measure(&row_id, main, window, cx).w_full().min_w_0().into_any_element());
    }
    let mut shadows = vec![theme.ring(c.window_stroke)];
    shadows.push(theme.shadow(&zuno_core::tokens::Shadow::inset(0.0, 1.0, 0.0, c.highlight)));
    shadows.extend(theme.popup_shadows(4.0, 14.0, c.shadow_popup));
    let view = cx.entity().downgrade();
    let open = hub.picker_open;
    let panel = div()
        .id(id)
        .when(open, |el| el.occlude())
        .role(Role::Dialog)
        .aria_label(t(cx, "widgets.add"))
        .absolute()
        .top(s(PICKER_TOP - 8.0 * (1.0 - t_open)))
        .right(s(14.0))
        .w(s(268.0))
        .flex()
        .flex_col()
        .gap(s(2.0))
        .py(s(8.0))
        .pl(s(8.0))
        .pr(s(4.0))
        // Taller than the window leaves room for: the list scrolls under its heading.
        .max_h((window.viewport_size().height - s(TITLE_BAR + PICKER_TOP + 12.0)).max(s(120.0)))
        .opacity((t_open * 1.6).min(1.0))
        .rounded(theme.radius_window())
        .bg(theme.gradient(&theme.tokens().gradients.popup))
        .shadow(shadows)
        .child(heading)
        .child(
            ScrollArea::new("widgets-picker-scroll")
                .flex_1()
                .min_h_0()
                .child(div().w_full().pr(s(CARD_GUTTER)).flex().flex_col().gap(s(2.0)).children(rows)),
        )
        .when(open, |el| {
            el.on_mouse_down_out(move |_, window, cx| {
                // A press on the + button is left to the button, which toggles.
                if ui::pressed_on(&"widgets-add".into(), window, cx) {
                    return;
                }
                let _ = view.update(cx, |hub, cx| {
                    hub.picker_open = false;
                    cx.notify();
                });
            })
        });
    Some(deferred(panel).with_priority(2).into_any_element())
}

/// Live drag over the panel or rail: the slot under the dragged entry's centre takes it.
pub fn drag_widget(hub: &mut Hub, position: Point<Pixels>, cx: &mut Context<Hub>) {
    let Some(drag) = hub.widget_drag.as_mut() else { return };
    let was_active = drag.active;
    if !drag.moved(position) {
        return;
    }
    if !was_active {
        hub.menu = None;
        hub.picker_open = false;
    }
    let Some(list) = ui::anchor(&"widgets-list".into(), cx) else { return };
    let kinds: Vec<WidgetKind> = shown(hub).iter().map(|w| w.kind()).collect();
    let heights: Vec<f32> =
        kinds.iter().map(|k| ui::anchor(&slot_id(*k), cx).map_or(0.0, |b| f32::from(b.size.height))).collect();
    let gap = f32::from(Theme::of(cx).px(if hub.widgets_collapsed(cx) { 12.0 } else { 10.0 }));
    let Some(drag) = hub.widget_drag.as_mut() else { return };
    let index = drag.index();
    let height = heights.get(index).copied().unwrap_or(0.0);
    let centre = f32::from(position.y - drag.grab.y - list.origin.y) + height / 2.0;
    drag.place(list_slot(&heights, gap, centre));
    cx.notify();
}

/// The `Config::move_widget` index that lands `kind` at `to` among the panel's `visible` widgets.
/// The config list also holds desktop-placed widgets and kinds this build lacks, so a visible index
/// is not a config index: the widget goes before the visible widget it takes the place of, or after
/// the last one.
pub(super) fn config_index(all: &[WidgetKind], visible: &[WidgetKind], kind: WidgetKind, to: usize) -> Option<usize> {
    let rest: Vec<WidgetKind> = all.iter().copied().filter(|k| *k != kind).collect();
    let others: Vec<WidgetKind> = visible.iter().copied().filter(|k| *k != kind).collect();
    let position = |k: WidgetKind| rest.iter().position(|r| *r == k);
    match others.get(to) {
        Some(next) => position(*next),
        None => others.last().and_then(|last| position(*last)).map(|i| i + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WidgetKind::{Focus, Media, OpenApps, RunningSets, Subscriptions};

    /// Applies the move the way `Config::move_widget` does.
    fn moved(all: &[WidgetKind], visible: &[WidgetKind], kind: WidgetKind, to: usize) -> Vec<WidgetKind> {
        let mut list = all.to_vec();
        let index = config_index(all, visible, kind, to).expect("a target");
        let from = list.iter().position(|k| *k == kind).unwrap();
        let item = list.remove(from);
        list.insert(index.min(list.len()), item);
        list
    }

    #[test]
    fn moves_past_a_desktop_widget() {
        // Running sets is on the desktop: the panel shows Media, Subscriptions, Focus.
        let all = [Media, RunningSets, Subscriptions, Focus];
        let visible = [Media, Subscriptions, Focus];
        assert_eq!(moved(&all, &visible, Media, 1), [RunningSets, Subscriptions, Media, Focus]);
        assert_eq!(moved(&all, &visible, Focus, 0), [Focus, Media, RunningSets, Subscriptions]);
        assert_eq!(moved(&all, &visible, Subscriptions, 2), [Media, RunningSets, Focus, Subscriptions]);
    }

    #[test]
    fn moves_to_the_visible_end_before_hidden_tail() {
        let all = [Media, Subscriptions, OpenApps];
        let visible = [Media, Subscriptions];
        assert_eq!(moved(&all, &visible, Media, 1), [Subscriptions, Media, OpenApps]);
    }

    #[test]
    fn nothing_to_move_against_without_other_widgets() {
        assert_eq!(config_index(&[Media], &[Media], Media, 0), None);
    }
}
