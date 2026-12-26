//! The box of a check box: its fill and its tick grow in and out.

use zuno_shell::gpui::{
    self, App, ElementId, IntoElement, ParentElement as _, RenderOnce, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::Glyph;
use crate::{
    motion::{Transition, animate, child_id},
    style::mix,
    theme::{Theme, hsla},
};

#[derive(IntoElement)]
pub struct Tick {
    id: ElementId,
    on: bool,
    size: f32,
}

impl Tick {
    /// `id` of the check box it belongs to.
    pub fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self { id: id.into(), on, size: 16.0 }
    }

    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for Tick {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let on = animate(child_id(&self.id, "tick"), f32::from(u8::from(self.on)), Transition::enter(cx), window, cx);
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        div()
            .flex_none()
            .size(s(self.size))
            .flex()
            .items_center()
            .justify_center()
            .rounded(s(self.size / 4.0))
            .bg(mix(hsla(c.control), hsla(c.accent), on))
            .shadow(vec![theme.ring(c.accent.mix(on, c.stroke_strong))])
            .when(on > 0.05, |el| {
                let tick = Glyph::new("check").size(self.size * 0.75 * (0.5 + 0.5 * on));
                el.child(tick.color(hsla(c.text_on_accent).opacity(on)))
            })
    }
}
