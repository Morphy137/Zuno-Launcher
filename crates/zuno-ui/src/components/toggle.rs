//! Windows 11 toggle switch (`Toggle.svelte`, 40 × 20). With a label it shows "On"/"Off" on its
//! left, as in the setting cards.

use std::rc::Rc;

use zuno_shell::gpui::{
    self, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, prelude::FluentBuilder as _,
};

use crate::{
    actions::{Activate, CONTEXT},
    i18n::t,
    motion::{Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, mix, pointer, track_pointer},
    theme::{TextSize, Theme, hsla},
};

type OnChange = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    checked: bool,
    name: SharedString,
    label: bool,
    decorative: bool,
    on_change: Option<OnChange>,
}

impl Toggle {
    /// `name` is the accessible name.
    pub fn new(id: impl Into<ElementId>, checked: bool, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), checked, name: name.into(), label: false, decorative: false, on_change: None }
    }

    /// Shows "On"/"Off" beside the switch.
    pub fn label(mut self) -> Self {
        self.label = true;
        self
    }

    /// Only draws the switch: no focus, role or clicks (the row around it is the switch).
    pub fn decorative(mut self) -> Self {
        self.decorative = true;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let on = animate(child_id(&id, "on"), f32::from(u8::from(self.checked)), Transition::spring(cx), window, cx);
        let fill = animate(child_id(&id, "fill"), f32::from(u8::from(self.checked)), Transition::enter(cx), window, cx);
        let grow = animate(child_id(&id, "grow"), f32::from(u8::from(p.hovered)), Transition::enter(cx), window, cx);
        let stretch =
            animate(child_id(&id, "stretch"), f32::from(u8::from(p.pressed)), Transition::hover(cx), window, cx);
        let state_text = self.label.then(|| t(cx, if self.checked { "settings.on" } else { "settings.off" }));

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        // Knob: 12 px, 15 px wide while pressed (sliding 17 instead of 20 when on, so it grows
        // towards the middle), scaled 1.167 around its centre while hovered.
        let base_w = 12.0 + 3.0 * stretch;
        let k = 1.0 + 0.167 * grow;
        let (knob_w, knob_h) = (base_w * k, 12.0 * k);
        let left = 4.0 + (20.0 - 3.0 * stretch) * on - (knob_w - base_w) / 2.0;
        let top = 4.0 - (knob_h - 12.0) / 2.0;

        let track = div()
            .relative()
            .w(s(40.0))
            .h(s(20.0))
            .rounded(s(10.0))
            .bg(hsla(c.subtle))
            .shadow(vec![theme.ring(c.toggle_off_knob)])
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(s(10.0))
                    .bg(theme.gradient(&theme.tokens().gradients.accent))
                    .shadow(theme.shadows(&theme.tokens().shadows.toggle))
                    .opacity(fill),
            )
            .child(
                div().absolute().left(s(left)).top(s(top)).w(s(knob_w)).h(s(knob_h)).rounded(s(knob_h / 2.0)).bg(mix(
                    hsla(c.toggle_off_knob),
                    hsla(c.text_on_accent),
                    fill,
                )),
            );

        if self.decorative {
            return div().flex_none().child(track);
        }

        let mut switch = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .cursor_pointer()
            .track_focus(&focus)
            .key_context(CONTEXT)
            .role(Role::Switch)
            .aria_label(self.name.clone())
            .aria_toggled(if self.checked { Toggled::True } else { Toggled::False })
            .rounded(s(10.0))
            .child(track)
            .when(ring, |el| el.child(focus_ring(theme, s(10.0), 2.0)));
        switch = track_pointer(switch, &pointer_state);
        if let Some(handler) = self.on_change {
            let (checked, key) = (self.checked, handler.clone());
            switch = switch
                .on_click(move |_, window, cx| handler(!checked, window, cx))
                .on_action(move |_: &Activate, window, cx| key(!checked, window, cx));
        }

        div()
            .flex()
            .items_center()
            .gap(s(10.0))
            .when_some(state_text, |el, text| {
                el.child(
                    div().text_size(theme.text_size(TextSize::Caption)).text_color(hsla(c.text_primary)).child(text),
                )
            })
            .child(switch)
    }
}
