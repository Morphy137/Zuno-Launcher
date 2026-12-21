//! The note under a settings page (`.info` in `SettingsView.svelte`): what happened, or what to
//! know. Announced as a status.

use zuno_shell::gpui::{
    self, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};

use super::Glyph;
use crate::theme::{TextSize, Theme, hsla};

#[derive(IntoElement)]
pub struct InfoBar {
    id: ElementId,
    text: SharedString,
    error: bool,
}

impl InfoBar {
    pub fn new(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Self {
        Self { id: id.into(), text: text.into(), error: false }
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }
}

impl RenderOnce for InfoBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.shadows(&theme.tokens().shadows.card));
        div()
            .id(self.id)
            .role(Role::Status)
            .aria_label(self.text.clone())
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .gap(s(10.0))
            .px(s(14.0))
            .py(s(10.0))
            .rounded(theme.radius_control())
            .bg(hsla(c.card_subtle))
            .shadow(shadows)
            .text_size(theme.text_size(TextSize::Small))
            .line_height(s(15.0))
            .text_color(hsla(c.text_secondary))
            .child(Glyph::new("info").size(16.0).color(hsla(if self.error { c.danger } else { c.accent_glyph })))
            .child(div().flex_1().min_w_0().child(self.text))
    }
}
