//! Buttons. Primary and secondary are the dialog buttons (`.btn` in `SetDialog.svelte`), subtle
//! is a text button, icon is the square glyph button of the hub's title bar (`.square`).

use std::rc::Rc;

use zuno_shell::gpui::{
    self, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::{Glyph, Handler};
use crate::{
    actions::{Activate, CONTEXT},
    motion::{Transition, animate, child_id},
    style::{bounds_state, focus_handle, focus_ring, focus_visible, measured_anchor, mix, pointer, track_pointer},
    theme::{TextSize, Theme, hsla},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonVariant {
    /// Accent gradient, semibold: the default action of a dialog.
    Primary,
    /// Card-coloured with a strong stroke.
    Secondary,
    /// Text only until hovered.
    Subtle,
    /// A 34 px square with a glyph; `on` raises it onto a card.
    Icon,
    /// Filled with the danger colour: confirming a deletion or a reset.
    Destructive,
}

#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    variant: ButtonVariant,
    label: Option<SharedString>,
    glyph: Option<SharedString>,
    accessible_label: Option<SharedString>,
    disabled: bool,
    on: bool,
    wide: bool,
    square: bool,
    danger: bool,
    caption: bool,
    on_click: Option<Handler>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>, variant: ButtonVariant) -> Self {
        Self {
            id: id.into(),
            variant,
            label: None,
            glyph: None,
            accessible_label: None,
            disabled: false,
            on: false,
            wide: false,
            square: false,
            danger: false,
            caption: false,
            on_click: None,
        }
    }

    pub fn primary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, ButtonVariant::Primary).label(label)
    }

    pub fn secondary(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, ButtonVariant::Secondary).label(label)
    }

    pub fn subtle(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, ButtonVariant::Subtle).label(label)
    }

    /// `name` is the accessible name (and tooltip text when the caller adds one).
    pub fn icon(id: impl Into<ElementId>, glyph: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self::new(id, ButtonVariant::Icon).glyph(glyph).accessible_label(name)
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn glyph(mut self, glyph: impl Into<SharedString>) -> Self {
        self.glyph = Some(glyph.into());
        self
    }

    /// Accessible name when it differs from the label (always set it for glyph-only buttons).
    pub fn accessible_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessible_label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Toggled (icon buttons): raised onto a card, glyph lit.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// Fills the row (`flex: 1`).
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// `.btn.square`: a 32 px square (glyph only), with the variant's surface.
    pub fn square(mut self) -> Self {
        self.square = true;
        self
    }

    /// Danger-coloured text (secondary buttons that remove something).
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Caption-sized text (the buttons of setting cards).
    pub fn caption(mut self) -> Self {
        self.caption = true;
        self
    }

    pub fn destructive(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self::new(id, ButtonVariant::Destructive).label(label)
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let bounds = bounds_state(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let active = !self.disabled;
        let hover = animate(
            child_id(&id, "hover"),
            f32::from(u8::from(active && p.hovered)),
            Transition::hover(cx),
            window,
            cx,
        );
        let pressed = animate(
            child_id(&id, "press"),
            f32::from(u8::from(active && p.pressed)),
            Transition::hover(cx),
            window,
            cx,
        );

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = &theme.tokens().shadows;
        let radius = theme.radius_control();
        let label = self.label.clone();
        let accessible = self.accessible_label.clone().or_else(|| label.clone()).unwrap_or_default();

        let mut el = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .when(active, |el| el.track_focus(&focus).key_context(CONTEXT))
            .role(Role::Button)
            .aria_label(accessible)
            .flex()
            .items_center()
            .justify_center()
            .gap(theme.px(6.0))
            .rounded(radius)
            .text_size(theme.text_size(if self.caption { TextSize::Caption } else { TextSize::Control }))
            .when(self.wide, |el| el.flex_1())
            .when(self.disabled, |el| el.opacity(if self.variant == ButtonVariant::Primary { 0.5 } else { 0.45 }));

        let glyph_color;
        match self.variant {
            ButtonVariant::Primary => {
                glyph_color = hsla(c.text_on_accent);
                el = el
                    .h(theme.px(32.0))
                    .px(theme.px(14.0))
                    .font_weight(theme.semibold())
                    .text_color(glyph_color)
                    .bg(theme.gradient(&theme.tokens().gradients.accent))
                    .shadow(theme.shadows(&s.toggle))
                    // `filter: brightness(1.08)` on hover, a shade while pressed.
                    .child(div().absolute().inset_0().rounded(radius).bg(gpui::white().opacity(0.08 * hover)))
                    .child(div().absolute().inset_0().rounded(radius).bg(gpui::black().opacity(0.14 * pressed)));
            }
            ButtonVariant::Destructive => {
                glyph_color = hsla(c.text_on_accent);
                el = el
                    .h(theme.px(32.0))
                    .px(theme.px(14.0))
                    .text_color(glyph_color)
                    .bg(hsla(c.danger).opacity(1.0 - 0.1 * hover - 0.1 * pressed));
            }
            ButtonVariant::Secondary => {
                glyph_color = hsla(if self.danger { c.danger } else { c.text_primary });
                let mut shadows = vec![theme.ring(c.stroke_strong)];
                shadows.extend(theme.shadows(&s.control));
                el = el
                    .h(theme.px(32.0))
                    .px(theme.px(14.0))
                    .text_color(glyph_color)
                    .bg(mix(mix(hsla(c.control), hsla(c.control_hover), hover), hsla(c.subtle_pressed), pressed))
                    .shadow(shadows);
            }
            ButtonVariant::Subtle => {
                glyph_color = hsla(c.text_primary);
                let rest = hsla(c.subtle_hover).opacity(0.0);
                let bg = mix(mix(rest, hsla(c.subtle_hover), hover), hsla(c.subtle_pressed), pressed);
                el = el.h(theme.px(32.0)).px(theme.px(12.0)).text_color(glyph_color).bg(bg);
            }
            ButtonVariant::Icon => {
                glyph_color = hsla(c.glyph);
                let rest = if self.on { hsla(c.card) } else { hsla(c.subtle_hover).opacity(0.0) };
                let hovered = if self.on { hsla(c.card) } else { hsla(c.subtle_hover) };
                let bg = if self.on {
                    mix(rest, hovered, hover)
                } else {
                    mix(mix(rest, hovered, hover), hsla(c.subtle_pressed), pressed)
                };
                el = el.size(theme.px(34.0)).text_color(glyph_color).bg(bg).when(self.on, |el| {
                    let mut shadows = vec![theme.ring(c.stroke)];
                    shadows.extend(theme.shadows(&s.card));
                    el.shadow(shadows)
                });
            }
        }
        // It gives under the pointer.
        el = el.top(theme.px(pressed));
        if self.square {
            el = el.w(theme.px(32.0)).px_0();
            if self.variant == ButtonVariant::Icon {
                el = el.h(theme.px(32.0));
            }
        }

        if let Some(glyph) = self.glyph.clone() {
            el = el.child(Glyph::new(glyph).size(16.0).on(self.on).color(glyph_color).animated(child_id(&id, "glyph")));
        }
        if let Some(label) = label {
            el = el.child(div().whitespace_nowrap().child(label));
        }
        if ring {
            el = el.child(focus_ring(theme, radius, if self.variant == ButtonVariant::Icon { 1.0 } else { 2.0 }));
        }
        let el = if active {
            let el = track_pointer(el, &pointer_state).cursor_pointer();
            match self.on_click {
                Some(handler) => {
                    let on_key = handler.clone();
                    el.on_click(move |_, window, cx| handler(window, cx))
                        .on_action(move |_: &Activate, window, cx| on_key(window, cx))
                }
                None => el,
            }
        } else {
            el
        };
        measured_anchor(&id, el, &bounds, window)
            .flex()
            .when(self.wide, |el| el.flex_1())
            .when(!self.wide, |el| el.flex_none())
    }
}
