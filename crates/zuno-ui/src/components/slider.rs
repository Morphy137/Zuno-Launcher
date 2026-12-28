//! A horizontal slider (`.slider` in `SettingsView.svelte`, 140 px): a 4 px track filled with the
//! accent up to an 18 px thumb. Dragging or clicking moves it in steps, with the value reported
//! live and committed on release; arrows and Home/End commit at once.

use std::rc::Rc;

use zuno_core::tokens::Shadow;
use zuno_shell::gpui::{
    self, App, Bounds, DispatchPhase, ElementId, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, prelude::FluentBuilder as _,
};

use crate::{
    motion::{Transition, animate, child_id},
    style::{bounds_state, focus_handle, focus_ring, focus_visible, measured, pointer, track_pointer},
    theme::{Theme, hsla},
};

const WIDTH: f32 = 140.0;
const THUMB: f32 = 18.0;

type OnValue = Rc<dyn Fn(u8, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Slider {
    id: ElementId,
    /// 0..=100.
    value: u8,
    step: u8,
    name: SharedString,
    disabled: bool,
    on_input: Option<OnValue>,
    on_commit: Option<OnValue>,
}

impl Slider {
    pub fn new(id: impl Into<ElementId>, value: u8, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            value: value.min(100),
            step: 5,
            name: name.into(),
            disabled: false,
            on_input: None,
            on_commit: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Every value passed while dragging.
    pub fn on_input(mut self, handler: impl Fn(u8, &mut Window, &mut App) + 'static) -> Self {
        self.on_input = Some(Rc::new(handler));
        self
    }

    /// The value to keep.
    pub fn on_commit(mut self, handler: impl Fn(u8, &mut Window, &mut App) + 'static) -> Self {
        self.on_commit = Some(Rc::new(handler));
        self
    }
}

/// The stepped value under `x`, for a track from `left`, `width` long, with a `thumb` wide knob.
pub fn value_at(x: f32, left: f32, width: f32, thumb: f32, step: u8) -> u8 {
    let travel = (width - thumb).max(1.0);
    let raw = ((x - left - thumb / 2.0) / travel).clamp(0.0, 1.0) * 100.0;
    let step = f32::from(step.max(1));
    ((raw / step).round() * step).min(100.0) as u8
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let dragging = window.use_keyed_state(child_id(&id, "drag"), cx, |window, cx| {
            cx.observe_window_activation(window, |drag: &mut Option<u8>, window, cx| {
                if !window.is_window_active() && drag.is_some() {
                    cx.notify();
                }
            })
            .detach();
            None::<u8>
        });
        let drag = if !window.is_window_active() {
            // Focus loss (e.g. Win+Shift+S or Alt+Tab) can swallow WM_LBUTTONUP; settle cleanly.
            if let Some(v) = dragging.update(cx, |d, _| d.take())
                && let Some(on_commit) = self.on_commit.clone()
            {
                window.defer(cx, move |window, cx| on_commit(v, window, cx));
            }
            None
        } else {
            *dragging.read(cx)
        };
        let bounds = bounds_state(&id, window, cx);
        let grow = animate(
            child_id(&id, "grow"),
            f32::from(u8::from(!self.disabled && (p.hovered || drag.is_some()))),
            Transition::hover(cx),
            window,
            cx,
        );
        let value = drag.unwrap_or(self.value);
        // A drag holds the thumb; the keys and a value set elsewhere move it.
        let moves = if drag.is_some() { Transition::INSTANT } else { Transition::hover(cx) };
        let shown = animate(child_id(&id, "at"), f32::from(value), moves, window, cx);

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let travel = WIDTH - THUMB;
        let offset = travel * shown / 100.0;
        // The thumb: card-coloured with an accent ring that thins on hover (5 → 4 px).
        let thumb = div()
            .absolute()
            .left(s(offset))
            .top(s(1.0))
            .size(s(THUMB))
            .rounded(s(THUMB / 2.0))
            .bg(hsla(c.card_solid))
            .border(s(5.0 - grow))
            .border_color(hsla(c.accent))
            .shadow(vec![theme.shadow(&Shadow::new(0.0, 1.0, 3.0, c.shadow))]);
        let track = |width: f32, color: Hsla| {
            div().absolute().left_0().top(s(8.0)).h(s(4.0)).w(s(width)).rounded(s(2.0)).bg(color)
        };
        let mut el = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .w(s(WIDTH))
            .h(s(20.0))
            .role(Role::Slider)
            .aria_label(self.name.clone())
            .aria_numeric_value(f64::from(value))
            .child(track(WIDTH, hsla(c.track)))
            .child(track(THUMB / 2.0 + offset, hsla(c.accent)))
            .child(thumb)
            .when(self.disabled, |el| el.opacity(0.45))
            .when(ring, |el| el.child(focus_ring(theme, s(10.0), 2.0)));
        if self.disabled {
            return measured(el, &bounds);
        }

        let thumb_px = f32::from(s(THUMB));
        let step = self.step;
        let at = move |x: Pixels, b: Bounds<Pixels>| {
            value_at(f32::from(x), f32::from(b.left()), f32::from(b.size.width), thumb_px, step)
        };
        let (down_bounds, down_drag, down_input) = (bounds.clone(), dragging.clone(), self.on_input.clone());
        let (key_commit, current) = (self.on_commit.clone(), value);
        el = track_pointer(el, &pointer_state)
            .cursor_pointer()
            .track_focus(&focus)
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                let Some(b) = *down_bounds.read(cx) else { return };
                let v = at(e.position.x, b);
                down_drag.update(cx, |d, cx| {
                    *d = Some(v);
                    cx.notify();
                });
                if let Some(f) = &down_input {
                    f(v, window, cx);
                }
            })
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                let next = match e.keystroke.key.as_str() {
                    "left" | "down" => current.saturating_sub(step),
                    "right" | "up" => current.saturating_add(step).min(100),
                    "home" => 0,
                    "end" => 100,
                    _ => return,
                };
                cx.stop_propagation();
                if let Some(f) = &key_commit {
                    f(next, window, cx);
                }
            });

        // While dragging, the pointer is followed anywhere in the window.
        if drag.is_some() {
            let (bounds, dragging) = (bounds.clone(), dragging.clone());
            let (on_input, on_commit) = (self.on_input.clone(), self.on_commit.clone());
            el = el.child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let (b, d) = (bounds.clone(), dragging.clone());
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase != DispatchPhase::Bubble {
                                return;
                            }
                            let (Some(rect), Some(last)) = (*b.read(cx), *d.read(cx)) else { return };
                            let v = at(e.position.x, rect);
                            if v != last {
                                d.update(cx, |d, cx| {
                                    *d = Some(v);
                                    cx.notify();
                                });
                                if let Some(f) = &on_input {
                                    f(v, window, cx);
                                }
                            }
                        });
                        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                                return;
                            }
                            let released = dragging.update(cx, |d, cx| {
                                cx.notify();
                                d.take()
                            });
                            if let (Some(v), Some(f)) = (released, &on_commit) {
                                f(v, window, cx);
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            );
        }
        measured(el, &bounds)
    }
}

#[cfg(test)]
mod tests {
    use super::value_at;

    #[test]
    fn pointer_maps_to_stepped_values() {
        assert_eq!(value_at(0.0, 0.0, 140.0, 18.0, 5), 0);
        assert_eq!(value_at(9.0, 0.0, 140.0, 18.0, 5), 0);
        assert_eq!(value_at(70.0, 0.0, 140.0, 18.0, 5), 50);
        assert_eq!(value_at(131.0, 0.0, 140.0, 18.0, 5), 100);
        assert_eq!(value_at(500.0, 0.0, 140.0, 18.0, 5), 100);
        assert_eq!(value_at(110.0, 100.0, 140.0, 18.0, 5), 0);
    }
}
