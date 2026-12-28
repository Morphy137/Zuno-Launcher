//! A compact HSV colour selector with a floating saturation/value plane.

use super::Popover;
use crate::{
    motion::{Transition, animate, child_id},
    style::{
        Numeric as _, bounds_state, focus_handle, focus_ring, focus_visible, measured, mix, pointer, presence,
        track_pointer,
    },
    theme::{TextSize, Theme},
};
use gpui_base::input::{Input, InputAccessibility, InputEditorStyle, InputEvent, InputState};
use std::rc::Rc;
use zuno_shell::gpui::{
    self, Anchor, App, Bounds, DispatchPhase, ElementId, Focusable as _, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, canvas, div, hsla, linear_color_stop,
    linear_gradient, point, prelude::FluentBuilder as _, rgb,
};

#[derive(Clone, Copy, Default)]
struct Hsv {
    h: f32,
    s: f32,
    v: f32,
}

fn to_rgb(c: Hsv) -> [u8; 3] {
    let h = c.h.rem_euclid(1.0) * 6.0;
    let chroma = c.v * c.s;
    let x = chroma * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u8 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = c.v - chroma;
    [(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0].map(|v| v.round().clamp(0.0, 255.0) as u8)
}

fn from_rgb([r, g, b]: [u8; 3]) -> Hsv {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    Hsv { h, s: if max == 0.0 { 0.0 } else { d / max }, v: max }
}

fn color(c: [u8; 3]) -> gpui::Hsla {
    rgb(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32).into()
}

#[derive(Clone, Copy, Default)]
struct State {
    open: bool,
    value: Hsv,
    dragging: u8,
}
type Handler = Rc<dyn Fn([u8; 3], &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ColorPicker {
    id: ElementId,
    value: [u8; 3],
    label: SharedString,
    on_change: Handler,
}
impl ColorPicker {
    pub fn new(
        id: impl Into<ElementId>,
        value: [u8; 3],
        label: impl Into<SharedString>,
        on_change: impl Fn([u8; 3], &mut Window, &mut App) + 'static,
    ) -> Self {
        Self { id: id.into(), value, label: label.into(), on_change: Rc::new(on_change) }
    }
}

impl RenderOnce for ColorPicker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let state = window.use_keyed_state(child_id(&id, "state"), cx, |_, _| State::default());
        let anchor = bounds_state(&id, window, cx);
        let hex = window.use_keyed_state(child_id(&id, "hex"), cx, InputState::new);
        let hex_subscription = hex.clone();
        let hex_state = state.clone();
        let hex_commit = self.on_change.clone();
        window.use_keyed_state(child_id(&id, "hex-subscription"), cx, move |window, cx| {
            window
                .subscribe(&hex_subscription, cx, move |input, event: &InputEvent, window, cx| {
                    if !matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        return;
                    }
                    let value = input.read(cx).value().trim().to_owned();
                    if let Some(rgb) = parse_hex(&value) {
                        hex_state.update(cx, |st, cx| {
                            st.value = from_rgb(rgb);
                            cx.notify();
                        });
                        hex_commit(rgb, window, cx);
                    }
                })
                .detach();
        });
        let plane_bounds = bounds_state(&child_id(&id, "plane"), window, cx);
        let hue_bounds = bounds_state(&child_id(&id, "hue"), window, cx);
        let current = *state.read(cx);
        let theme = Theme::for_window(window, cx).clone();
        let colors = &theme.tokens().colors;
        let s = |v| theme.px(v);
        let shown = if current.open { to_rgb(current.value) } else { self.value };
        let text = format!("#{:02X}{:02X}{:02X}", shown[0], shown[1], shown[2]);
        if !hex.read(cx).focus_handle(cx).is_focused(window) && hex.read(cx).value() != text.as_str() {
            let next = text.clone();
            hex.update(cx, |input, cx| input.set_value(next, window, cx));
        }
        let toggle = state.clone();
        let key_toggle = state.clone();
        let initial = self.value;
        let trigger_focus = focus_handle(&id, window, cx);
        let trigger_pointer = pointer(&id, window, cx);
        let tp = *trigger_pointer.read(cx);
        let trigger_ring = focus_visible(&trigger_focus, window);
        let hover = animate(child_id(&id, "hover"), f32::from(u8::from(tp.hovered)), Transition::hover(cx), window, cx);
        let pressed =
            animate(child_id(&id, "press"), f32::from(u8::from(tp.pressed)), Transition::hover(cx), window, cx);
        let radius = theme.radius_control();
        let mut trigger_shadows = vec![theme.ring(colors.stroke_strong)];
        trigger_shadows.extend(theme.shadows(&theme.tokens().shadows.control));
        let trigger = div()
            .id(id.clone())
            .relative()
            .top(s(pressed))
            .track_focus(&trigger_focus)
            .key_context(crate::actions::CONTEXT)
            .role(Role::Button)
            .aria_label(self.label.clone())
            .flex()
            .items_center()
            .justify_center()
            .gap(s(7.0))
            .px(s(10.0))
            .h(s(32.0))
            .rounded(radius)
            .bg(mix(
                mix(crate::theme::hsla(colors.control), crate::theme::hsla(colors.control_hover), hover),
                crate::theme::hsla(colors.subtle_pressed),
                pressed,
            ))
            .shadow(trigger_shadows)
            .text_size(theme.text_size(TextSize::Caption))
            .text_color(crate::theme::hsla(colors.text_primary))
            .cursor_pointer()
            .child(div().size(s(14.0)).rounded_full().bg(color(shown)))
            .child(div().numeric().child(text))
            .when(trigger_ring, |el| el.child(focus_ring(&theme, radius, 1.0)))
            .on_click(move |_, _, cx| {
                toggle.update(cx, |st, cx| {
                    st.open = !st.open;
                    if st.open {
                        st.value = from_rgb(initial);
                    }
                    cx.notify();
                })
            })
            .on_key_down(move |e: &KeyDownEvent, _, cx| {
                if e.keystroke.key != "enter" && e.keystroke.key != "space" {
                    return;
                }
                cx.stop_propagation();
                key_toggle.update(cx, |st, cx| {
                    st.open = !st.open;
                    if st.open {
                        st.value = from_rgb(initial);
                    }
                    cx.notify();
                });
            });
        let trigger = measured(track_pointer(trigger, &trigger_pointer), &anchor);
        let Some(rect) = *anchor.read(cx) else { return trigger.into_any_element() };
        let popup_id = child_id(&id, "popup");
        // Keep Popover mounted through its exit animation instead of snap-unmounting on close.
        if presence(&popup_id, current.open, window, cx).is_none() {
            return trigger.into_any_element();
        }
        let close = state.clone();
        let mut popup = Popover::new(
            popup_id,
            current.open,
            self.label.clone(),
            point(rect.right(), rect.bottom()),
            Anchor::TopRight,
            move |_, cx| {
                close.update(cx, |st, cx| {
                    st.open = false;
                    st.dragging = 0;
                    cx.notify();
                })
            },
        )
        .width(224.0)
        .inset(12.0, 0.0);
        let hue_color = color(to_rgb(Hsv { h: current.value.h, s: 1.0, v: 1.0 }));
        let white = hsla(0.0, 0.0, 1.0, 1.0);
        let black = hsla(0.0, 0.0, 0.0, 1.0);
        let clear_black = hsla(0.0, 0.0, 0.0, 0.0);
        let pb = plane_bounds.clone();
        let ps = state.clone();
        let plane_focus = focus_handle(&child_id(&id, "plane-control"), window, cx);
        let plane_key = state.clone();
        let plane_commit = self.on_change.clone();
        let plane_ring = focus_visible(&plane_focus, window);
        let plane = div()
            .id(child_id(&id, "plane-control"))
            .track_focus(&plane_focus)
            .role(Role::Slider)
            .aria_label(crate::i18n::t(cx, "colorPicker.saturationValue"))
            .relative()
            .w(s(200.0))
            .h(s(176.0))
            .rounded(s(7.0))
            .overflow_hidden()
            .cursor_pointer()
            .bg(linear_gradient(90.0, linear_color_stop(white, 0.0), linear_color_stop(hue_color, 1.0)))
            .child(div().absolute().size_full().bg(linear_gradient(
                180.0,
                linear_color_stop(clear_black, 0.0),
                linear_color_stop(black, 1.0),
            )))
            .child(
                div()
                    .absolute()
                    .left(s(current.value.s * 188.0))
                    .top(s((1.0 - current.value.v) * 164.0))
                    .size(s(12.0))
                    .rounded_full()
                    .border_2()
                    .border_color(white)
                    .bg(color(shown)),
            )
            .when(plane_ring, |el| el.child(focus_ring(&theme, s(7.0), -2.0)))
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                plane_focus.focus(window, cx);
                if let Some(b) = *pb.read(cx) {
                    ps.update(cx, |st, cx| {
                        st.dragging = 1;
                        apply(st, e.position, b);
                        cx.notify();
                    });
                }
            })
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                let delta = match e.keystroke.key.as_str() {
                    "left" => (-0.01, 0.0),
                    "right" => (0.01, 0.0),
                    "up" => (0.0, 0.01),
                    "down" => (0.0, -0.01),
                    _ => return,
                };
                cx.stop_propagation();
                let value = plane_key.update(cx, |st, cx| {
                    st.value.s = (st.value.s + delta.0).clamp(0.0, 1.0);
                    st.value.v = (st.value.v + delta.1).clamp(0.0, 1.0);
                    cx.notify();
                    to_rgb(st.value)
                });
                plane_commit(value, window, cx);
            });
        let hb = hue_bounds.clone();
        let hstate = state.clone();
        let hue_focus = focus_handle(&child_id(&id, "hue-control"), window, cx);
        let hue_key = state.clone();
        let hue_commit = self.on_change.clone();
        let hue_ring = focus_visible(&hue_focus, window);
        let mut hue = div()
            .id(child_id(&id, "hue-control"))
            .track_focus(&hue_focus)
            .role(Role::Slider)
            .aria_label(crate::i18n::t(cx, "colorPicker.hue"))
            .relative()
            .flex()
            .w(s(200.0))
            .h(s(24.0))
            .overflow_hidden()
            .rounded(s(6.0))
            .cursor_pointer();
        let shades = [0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000];
        for pair in shades.windows(2) {
            hue = hue.child(div().flex_1().h_full().bg(linear_gradient(
                90.0,
                linear_color_stop(rgb(pair[0]), 0.0),
                linear_color_stop(rgb(pair[1]), 1.0),
            )));
        }
        hue = hue
            .child(
                div()
                    .absolute()
                    .left(s(current.value.h * 188.0))
                    .top(s(2.0))
                    .size(s(20.0))
                    .rounded_full()
                    .border_2()
                    .border_color(white)
                    .bg(hue_color),
            )
            .when(hue_ring, |el| el.child(focus_ring(&theme, s(6.0), -2.0)))
            .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
                hue_focus.focus(window, cx);
                if let Some(b) = *hb.read(cx) {
                    hstate.update(cx, |st, cx| {
                        st.dragging = 2;
                        apply(st, e.position, b);
                        cx.notify();
                    });
                }
            })
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                let delta = match e.keystroke.key.as_str() {
                    "left" | "down" => -0.01,
                    "right" | "up" => 0.01,
                    _ => return,
                };
                cx.stop_propagation();
                let value = hue_key.update(cx, |st, cx| {
                    st.value.h = (st.value.h + delta).rem_euclid(1.0);
                    cx.notify();
                    to_rgb(st.value)
                });
                hue_commit(value, window, cx);
            });
        popup = popup.child(measured(plane, &plane_bounds)).child(measured(hue, &hue_bounds));
        let hex_label = crate::i18n::t(cx, "settings.accent.hex");
        hex.update(cx, |input, _| {
            input.set_editor_style(InputEditorStyle {
                foreground: crate::theme::hsla(colors.text_primary),
                muted_foreground: crate::theme::hsla(colors.text_tertiary),
                background: gpui::transparent_black(),
                border: gpui::transparent_black(),
                selection: crate::theme::hsla(colors.accent).opacity(0.35),
                caret: crate::theme::hsla(colors.text_primary),
                ..InputEditorStyle::default()
            });
            input.set_accessibility(InputAccessibility::new(Some(Role::TextInput)).with_label(Some(hex_label)));
        });
        popup = popup.child(
            div()
                .mt(s(8.0))
                .h(s(30.0))
                .flex()
                .items_center()
                .px(s(8.0))
                .rounded(theme.radius_control())
                .bg(crate::theme::hsla(colors.subtle))
                .shadow(vec![theme.ring(colors.stroke_strong)])
                .child(div().flex_1().child(Input::new(&hex))),
        );
        let drag = state.clone();
        let commit = self.on_change.clone();
        let monitor = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let (drag, pb, hb) = (drag.clone(), plane_bounds.clone(), hue_bounds.clone());
                let mv = drag.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    let kind = mv.read(cx).dragging;
                    let bounds = if kind == 1 {
                        *pb.read(cx)
                    } else if kind == 2 {
                        *hb.read(cx)
                    } else {
                        None
                    };
                    if let Some(b) = bounds {
                        mv.update(cx, |st, cx| {
                            apply(st, e.position, b);
                            cx.notify();
                        });
                    }
                });
                let commit = commit.clone();
                window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                        return;
                    }
                    let result = drag.update(cx, |st, cx| {
                        if st.dragging == 0 {
                            return None;
                        }
                        st.dragging = 0;
                        cx.notify();
                        Some(to_rgb(st.value))
                    });
                    if let Some(value) = result {
                        commit(value, window, cx);
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let mut root = div().child(trigger).child(popup);
        if current.open {
            root = root.child(monitor);
        }
        root.into_any_element()
    }
}

fn apply(state: &mut State, p: gpui::Point<Pixels>, b: Bounds<Pixels>) {
    let x = (f32::from(p.x - b.left()) / f32::from(b.size.width)).clamp(0.0, 1.0);
    let y = (f32::from(p.y - b.top()) / f32::from(b.size.height)).clamp(0.0, 1.0);
    if state.dragging == 1 {
        state.value.s = x;
        state.value.v = 1.0 - y;
    } else {
        state.value.h = x.min(0.99999);
    }
}

fn parse_hex(value: &str) -> Option<[u8; 3]> {
    let raw = value.strip_prefix('#').unwrap_or(value);
    if raw.len() != 6 || !raw.is_ascii() {
        return None;
    }
    Some([
        u8::from_str_radix(&raw[0..2], 16).ok()?,
        u8::from_str_radix(&raw[2..4], 16).ok()?,
        u8::from_str_radix(&raw[4..6], 16).ok()?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rgb_hsv_roundtrip() {
        for c in [[255, 0, 88], [0, 0, 0], [255, 255, 255], [80, 120, 210]] {
            assert_eq!(to_rgb(from_rgb(c)), c);
        }
    }

    #[test]
    fn hexadecimal_input_accepts_six_digits_and_rejects_invalid_values() {
        assert_eq!(parse_hex("#FF0058"), Some([255, 0, 88]));
        assert_eq!(parse_hex("aabbcc"), Some([170, 187, 204]));
        assert_eq!(parse_hex("#FF0"), None);
        assert_eq!(parse_hex("#FF00GG"), None);
    }
}
