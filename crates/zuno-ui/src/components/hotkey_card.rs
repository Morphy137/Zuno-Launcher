//! A global shortcut as key chips (`HotkeyCard.svelte`): Ctrl · Alt · Z and an edit button that
//! records a new one. Capturing the keys and validating them belong to the caller, which passes
//! the recording state and, after a refusal, the reason as the description.

use std::rc::Rc;

use zuno_core::tokens::Shadow;
use zuno_shell::gpui::{
    self, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

use super::{Glyph, Handler, SettingCard};
use crate::{
    actions::{Activate, CONTEXT},
    i18n::t,
    motion::{Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, mix, pointer, track_pointer},
    theme::{TextSize, Theme, hsla},
};

#[derive(IntoElement)]
pub struct HotkeyCard {
    id: ElementId,
    title: SharedString,
    description: Option<SharedString>,
    keys: Vec<SharedString>,
    recording: bool,
    error: bool,
    on_edit: Handler,
}

impl HotkeyCard {
    /// `on_edit` starts recording, or stops it when `recording`.
    pub fn new(
        id: impl Into<ElementId>,
        title: impl Into<SharedString>,
        description: Option<SharedString>,
        keys: impl IntoIterator<Item = String>,
        on_edit: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            description,
            keys: keys.into_iter().map(SharedString::from).collect(),
            recording: false,
            error: false,
            on_edit: Rc::new(on_edit),
        }
    }

    pub fn recording(mut self, recording: bool) -> Self {
        self.recording = recording;
        self
    }

    /// The description is the reason the last shortcut was refused.
    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for HotkeyCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let edit_id = child_id(&self.id, "edit");
        let pointer_state = pointer(&edit_id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&edit_id, window, cx);
        let ring = focus_visible(&focus, window);
        let hover = animate(
            child_id(&edit_id, "hover"),
            f32::from(u8::from(p.hovered || self.recording)),
            Transition::hover(cx),
            window,
            cx,
        );
        let pressed =
            animate(child_id(&edit_id, "press"), f32::from(u8::from(p.pressed)), Transition::hover(cx), window, cx);
        let recording_text = t(cx, "settings.hotkey.recording");
        let edit_text = t(cx, "settings.hotkey.edit");
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_control();

        let chip = || {
            div()
                .flex_none()
                .h(s(24.0))
                .flex()
                .items_center()
                .px(s(8.0))
                .rounded(radius)
                .text_size(theme.text_size(TextSize::Caption))
                .bg(hsla(c.control))
        };
        let chips: Vec<_> = if self.recording {
            let mut glow = theme.shadow(&Shadow { spread: 2.0, ..Shadow::new(0.0, 0.0, 0.0, c.accent_glow) });
            glow.blur_radius = px(0.);
            vec![chip().text_color(hsla(c.accent)).shadow(vec![theme.ring(c.accent), glow]).child(recording_text)]
        } else {
            let mut shadows = vec![theme.ring(c.stroke_strong)];
            shadows.extend(theme.shadows(&theme.tokens().shadows.keycap));
            self.keys
                .iter()
                .map(|key| {
                    chip()
                        .font_weight(theme.semibold())
                        .text_color(hsla(c.text_primary))
                        .shadow(shadows.clone())
                        .child(key.clone())
                })
                .collect()
        };
        let label = format!("{edit_text}: {}", self.title);
        let (click, key) = (self.on_edit.clone(), self.on_edit.clone());
        let edit = div()
            .id(edit_id.clone())
            .relative()
            .top(s(pressed))
            .flex_none()
            .size(s(28.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius)
            .cursor_pointer()
            .bg(mix(
                mix(hsla(c.subtle_hover).opacity(0.0), hsla(c.subtle_hover), hover),
                hsla(c.subtle_pressed),
                pressed,
            ))
            .track_focus(&focus)
            .key_context(CONTEXT)
            .role(Role::Button)
            .aria_label(label)
            .child(Glyph::new("edit").size(14.0).on(self.recording).color(hsla(c.text_secondary)))
            .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)))
            .on_click(move |_, window, cx| click(window, cx))
            .on_action(move |_: &Activate, window, cx| key(window, cx));
        let edit = track_pointer(edit, &pointer_state);
        let control = div().flex_none().flex().items_center().gap(s(4.0)).children(chips).child(edit);

        SettingCard::new(self.id.clone(), "keyboard", self.title)
            .when_some(self.description, |card, description| card.description(description))
            .error(self.error)
            .control(control)
    }
}
