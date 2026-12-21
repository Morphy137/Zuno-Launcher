//! A UI glyph (`Glyph.svelte`): Solar Bold Duotone tinted with the text colour. `on` (selected,
//! active, toggled) lights it up per Personalization › Icons: the Fluent Color version fades in,
//! or, for glyphs without one, the Solar glyph takes the accent and grows 8 %.

use zuno_core::{
    config::IconStyle,
    icons::{self, IconSet},
    tokens::{DurationToken, EasingToken},
};
use zuno_shell::gpui::{
    self, App, ElementId, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Transformation,
    Window, div, img, radians, size, svg,
};

use crate::{
    motion::{Transition, animate, child_id, lerp},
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
}

impl Glyph {
    pub fn new(name: impl Into<SharedString>) -> Self {
        Self { name: name.into(), size: 16.0, on: false, color: None, id: None, rotation: 0.0 }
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
        let style = theme.tokens().icons;
        let colors = &theme.tokens().colors;
        let base = self.color.unwrap_or_else(|| hsla(colors.glyph));
        let accent = hsla(colors.accent_glyph);
        let box_size = theme.px(self.size);
        let swap = icons::has_lit(&self.name) && style != IconStyle::Mono;
        let always_lit = swap && style == IconStyle::Color;
        let on = if always_lit { true } else { self.on };
        let t = match &self.id {
            Some(id) => {
                let transition = Transition::token(cx, DurationToken::Fast, EasingToken::Standard);
                animate(child_id(id, "on"), f32::from(u8::from(on)), transition, window, cx)
            }
            None => f32::from(u8::from(on)),
        };
        let solar = icons::asset_path(IconSet::Solar, &self.name);
        let root = div().flex_none().relative().size(box_size);
        if icons::glyph_look(&self.name, style, false).is_none() {
            return root;
        }
        if swap {
            // Mono fades out growing 14 %; the colour version fades in from 76 %, turning 8°.
            let mono =
                svg().path(solar).absolute().size(box_size).text_color(base).with_transformation(
                    Transformation::scale(size(1.0 + 0.14 * t, 1.0 + 0.14 * t)).with_alpha(1.0 - t),
                );
            let lit_scale = lerp(0.76, 1.0, t);
            let lit_size = box_size * lit_scale;
            let offset = (box_size - lit_size) / 2.0;
            let lit = img(icons::asset_path(IconSet::FluentColor, &self.name))
                .absolute()
                .left(offset)
                .top(offset)
                .size(lit_size)
                .opacity(t);
            return root.when_not_zero(1.0 - t, |r| r.child(mono)).when_not_zero(t, |r| r.child(lit));
        }
        let k = 1.0 + 0.08 * t;
        root.child(
            svg().path(solar).absolute().size(box_size).text_color(mix(base, accent, t)).with_transformation(
                Transformation::scale(size(k, k)).with_rotation(radians(self.rotation.to_radians())),
            ),
        )
    }
}

trait WhenNotZero: Sized {
    fn when_not_zero(self, value: f32, f: impl FnOnce(Self) -> Self) -> Self {
        if value > 0.001 { f(self) } else { self }
    }
}

impl WhenNotZero for gpui::Div {}
