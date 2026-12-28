//! Combo box (`Dropdown`, 150 × 32). The list opens below the trigger button (flipping above only
//! when it overflows the viewport and more room is available above), kept inside the window;
//! Up/Down/Home/End move, Enter/Space choose, Esc, focus loss or a click outside close and give
//! focus back to the control.

use std::rc::Rc;

use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
    point, prelude::FluentBuilder as _,
};

use super::{Glyph, menu::step};
use crate::{
    actions::{
        Activate, CONTEXT, Cancel, FocusNext, FocusPrev, OVERLAY, SelectFirst, SelectLast, SelectNext, SelectPrev,
    },
    marker::{cascade_reset, marker},
    motion::{Transition, animate, child_id},
    style::{
        PRESSED_OPACITY, bounds_state, focus_handle, focus_ring, focus_visible, just_opened, measured, mix, pointer,
        presence, track_pointer,
    },
    theme::{TextSize, Theme, hsla},
};

const ITEM: f32 = 32.0;
const PAD: f32 = 4.0;
const GAP: f32 = 4.0;
const MARGIN: f32 = 8.0;
const SLIDE: f32 = 6.0;

type OnChange = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Dropdown {
    id: ElementId,
    options: Vec<SharedString>,
    selected: usize,
    name: SharedString,
    disabled: bool,
    width: f32,
    on_change: Option<OnChange>,
}

impl Dropdown {
    /// `name` is the accessible name of the control and its list.
    pub fn new(
        id: impl Into<ElementId>,
        options: Vec<SharedString>,
        selected: usize,
        name: impl Into<SharedString>,
    ) -> Self {
        Self { id: id.into(), options, selected, name: name.into(), disabled: false, width: 150.0, on_change: None }
    }

    /// Read-only: shows the value; the list does not open.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Minimum button width. The control grows past it to show its longest option whole.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

struct Ctl {
    open: Entity<bool>,
    highlight: Entity<Option<usize>>,
    button: FocusHandle,
}

impl Ctl {
    fn close(&self, window: &mut Window, cx: &mut App) {
        self.open.update(cx, |o, cx| {
            *o = false;
            cx.notify();
        });
        self.button.focus(window, cx);
    }
}

/// Vertical placement of the popup list: anchored below the trigger button, flipping above only
/// when the list overflows below and more room is available above. Returns `(top, flipped_above)`.
fn popup_placement(
    button_top: f32,
    button_bottom: f32,
    list_height: f32,
    viewport_height: f32,
    scale: f32,
) -> (f32, bool) {
    let gap = GAP * scale;
    let margin = MARGIN * scale;
    let space_below = (viewport_height - button_bottom - gap - margin).max(0.0);
    let space_above = (button_top - gap - margin).max(0.0);
    let flip_above = list_height > space_below && space_above > space_below;
    let raw_top = if flip_above { button_top - gap - list_height } else { button_bottom + gap };
    let top = raw_top.min(viewport_height - list_height - margin).max(margin);
    (top, flip_above)
}

/// Width in logical px of the button that shows the widest of `options` whole: popup padding,
/// option horizontal padding, semibold text, gap and checkmark/chevron.
fn longest_option(options: &[SharedString], theme: &Theme, window: &Window) -> f32 {
    let size = theme.tokens().fonts.size_caption;
    let mut font = gpui::font(theme.font_family());
    font.weight = theme.semibold();
    let widest = options
        .iter()
        .filter(|label| !label.is_empty())
        .map(|label| {
            let run = gpui::TextRun {
                len: label.len(),
                font: font.clone(),
                color: gpui::Hsla::default(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            f32::from(window.text_system().layout_line(label.clone(), gpui::px(size), &[run], None).width)
        })
        .fold(0.0_f32, f32::max);
    // Popup padding (PAD * 2) + option padding (9 * 2) + 8 px gap + 12 px check + 2 px slack
    // (also covers the button's 11 * 2 + 8 + 12 = 42 px chrome).
    widest.ceil() + PAD * 2.0 + 9.0 * 2.0 + 8.0 + 12.0 + 2.0
}

impl RenderOnce for Dropdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let list_id = child_id(&id, "list");
        let open_state = window.use_keyed_state(child_id(&id, "open"), cx, |window, cx| {
            cx.observe_window_activation(window, |open: &mut bool, window, cx| {
                if !window.is_window_active() && *open {
                    *open = false;
                    cx.notify();
                }
            })
            .detach();
            false
        });
        let highlight = window.use_keyed_state(child_id(&id, "highlight"), cx, |_, _| None::<usize>);
        if !window.is_window_active() && *open_state.read(cx) {
            open_state.update(cx, |o, _| *o = false);
        }
        let open = *open_state.read(cx) && !self.disabled;
        let button_focus = focus_handle(&id, window, cx);
        let list_focus = focus_handle(&list_id, window, cx);
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let ring = focus_visible(&button_focus, window);
        let hover = animate(
            child_id(&id, "hover"),
            f32::from(u8::from(p.hovered && !self.disabled)),
            Transition::hover(cx),
            window,
            cx,
        );
        let pressed = animate(
            child_id(&id, "press"),
            f32::from(u8::from(p.pressed && !self.disabled)),
            Transition::hover(cx),
            window,
            cx,
        );
        let bounds = bounds_state(&id, window, cx);
        let fresh = just_opened(&list_id, open, window, cx);
        if fresh {
            let focus = list_focus.clone();
            window.defer(cx, move |window, cx| focus.focus(window, cx));
        }
        let list_t = presence(&list_id, open, window, cx);
        let current = *highlight.read(cx);
        let entrance =
            open.then(|| cascade_reset(child_id(&list_id, "options"), Transition::hover(cx), fresh, window, cx));
        let ctl = Rc::new(Ctl { open: open_state.clone(), highlight: highlight.clone(), button: button_focus.clone() });

        let theme = &Theme::for_window(window, cx).clone();
        let c = &theme.tokens().colors;
        let pressed_bg = hsla(c.subtle_pressed);
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_control();
        // The light behind the current option; it glides to the next one.
        let mut lit = current.filter(|_| list_t.is_some()).map(|i| {
            let wash = div().size_full().rounded(radius).bg(hsla(c.subtle_hover));
            marker(child_id(&list_id, "lit"), i as u64, wash, window, cx).appear(fresh)
        });
        let value = self.options.get(self.selected).cloned().unwrap_or_default();
        let width = self.width.max(longest_option(&self.options, theme, window));
        let mut shadows = vec![theme.ring(c.stroke_strong)];
        shadows.extend(theme.shadows(&theme.tokens().shadows.control));
        let mut button = div()
            .id(id.clone())
            .relative()
            .top(s(pressed))
            .flex_none()
            .w(s(width))
            .h(s(32.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(s(8.0))
            .px(s(11.0))
            .rounded(radius)
            .text_size(theme.text_size(TextSize::Caption))
            .text_color(hsla(c.text_primary))
            .bg(mix(mix(hsla(c.control), hsla(c.control_hover), hover), pressed_bg, pressed))
            .shadow(shadows)
            .when(!self.disabled, |el| el.cursor_pointer().track_focus(&button_focus).key_context(CONTEXT))
            .role(Role::ComboBox)
            .aria_label(self.name.clone())
            .aria_expanded(open)
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(value))
            .child(
                Glyph::new("chevronDown")
                    .size(12.0)
                    .color(hsla(c.text_secondary))
                    .rotated(-180.0 * list_t.unwrap_or(0.0)),
            )
            .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)));
        if !self.disabled {
            button = track_pointer(button, &pointer_state);
            let show = |ctl: Rc<Ctl>, selected: usize| {
                move |cx: &mut App| {
                    ctl.highlight.update(cx, |h, _| *h = Some(selected));
                    ctl.open.update(cx, |o, cx| {
                        *o = true;
                        cx.notify();
                    });
                }
            };
            let (click, key) = (show(ctl.clone(), self.selected), show(ctl.clone(), self.selected));
            // The press that lands on the button leaves an open list to this click, which closes it.
            let toggle = ctl.clone();
            button = button
                .on_click(move |_, window, cx| {
                    if *toggle.open.read(cx) {
                        toggle.close(window, cx);
                    } else {
                        click(cx);
                    }
                })
                .on_action(move |_: &Activate, _, cx| key(cx));
        }

        let list = list_t.zip(*bounds.read(cx)).map(|(t, b)| {
            let n = self.options.len();
            let height = f32::from(s(n as f32 * ITEM + PAD * 2.0));
            let viewport = f32::from(window.viewport_size().height);
            let scale = theme.tokens().ui_scale;
            let (base_top, flip_above) =
                popup_placement(f32::from(b.top()), f32::from(b.bottom()), height, viewport, scale);
            let slide = s(if flip_above { SLIDE } else { -SLIDE } * (1.0 - t));
            let top = gpui::px(base_top) + slide;
            let mut list = div()
                .id(list_id.clone())
                .track_focus(&list_focus)
                .key_context(OVERLAY)
                .role(Role::ListBox)
                .aria_label(self.name.clone())
                .w(b.size.width)
                .flex()
                .flex_col()
                .p(s(PAD))
                .rounded(theme.radius_window())
                .bg(theme.gradient(&theme.tokens().gradients.popup))
                .shadow(theme.popup_shadows(4.0, 12.0, c.shadow_menu))
                .font_family(theme.font_family())
                .text_size(theme.text_size(TextSize::Caption))
                .text_color(hsla(c.text_primary))
                .opacity(t)
                .children(self.options.iter().enumerate().map(|(i, label)| {
                    let come = entrance.map_or(1.0, |entrance| entrance.at(i));
                    let lit = if current == Some(i) { lit.take() } else { None };
                    let selected = i == self.selected;
                    let (ctl, on_change, current_value) = (ctl.clone(), self.on_change.clone(), self.selected);
                    let hl = highlight.clone();
                    div()
                        .id(ElementId::NamedChild(std::sync::Arc::new(list_id.clone()), format!("option-{i}").into()))
                        .role(Role::ListBoxOption)
                        .aria_label(label.clone())
                        .aria_selected(selected)
                        .when(current == Some(i), |el| el.aria_active_descendant())
                        .h(s(ITEM))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(s(8.0))
                        .px(s(9.0))
                        .rounded(theme.radius_control())
                        .relative()
                        .top(s(-6.0 * (1.0 - come)))
                        .opacity(come)
                        .children(lit)
                        .when(selected, |el| el.bg(hsla(c.subtle)))
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .when(selected, |el| el.font_weight(theme.semibold()))
                                .child(label.clone()),
                        )
                        .when(selected, |el| el.child(Glyph::new("check").size(12.0).color(hsla(c.accent))))
                        .when(open, |el| {
                            el.cursor_pointer()
                                .active(move |s| s.bg(pressed_bg).opacity(PRESSED_OPACITY))
                                .on_hover(move |hovered, _, cx| {
                                    if *hovered {
                                        hl.update(cx, |h, cx| {
                                            *h = Some(i);
                                            cx.notify();
                                        });
                                    }
                                })
                                .on_click(move |_, window, cx| {
                                    ctl.close(window, cx);
                                    if i != current_value
                                        && let Some(f) = &on_change
                                    {
                                        f(i, window, cx);
                                    }
                                })
                        })
                }));
            if open {
                let n = self.options.len();
                let mv = |delta: isize, to: Option<bool>| {
                    let h = highlight.clone();
                    move |_: &mut Window, cx: &mut App| {
                        let next = match to {
                            Some(false) => (n > 0).then_some(0),
                            Some(true) => n.checked_sub(1),
                            None => step(*h.read(cx), n, delta),
                        };
                        h.update(cx, |v, cx| {
                            *v = next;
                            cx.notify();
                        });
                    }
                };
                let (down, up, home, end) = (mv(1, None), mv(-1, None), mv(0, Some(false)), mv(0, Some(true)));
                let closers: Vec<Rc<Ctl>> = (0..4).map(|_| ctl.clone()).collect();
                let [a, b2, c2, d] = <[Rc<Ctl>; 4]>::try_from(closers).ok().expect("four");
                let button_bounds = b;
                let (choose_ctl, on_change, selected) = (ctl.clone(), self.on_change.clone(), self.selected);
                list = list
                    .occlude()
                    .on_action(move |_: &SelectNext, w, cx| down(w, cx))
                    .on_action(move |_: &SelectPrev, w, cx| up(w, cx))
                    .on_action(move |_: &SelectFirst, w, cx| home(w, cx))
                    .on_action(move |_: &SelectLast, w, cx| end(w, cx))
                    .on_action(move |_: &Cancel, w, cx| a.close(w, cx))
                    .on_action(move |_: &FocusNext, w, cx| b2.close(w, cx))
                    .on_action(move |_: &FocusPrev, w, cx| c2.close(w, cx))
                    .on_mouse_down_out(move |_, w, cx| {
                        if !button_bounds.contains(&w.mouse_position()) {
                            d.close(w, cx);
                        }
                    })
                    .on_action(move |_: &Activate, window, cx| {
                        let chosen = *choose_ctl.highlight.read(cx);
                        choose_ctl.close(window, cx);
                        if let (Some(i), Some(f)) = (chosen, &on_change)
                            && i != selected
                        {
                            f(i, window, cx);
                        }
                    });
            }
            deferred(anchored().position(point(b.left(), top)).snap_to_window_with_margin(s(MARGIN)).child(list))
                .with_priority(2)
                .into_any_element()
        });

        div().child(measured(button, &bounds)).children(list.map(|l: AnyElement| l))
    }
}

#[cfg(test)]
mod tests {
    use super::popup_placement;

    #[test]
    fn opens_below_when_space_permits() {
        let (top, flipped) = popup_placement(100.0, 132.0, 168.0, 600.0, 1.0);
        assert!(!flipped);
        assert_eq!(top, 136.0);
    }

    #[test]
    fn flips_above_only_when_overflowing_below_with_more_space_above() {
        let (top, flipped) = popup_placement(500.0, 532.0, 168.0, 600.0, 1.0);
        assert!(flipped);
        assert_eq!(top, 328.0);
    }

    #[test]
    fn stays_below_and_clamps_when_tight_on_both_sides_with_more_space_below() {
        let (top, flipped) = popup_placement(60.0, 92.0, 220.0, 260.0, 1.0);
        assert!(!flipped);
        assert_eq!(top, 32.0);
    }

    #[test]
    fn respects_ui_scale_for_gap_and_margin() {
        let (top, flipped) = popup_placement(100.0, 148.0, 200.0, 800.0, 1.5);
        assert!(!flipped);
        assert_eq!(top, 154.0);
    }
}
