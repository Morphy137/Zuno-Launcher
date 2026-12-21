//! A count or short value on a corner of an icon (rail tiles): a fixed-height pill between a
//! minimum and a maximum width, with tabular digits; longer text is cut with an ellipsis and
//! counts are capped (`99+`, [`zuno_core::tokens::sizes::badge_count`]).

use zuno_core::tokens::{Shadow, sizes::badge};
use zuno_shell::gpui::{
    self, App, Hsla, IntoElement, ParentElement as _, RenderOnce, SharedString, Styled as _, Window, div,
};

use crate::{
    style::Numeric as _,
    theme::{Theme, hsla},
};

#[derive(IntoElement)]
pub struct Badge {
    text: SharedString,
    fill: Option<Hsla>,
    scale: f32,
    text_size: f32,
}

impl Badge {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), fill: None, scale: 1.0, text_size: 10.0 }
    }

    /// A count, capped at `99+`.
    pub fn count(n: usize) -> Self {
        Self::new(zuno_core::tokens::sizes::badge_count(n))
    }

    /// Background (the accent by default).
    pub fn fill(mut self, fill: Hsla) -> Self {
        self.fill = Some(fill);
        self
    }

    /// Scales the whole badge (the tile's hover and press).
    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = scale;
        self
    }

    /// Text size, unscaled px (10 by default).
    pub fn text_size(mut self, size: f32) -> Self {
        self.text_size = size;
        self
    }
}

impl RenderOnce for Badge {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v * self.scale);
        div()
            .flex_none()
            .min_w(s(badge::MIN_WIDTH))
            .max_w(s(badge::MAX_WIDTH))
            .h(s(badge::HEIGHT))
            .px(s(4.0))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(s(badge::HEIGHT / 2.0))
            .bg(self.fill.unwrap_or_else(|| hsla(c.accent)))
            .shadow(vec![theme.shadow(&Shadow { spread: 2.0, ..Shadow::new(0.0, 0.0, 0.0, c.panel) })])
            .text_size(s(self.text_size))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_on_accent))
            .child(div().min_w_0().truncate().numeric().child(self.text))
    }
}
