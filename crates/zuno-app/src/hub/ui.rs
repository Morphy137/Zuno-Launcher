//! Small interactive pieces of the hub that `zuno-ui` has no component for (`Main.svelte`'s
//! `.square`, `.link`, `.row`, `.text-btn`, `.back`): a focusable, keyboard-activatable element
//! with hover / press state, plus the registry of focus targets the arrow keys move between.

use std::{collections::HashMap, rc::Rc};

use gpui_base::input::{Input, InputAccessibility, InputEditorStyle};

use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Div, ElementId, Entity, FocusHandle, Focusable as _, Global,
    InteractiveElement as _, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Role,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, canvas, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    InputState,
    actions::{Activate, CONTEXT},
    components::{Glyph, Handler},
    marker::marker,
    motion::{Transition, animate, child_id},
    style::{
        anchor_bounds as style_anchor_bounds, anchor_focus as style_anchor_focus, bounds_state,
        clear_anchors as style_clear_anchors, focus_handle, focus_ring, focus_visible, measured_anchor, mix, pointer,
        track_pointer,
    },
    theme::{TextSize, Theme, hsla},
};

/// Element ids the arrow keys move focus between, in render order; rebuilt every frame.
#[derive(Default)]
pub struct NavTargets(pub Vec<ElementId>);

impl Global for NavTargets {}

/// Registers `id` as an arrow-key focus target this frame (its bounds must be [`measured`]).
pub fn nav(id: &ElementId, cx: &mut App) {
    cx.default_global::<NavTargets>().0.push(id.clone());
}

/// Bounds recorded while rendering for callers without `&Window` (e.g. drag handlers).
#[derive(Default)]
pub struct Anchors {
    bounds: HashMap<ElementId, Entity<Option<Bounds<Pixels>>>>,
}

impl Global for Anchors {}

/// [`bounds_state`] for `id`, recorded so [`anchor`] can read it outside render.
pub fn bounds(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Option<Bounds<Pixels>>> {
    let state = bounds_state(id, window, cx);
    cx.default_global::<Anchors>().bounds.insert(id.clone(), state.clone());
    state
}

/// [`focus_handle`] for `id`, recorded in [`zuno_ui::style::ElementAnchors`].
pub fn focus(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    focus_handle(id, window, cx)
}

/// Window bounds of `id` in the last frame (for callers without `&Window`).
pub fn anchor(id: &ElementId, cx: &App) -> Option<Bounds<Pixels>> {
    *cx.try_global::<Anchors>()?.bounds.get(id)?.read(cx)
}

/// Window bounds of `id` in `window` from the last painted frame.
pub fn anchor_bounds(id: &ElementId, window: &Window, cx: &App) -> Option<Bounds<Pixels>> {
    style_anchor_bounds(id, window, cx)
}

/// The focus handle of `id` in `window` as of the last rendered frame.
pub fn anchor_focus(id: &ElementId, window: &Window, cx: &App) -> Option<FocusHandle> {
    style_anchor_focus(id, window, cx)
}

/// The pointer is over the element `id`: a flyout's outside press leaves that opener to toggle it,
/// otherwise the press closes the flyout and the opener's click reopens it.
pub fn pressed_on(id: &ElementId, window: &Window, cx: &App) -> bool {
    anchor_bounds(id, window, cx).is_some_and(|b| b.contains(&window.mouse_position()))
}

/// Drops all recorded anchors for `window`.
pub fn clear_anchors(window: &Window, cx: &mut App) {
    cx.set_global(Anchors::default());
    style_clear_anchors(window.window_handle().window_id(), cx);
}

/// Hover, press and keyboard-focus state of an [`interactive`] element.
#[derive(Clone, Copy, Debug)]
pub struct Interact {
    /// Hover progress, eased.
    pub hover: f32,
    /// The pointer is over it now.
    pub hovered: bool,
    pub pressed: bool,
    /// The keyboard focus ring shows.
    pub ring: bool,
}

/// A focusable button-like element `id` named `label` for screen readers; `on` runs on click,
/// Enter or Space. Registered as an arrow-key target and measured for it. Disabled when `on`
/// is `None`.
pub fn interactive(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: Option<Handler>,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, Interact) {
    let id = id.into();
    let pointer_state = pointer(&id, window, cx);
    let p = *pointer_state.read(cx);
    let focus = focus(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let enabled = on.is_some();
    let hover =
        animate(child_id(&id, "hover"), f32::from(u8::from(enabled && p.hovered)), Transition::hover(cx), window, cx);
    let mut el = div()
        .id(id.clone())
        .relative()
        .role(Role::Button)
        .aria_label(label.into())
        .when(enabled, |el| el.cursor_pointer().track_focus(&focus).key_context(CONTEXT));
    if let Some(handler) = on {
        nav(&id, cx);
        let key = handler.clone();
        el = track_pointer(el, &pointer_state)
            .on_click(move |_, window, cx| handler(window, cx))
            .on_action(move |_: &Activate, window, cx| key(window, cx));
    }
    (el, Interact { hover, hovered: enabled && p.hovered, pressed: enabled && p.pressed, ring })
}

/// Wraps `el` so the arrow keys know where it is.
pub fn measure(id: &ElementId, el: impl IntoElement, window: &mut Window, cx: &mut App) -> Div {
    let bounds = bounds(id, window, cx);
    measured_anchor(id, el, &bounds, window)
}

/// `.square`: a 34 px (or `size`) icon button on the subtle fill; `on` raises it onto a card
/// and lights its glyph.
#[allow(clippy::too_many_arguments)]
pub fn square(
    id: impl Into<ElementId>,
    glyph: &'static str,
    label: impl Into<SharedString>,
    size: f32,
    on: bool,
    handler: Handler,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let id: ElementId = id.into();
    let (el, i) = interactive(id.clone(), label, Some(handler), window, cx);
    let press = animate(child_id(&id, "press"), f32::from(u8::from(i.pressed)), Transition::hover(cx), window, cx);
    let theme = Theme::for_window(window, cx);
    let c = &theme.tokens().colors;
    let radius = theme.radius_control();
    let rest = if on { hsla(c.card) } else { hsla(c.subtle_hover).opacity(0.0) };
    let hovered = if on { hsla(c.card) } else { hsla(c.subtle_hover) };
    let pressed = 1.0 - 0.12 * press;
    let el = el
        .flex_none()
        .size(theme.px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(radius)
        .bg(mix(rest, hovered, i.hover))
        .when(on, |el| {
            let mut shadows = vec![theme.ring(c.stroke)];
            shadows.extend(theme.shadows(&theme.tokens().shadows.card));
            el.shadow(shadows)
        })
        .child(Glyph::new(glyph).size(16.0 * pressed).on(on).color(hsla(c.glyph)).animated(child_id(&id, "glyph")))
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    measure(&id, el, window, cx).flex_none()
}

/// `.row`: a 36 px list row (All apps, Recent). [`rows_light`] lights it.
pub fn row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    height: f32,
    handler: Handler,
    window: &mut Window,
    cx: &mut App,
) -> (Stateful<Div>, Interact, Pixels) {
    let id: ElementId = id.into();
    let (el, i) = interactive(id.clone(), label, Some(handler), window, cx);
    let theme = Theme::for_window(window, cx);
    let c = &theme.tokens().colors;
    let radius = theme.radius_control();
    let el = el
        .w_full()
        .h(theme.px(height))
        .flex()
        .items_center()
        .gap(theme.px(10.0))
        .px(theme.px(10.0))
        .rounded(radius)
        .text_size(theme.text_size(TextSize::Body))
        .text_color(hsla(c.text_primary))
        .bg(hsla(c.subtle_pressed).opacity(if i.pressed { 1.0 } else { 0.0 }))
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    (el, i, radius)
}

/// The light under the row of a list the pointer is on: it follows from row to row and goes out
/// where it was. First child of the list, whose rows are `height` tall with `gap` between them.
pub fn rows_light(
    id: &'static str,
    lit: Option<usize>,
    height: Pixels,
    gap: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let id: ElementId = id.into();
    let last = window.use_keyed_state(child_id(&id, "last"), cx, |_, _| None::<usize>);
    let fresh = last.read(cx).is_none();
    let shown = animate(child_id(&id, "shown"), f32::from(u8::from(lit.is_some())), Transition::hover(cx), window, cx);
    if let Some(row) = lit {
        last.update(cx, |last, _| *last = Some(row));
    } else if shown <= 0.0 {
        last.update(cx, |last, _| *last = None);
    }
    let row = (*last.read(cx))?;
    let theme = Theme::for_window(window, cx);
    let wash =
        div().size_full().rounded(theme.radius_control()).bg(hsla(theme.tokens().colors.subtle_hover).opacity(shown));
    let marker = marker(child_id(&id, "marker"), row as u64, wash, window, cx).appear(fresh);
    let top = (height + gap) * row as f32;
    Some(div().absolute().left_0().right_0().top(top).h(height).child(marker).into_any_element())
}

/// How chosen the option `id` is, eased: 1 for the one in use.
pub fn chosen(id: &ElementId, on: bool, window: &mut Window, cx: &mut App) -> f32 {
    animate(child_id(id, "chosen"), f32::from(u8::from(on)), Transition::enter(cx), window, cx)
}

/// The raised segment under the choice of a segmented control, which glides to another one. First
/// child of the control's `relative` row: `count` equal segments `gap` apart, `pad` from its edges.
#[allow(clippy::too_many_arguments)]
pub fn segment_light(
    id: impl Into<ElementId>,
    chosen: Option<usize>,
    count: usize,
    pad: Pixels,
    gap: Pixels,
    surface: Div,
    window: &mut Window,
    cx: &mut App,
) -> Option<Div> {
    let chosen = chosen?;
    let mut light = Some(marker(id, chosen as u64, surface.size_full(), window, cx));
    let segments =
        (0..count).map(|i| div().relative().flex_1().children(if i == chosen { light.take() } else { None }));
    Some(div().absolute().inset(pad).flex().gap(gap).children(segments))
}

/// A text label that ellipsizes on one line.
pub fn ellipsis(text: impl Into<SharedString>) -> Div {
    div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(text.into())
}

/// A plain text box (`input` in `SetDialog.svelte` and the subscription dialog): subtle when idle,
/// brighter with an accent bottom edge while focused, `height` px tall. `label` names it for
/// screen readers and shows while empty.
pub fn field(state: &Entity<InputState>, label: SharedString, height: f32, window: &mut Window, cx: &mut App) -> Div {
    let focused = state.read(cx).focus_handle(cx).contains_focused(window, cx);
    let theme = Theme::for_window(window, cx).clone();
    let c = &theme.tokens().colors;
    let style = InputEditorStyle {
        foreground: hsla(c.text_primary),
        muted_foreground: hsla(c.text_tertiary),
        background: zuno_shell::gpui::transparent_black(),
        border: zuno_shell::gpui::transparent_black(),
        selection: hsla(c.accent).opacity(0.35),
        caret: hsla(c.text_primary),
        ..InputEditorStyle::default()
    };
    state.update(cx, |state, _| {
        state.set_editor_style(style);
        state.set_accessibility(
            InputAccessibility::new(Some(Role::TextInput))
                .with_label(Some(label.clone()))
                .with_placeholder(Some(label)),
        );
    });
    let (bg, bottom) = if focused {
        (hsla(c.field_focus), theme.shadow(&zuno_core::tokens::Shadow::inset(0.0, -1.0, 0.0, c.accent)))
    } else {
        (hsla(c.subtle), theme.shadow(&zuno_core::tokens::Shadow::inset(0.0, -1.0, 0.0, c.stroke)))
    };
    div()
        .h(theme.px(height))
        .flex()
        .items_center()
        .px(theme.px(8.0))
        .rounded(theme.radius_control())
        .bg(bg)
        .shadow(vec![theme.ring(c.stroke_strong), bottom])
        .text_color(hsla(c.text_primary))
        .child(div().flex_1().min_w_0().child(Input::new(state)))
}

type PointerUp<V> = fn(&mut V, &MouseUpEvent, &mut Window, &mut Context<V>);

/// Listens to every pointer move and left release of the window, wherever the pointer is (element
/// listeners only hear the pointer over them): drags that leave the element or the window.
/// Render it only while dragging. A release handler runs in the capture phase, so it can stop
/// the click that would end the drag on a control.
pub fn window_pointer<V: 'static>(
    view: WeakEntity<V>,
    on_move: fn(&mut V, &MouseMoveEvent, &mut Window, &mut Context<V>),
    on_up: Option<PointerUp<V>>,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let moves = view.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    let _ = moves.update(cx, |v, cx| on_move(v, e, window, cx));
                }
            });
            if let Some(on_up) = on_up {
                let ups = view.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        let _ = ups.update(cx, |v, cx| on_up(v, e, window, cx));
                    }
                });
            }
        },
    )
    .absolute()
    .size_full()
}

/// `Rc` shorthand for component callbacks.
pub fn handler(f: impl Fn(&mut Window, &mut App) + 'static) -> Handler {
    Rc::new(f)
}
