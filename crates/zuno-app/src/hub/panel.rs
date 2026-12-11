//! The widgets panel (`WidgetsPanel.svelte` and `widgets/*`): a header with the add-widget
//! picker and the fold chevron, then the widget cards (Media, Running sets, Subscriptions) or,
//! folded, a rail of round live icons. Cards and rail icons reorder by dragging (5 px threshold,
//! accent drop slot, spring reflow, saved on drop); Alt+Up / Alt+Down move the focused one.

use std::rc::Rc;

use zuno_core::{
    hub::WidgetView,
    tokens::{DurationToken, EasingToken},
    widgets::{WidgetKind, WidgetSize},
};
use zuno_shell::gpui::{
    AnyElement, App, Context, ElementId, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, ObjectFit,
    ParentElement as _, Pixels, Point, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, deferred, div, img, point, prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    Theme,
    components::{Glyph, ScrollArea, Tooltip, WidgetCard},
    i18n::{plural, t, t_with},
    motion::{Transition, animate, child_id},
    style::{bounds_state, focus_ring, measured, mix, presence},
    theme::{TextSize, hsla},
};

#[cfg(feature = "focus")]
use zuno_shell::gpui::WeakEntity;
#[cfg(feature = "focus")]
use zuno_ui::actions::ShowContextMenu;

use crate::widgets::{
    self,
    kinds::{running_sets, subscriptions},
};

use super::{
    Hub, MenuSpec, edit,
    home::on_hub,
    sort::{Drag, list_slot},
    ui::{self, handler, interactive},
};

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
    let turn =
        animate(child_id(&toggle_id, "turn"), f32::from(u8::from(collapsed)), Transition::spring(cx), window, cx);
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
        .pl(s(if collapsed { 23.0 } else { 18.0 }))
        .pr(s(23.0))
        .role(Role::Complementary)
        .aria_label(t(cx, "widgets.title"))
        .child(header)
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
        let id: ElementId = "widgets-placeholder".into();
        let (el, i) = interactive(
            id.clone(),
            t(cx, "widgets.none"),
            Some(handler(on_hub(cx, |hub, _, cx| {
                hub.picker_open = true;
                cx.notify();
            }))),
            window,
            cx,
        );
        let el = el
            .flex()
            .flex_col()
            .items_center()
            .gap(s(8.0))
            .py(s(20.0))
            .px(s(12.0))
            .rounded(s(8.0))
            .shadow(vec![theme.ring(c.stroke_strong)])
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .text_size(theme.text_size(TextSize::Caption))
            .text_color(hsla(c.text_secondary))
            .child(Glyph::new("plus").size(24.0).color(hsla(c.glyph)))
            .child(t(cx, "widgets.none"));
        return ui::measure(&id, el, window, cx).into_any_element();
    }
    let offsets = layout_slots(hub, &items, window, cx);
    let lifted = lifted_top(hub, window, cx);
    let mut slots: Vec<AnyElement> = Vec::new();
    let mut top_layer: Option<AnyElement> = None;
    for (index, widget) in items.iter().enumerate() {
        let kind = widget.kind();
        let card = card(hub, widget, window, cx);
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
                        .rounded(s(8.0))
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
            let mut shadows = theme.popup_shadows(10.0, 16.0, c.shadow_popup);
            shadows.truncate(1);
            top_layer = Some(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(top)
                    .w_full()
                    .min_w_0()
                    .rounded(s(8.0))
                    // Card tints are see-through: the lifted card covers what it passes over.
                    .bg(hsla(c.card_solid))
                    .shadow(shadows)
                    .child(card)
                    .into_any_element(),
            );
            continue;
        }
        let focus = widget_focus(kind, window, cx);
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
        .child(div().w_full().min_w_0().pb(s(16.0)).child(list))
        .into_any_element()
}

/// The hub's widget bodies act in place.
fn actions(cx: &Context<Hub>) -> widgets::Actions {
    let (sets, subs) = (cx.entity().downgrade(), cx.entity().downgrade());
    widgets::Actions {
        open_set: Rc::new(move |set_id, window, cx| {
            let _ = sets.update(cx, |hub, cx| hub.open_set(&set_id, None, false, window, cx));
        }),
        edit_subscription: Rc::new(move |entry, window, cx| {
            let _ = subs.update(cx, |hub, cx| hub.sub.open(entry, window, cx));
        }),
    }
}

fn card(hub: &mut Hub, widget: &WidgetView, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let kind = widget.kind();
    let label = t(cx, label_key(kind));
    let view = cx.entity().downgrade();
    #[cfg(feature = "focus")]
    if kind == WidgetKind::Focus {
        return focus_card(label, view, window, cx);
    }
    let actions = actions(cx);
    let live = widgets::Live { media: hub.media.as_ref(), art: &mut hub.art, actions: &actions };
    let size = WidgetSize::Medium;
    let body = widgets::body(widget, size, live, window, cx);
    let mut card = WidgetCard::new(SharedString::from(format!("wcard:{}", kind_key(kind))), label).size(size).on_menu(
        move |at, _, cx| {
            let _ = view.update(cx, |hub, cx| hub.open_menu(at, MenuSpec::Widget(kind), cx));
        },
    );
    for child in body {
        card = card.child(child);
    }
    card.into_any_element()
}

/// The Focus card fills its slot with the sky, so it has no card chrome of its own: right-click
/// opens the widget menu.
#[cfg(feature = "focus")]
fn focus_card(label: SharedString, view: WeakEntity<Hub>, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    use crate::widgets::kinds::focus;

    let kind = WidgetKind::Focus;
    let snapshot = focus::snapshot(cx);
    let body = focus::card(&snapshot, focus::Place::Widget(WidgetSize::Medium), "panel", window, cx);
    let theme = Theme::of(cx);
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let (open, keys) = (view.clone(), view);
    div()
        .id("wcard:focus")
        .w_full()
        .rounded(theme.px(focus::card::radius(focus::Place::Widget(WidgetSize::Medium))))
        .shadow(shadows)
        .role(Role::Group)
        .aria_label(label)
        .on_mouse_down(MouseButton::Right, move |e, _, cx| {
            let _ = open.update(cx, |hub, cx| hub.open_menu(e.position, MenuSpec::Widget(kind), cx));
        })
        .on_action(move |_: &ShowContextMenu, window, cx| {
            let at = window.mouse_position();
            let _ = keys.update(cx, |hub, cx| hub.open_menu(at, MenuSpec::Widget(kind), cx));
        })
        .child(body)
        .into_any_element()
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
        WidgetView::Subscriptions { entries } => match entries.first() {
            Some(next) => format!("{} · {}", next.name, subscriptions::renewal(next.days, cx)).into(),
            None => t(cx, "widgets.subscriptions.none"),
        },
        #[cfg(feature = "focus")]
        WidgetView::Focus => crate::widgets::kinds::focus::hint(&crate::widgets::kinds::focus::snapshot(cx), cx),
        #[cfg(not(feature = "focus"))]
        WidgetView::Focus => SharedString::default(),
    }
}

fn rail(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let items = shown(hub);
    let offsets = layout_slots(hub, &items, window, cx);
    let lifted = lifted_top(hub, window, cx);
    let badge = |text: SharedString, cx: &App| {
        let theme = Theme::of(cx);
        let c = &theme.tokens().colors;
        div()
            .absolute()
            .right(theme.px(-6.0))
            .bottom(theme.px(-4.0))
            .min_w(theme.px(16.0))
            .h(theme.px(16.0))
            .px(theme.px(4.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.px(8.0))
            .bg(hsla(c.accent))
            .shadow(vec![theme.shadow(&zuno_core::tokens::Shadow {
                spread: 2.0,
                ..zuno_core::tokens::Shadow::new(0.0, 0.0, 0.0, c.panel)
            })])
            .text_size(theme.px(10.0))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_on_accent))
            .child(text)
    };
    let mut slots: Vec<AnyElement> = Vec::new();
    let mut top_layer: Option<AnyElement> = None;
    for (index, widget) in items.iter().enumerate() {
        let kind = widget.kind();
        let id: ElementId = SharedString::from(format!("rail:{}", kind_key(kind))).into();
        let hint = rail_hint(hub, widget, cx);
        let label: SharedString = format!("{}: {}", t(cx, label_key(kind)), hint).into();
        let tooltip: SharedString = format!("{}\n{}", t(cx, label_key(kind)), hint).into();
        let (el, i) = interactive(
            id.clone(),
            label,
            Some(handler(on_hub(cx, |hub, window, cx| hub.set_widgets_collapsed(false, window, cx)))),
            window,
            cx,
        );
        let content: Vec<AnyElement> = match widget {
            WidgetView::Media => {
                let playing = hub.media.as_ref().is_some_and(|m| m.playing);
                let mut parts = vec![match hub.art.get(hub.media.as_ref(), 34.0, cx) {
                    Some(image) => {
                        img(image).size_full().rounded_full().object_fit(ObjectFit::Cover).into_any_element()
                    }
                    None => Glyph::new("music").size(16.0).on(playing).color(hsla(c.glyph)).into_any_element(),
                }];
                if playing {
                    parts.push(
                        div()
                            .absolute()
                            .right(s(-1.0))
                            .bottom(s(-1.0))
                            .size(s(10.0))
                            .rounded_full()
                            .bg(hsla(c.accent))
                            .shadow(vec![
                                theme.shadow(&zuno_core::tokens::Shadow {
                                    spread: 2.0,
                                    ..zuno_core::tokens::Shadow::new(0.0, 0.0, 0.0, c.panel)
                                }),
                                theme.shadow(&zuno_core::tokens::Shadow::new(0.0, 0.0, 6.0, c.accent_glow)),
                            ])
                            .into_any_element(),
                    );
                }
                parts
            }
            WidgetView::RunningSets { sets } => {
                let mut parts = vec![running_sets::dot(!sets.is_empty(), 10.0, cx)];
                if sets.len() > 1 {
                    parts.push(badge(sets.len().to_string().into(), cx).into_any_element());
                }
                parts
            }
            WidgetView::Subscriptions { entries } => {
                let next = entries.first();
                let mut parts = vec![
                    Glyph::new("calendar")
                        .size(16.0)
                        .on(next.is_some_and(|e| e.days <= 3))
                        .color(hsla(c.glyph))
                        .into_any_element(),
                ];
                if let Some(next) = next {
                    let hint = if next.days <= 0 {
                        SharedString::from("!")
                    } else {
                        plural(cx, "widgets.subscriptions.short", next.days as u64, &[])
                    };
                    parts.push(badge(hint, cx).into_any_element());
                }
                parts
            }
            #[cfg(feature = "focus")]
            WidgetView::Focus => {
                use crate::widgets::kinds::focus;
                vec![focus::rail_icon(&focus::snapshot(cx), &theme).into_any_element()]
            }
            #[cfg(not(feature = "focus"))]
            WidgetView::Focus => Vec::new(),
        };
        let is_lifted = lifted.as_ref().is_some_and(|(k, _)| *k == kind_key(kind));
        let grow = ui::eased(
            &id,
            "grow",
            if is_lifted {
                1.12
            } else if i.pressed {
                0.92
            } else {
                1.0 + 0.1 * i.hover
            },
            window,
            cx,
        );
        // The Focus icon is its own progress ring: no card disc around it.
        let bare = matches!(widget, WidgetView::Focus);
        let rest = if bare { 48.0 } else { 34.0 };
        let size = rest * if bare { 1.0 + (grow - 1.0) * 0.5 } else { grow };
        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.shadows(&theme.tokens().shadows.card));
        let icon = el
            .flex_none()
            .size(s(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .when(!bare, |el| {
                el.bg(theme.gradient(&theme.tokens().gradients.card))
                    .when(is_lifted, |el| el.bg(hsla(c.card_solid)))
                    .shadow(shadows)
            })
            .tooltip(Tooltip::text(tooltip))
            .children(content)
            .when(i.ring, |el| el.child(focus_ring(&theme, s(size / 2.0), 1.0)));
        let icon = ui::measure(&id, icon, window, cx);
        let slot_bounds = ui::bounds(&slot_id(kind), window, cx);
        if is_lifted {
            slots.push(
                measured(
                    div()
                        .size(s(rest))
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
        slots.push(
            measured(
                div()
                    .relative()
                    .top(offsets[index].y)
                    .size(s(rest))
                    .flex()
                    .items_center()
                    .justify_center()
                    .track_focus(&focus)
                    .id(SharedString::from(format!("rail-slot:{}", kind_key(kind))))
                    .role(Role::ListItem)
                    .on_mouse_down(MouseButton::Left, start_drag(kind, index, cx))
                    .child(icon),
                &slot_bounds,
            )
            .into_any_element(),
        );
    }
    measured(
        div()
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
    .into_any_element()
}

/// The add-widget picker: a flyout under the + button listing the registry.
fn picker(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let id: ElementId = "widgets-picker".into();
    let t_open = presence(&id, hub.picker_open, window, cx)?;
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    // Desktop widgets are not in the panel but are added all the same.
    let added: Vec<WidgetKind> = crate::state::Store::of(cx).config.widgets.iter().map(|w| w.kind()).collect();
    let mut rows: Vec<AnyElement> = vec![
        div()
            .px(s(8.0))
            .pt(s(4.0))
            .pb(s(6.0))
            .text_size(theme.text_size(TextSize::Small))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_secondary))
            .child(t(cx, "widgets.add"))
            .into_any_element(),
    ];
    for kind in WidgetKind::ALL.into_iter().filter(|k| widgets::available(*k)) {
        let glyph = widgets::spec(kind).glyph;
        let is_added = added.contains(&kind);
        let row_id: ElementId = SharedString::from(format!("pick-widget:{}", kind_key(kind))).into();
        let run = (!is_added).then(|| {
            handler(on_hub(cx, move |hub, _, cx| {
                hub.picker_open = false;
                edit(cx, |c| c.add_widget(kind));
            }))
        });
        let (el, i) = interactive(row_id.clone(), t(cx, label_key(kind)), run, window, cx);
        let slide = ui::eased(&row_id, "slide", 2.0 * i.hover, window, cx);
        let el = el
            .flex()
            .items_center()
            .gap(s(10.0))
            .p(s(8.0))
            .left(s(slide))
            .rounded(theme.radius_control())
            .bg(hsla(c.card_solid).opacity(i.hover))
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
                    .when(is_added, |el| el.opacity(0.55))
                    .child(Glyph::new(glyph).size(18.0).on(!is_added).color(hsla(c.glyph))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(s(1.0))
                    .when(is_added, |el| el.opacity(0.55))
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
                            .child(t(cx, &format!("{}.desc", label_key(kind)))),
                    ),
            )
            .child(Glyph::new(if is_added { "check" } else { "plus" }).size(14.0).color(mix(
                hsla(c.text_tertiary),
                hsla(c.text_primary),
                if is_added { 0.0 } else { i.hover },
            )))
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
        rows.push(ui::measure(&row_id, el, window, cx).into_any_element());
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
        .top(s(50.0 - 8.0 * (1.0 - t_open)))
        .right(s(14.0))
        .w(s(244.0))
        .flex()
        .flex_col()
        .gap(s(2.0))
        .p(s(8.0))
        .opacity((t_open * 1.6).min(1.0))
        .rounded(theme.radius_window())
        .bg(theme.gradient(&theme.tokens().gradients.popup))
        .shadow(shadows)
        .children(rows)
        .when(open, |el| {
            el.on_mouse_down_out(move |_, _, cx| {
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
