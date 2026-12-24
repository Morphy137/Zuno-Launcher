//! Theme-tinted interface glyphs, with accent feedback for active states.

use zuno_core::{
    config::IconStyle,
    icons,
    tokens::{DurationToken, EasingToken},
};
use zuno_shell::gpui::{
    self, App, ElementId, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Transformation,
    Window, div, radians, svg,
};

use crate::{
    motion::{Transition, animate, child_id},
    style::mix,
    theme::{Theme, hsla},
};

#[derive(IntoElement)]
pub struct Glyph {
    name: SharedString,
    size: f32,
    on: bool,
    color: Option<Hsla>,
    id: Option<ElementId>,
    rotation: f32,
    style: Option<IconStyle>,
}

impl Glyph {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self { name: name.into(), size: 16.0, on: false, color: None, id: None, rotation: 0.0, style: None }
    }

    pub fn style(mut self, style: IconStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Logical px before the interface scale.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// Ink colour; defaults to the theme's `glyph`.
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// Turned by `degrees` (clockwise), e.g. a chevron.
    pub fn rotated(mut self, degrees: f32) -> Self {
        self.rotation = degrees;
        self
    }

    /// Animates the `on` change under `id` (static without one).
    pub fn animated(mut self, id: impl Into<ElementId>) -> Self {
        self.id = Some(id.into());
        self
    }
}

impl RenderOnce for Glyph {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::for_window(window, cx);
        let style = self.style.unwrap_or(theme.tokens().icons);
        let colors = &theme.tokens().colors;
        let base = self.color.unwrap_or_else(|| hsla(colors.glyph));
        let accent = hsla(colors.accent_glyph);
        let box_size = theme.px(self.size);
        let on = self.on;
        let t = match &self.id {
            Some(id) => {
                let transition = Transition::token(cx, DurationToken::Fast, EasingToken::Standard);
                animate(child_id(id, "on"), f32::from(u8::from(on)), transition, window, cx)
            }
            None => f32::from(u8::from(on)),
        };
        let path = icons::style_path(style, "solar", &self.name);
        let root = div().flex_none().relative().size(box_size);
        // Rasterize at the animated size instead of scaling the atlas sprite into its neighbors.
        let glyph_size = box_size * (1.0 + 0.08 * t);
        let offset = (box_size - glyph_size) / 2.0;
        root.child(
            svg()
                .path(path)
                .absolute()
                .left(offset)
                .top(offset)
                .size(glyph_size)
                .text_color(mix(base, accent, t))
                .with_transformation(Transformation::rotate(radians(self.rotation.to_radians()))),
        )
    }
}
