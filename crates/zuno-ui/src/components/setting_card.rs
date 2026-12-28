//! Windows 11 settings card (`SettingCard.svelte`, 48 or 60 px): glyph, title and description, and a
//! trailing control. With `on_click` the whole card is a button (drill-in cards).

use std::rc::Rc;

use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{Glyph, Handler};
use crate::{
    actions::{Activate, CONTEXT},
    motion::{Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, mix, pointer, track_pointer},
    theme::{TextSize, Theme, hsla},
};

#[derive(IntoElement)]
pub struct SettingCard {
    id: ElementId,
    glyph: SharedString,
    title: SharedString,
    description: Option<SharedString>,
    description_opacity: f32,
    error: bool,
    attached: bool,
    control: Option<AnyElement>,
    on_click: Option<Handler>,
}

impl SettingCard {
    pub fn new(id: impl Into<ElementId>, glyph: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            glyph: glyph.into(),
            title: title.into(),
            description: None,
            description_opacity: 1.0,
            error: false,
            attached: false,
            control: None,
            on_click: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// For a description that is being replaced (`motion::swap`).
    pub fn description_opacity(mut self, opacity: f32) -> Self {
        self.description_opacity = opacity;
        self
    }

    /// Shows the description as an error (announced as an alert).
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    /// Square bottom corners: a list or panel hangs below the card.
    pub fn attached(mut self) -> Self {
        self.attached = true;
        self
    }

    /// The trailing control (toggle, dropdown, button…).
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SettingCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let clickable = self.on_click.is_some();
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = clickable && focus_visible(&focus, window);
        let hover = animate(
            child_id(&id, "hover"),
            f32::from(u8::from(clickable && p.hovered)),
            Transition::hover(cx),
            window,
            cx,
        );
        let pressed = animate(
            child_id(&id, "press"),
            f32::from(u8::from(clickable && p.pressed)),
            Transition::hover(cx),
            window,
            cx,
        );

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_control();
        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.shadows(&theme.tokens().shadows.setting_card));
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s(1.0))
            .child(
                div()
                    .text_size(theme.text_size(TextSize::Control))
                    .line_height(s(18.0))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(self.title.clone()),
            )
            .when_some(self.description.clone(), |el, d| {
                el.child(
                    div()
                        .id(child_id(&id, "description"))
                        .when(self.error, |el| el.role(Role::Alert))
                        .text_size(theme.text_size(TextSize::Small))
                        .line_height(s(15.0))
                        .text_color(hsla(if self.error { c.danger } else { c.text_secondary }))
                        .opacity(self.description_opacity)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(d),
                )
            });
        // Hover paints the top colour over the whole card (`linear-gradient(top, top)`).
        let gradients = &theme.tokens().gradients;
        let mut card = div()
            .id(id.clone())
            .relative()
            .top(s(pressed))
            .w_full()
            .h(s(if self.description.is_some() { 60.0 } else { 48.0 }))
            .flex_none()
            .flex()
            .items_center()
            .gap(s(14.0))
            .px(s(16.0))
            .rounded(radius)
            .when(self.attached, |el| el.rounded_bl(px(0.)).rounded_br(px(0.)))
            .text_color(hsla(c.text_primary))
            .bg(theme.gradient(&gradients.card))
            .shadow(shadows)
            .when(hover > 0.001 || pressed > 0.001, |el| {
                let wash = mix(hsla(c.card_top).opacity(0.0), hsla(c.card_top), hover);
                let overlay = mix(wash, hsla(c.subtle_pressed), pressed);
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .when(self.attached, |el| el.rounded_bl(px(0.)).rounded_br(px(0.)))
                        .bg(overlay),
                )
            })
            .child(Glyph::new(self.glyph.clone()).size(18.0).color(hsla(c.glyph)))
            .child(text)
            .children(self.control)
            .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)));
        if let Some(handler) = self.on_click {
            let key = handler.clone();
            card = track_pointer(card, &pointer_state)
                .cursor_pointer()
                .track_focus(&focus)
                .key_context(CONTEXT)
                .role(Role::Button)
                .aria_label(self.title.clone())
                .on_click(move |_, window, cx| handler(window, cx))
                .on_action(move |_: &Activate, window, cx| key(window, cx));
        } else {
            card = card.role(Role::Group).aria_label(self.title.clone());
        }
        card
    }
}
