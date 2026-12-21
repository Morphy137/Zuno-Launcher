//! Tooltips and small labels: a popup-coloured chip with caption text.

use zuno_shell::gpui::{
    self, AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Window, div,
};

use crate::theme::{TextSize, Theme, hsla};

pub struct Tooltip {
    text: SharedString,
}

impl Tooltip {
    /// For `.tooltip(Tooltip::text(…))` on an interactive element.
    pub fn text(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        let text = text.into();
        move |_, cx| cx.new(|_| Tooltip { text: text.clone() }).into()
    }
}

impl Render for Tooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        Label::new(self.text.clone()).render_chip(Theme::for_window(window, cx))
    }
}

/// The chip itself, for labels drawn in place (dock names, badges).
#[derive(IntoElement)]
pub struct Label {
    text: SharedString,
}

impl Label {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into() }
    }

    fn render_chip(self, theme: &Theme) -> gpui::Div {
        let c = &theme.tokens().colors;
        div()
            .font_family(theme.font_family())
            .text_size(theme.text_size(TextSize::Caption))
            .text_color(hsla(c.text_primary))
            .px(theme.px(8.0))
            .py(theme.px(4.0))
            .rounded(theme.radius_control())
            .bg(theme.gradient(&theme.tokens().gradients.popup))
            .shadow(theme.popup_shadows(2.0, 8.0, c.shadow_tooltip))
            .whitespace_nowrap()
            .child(self.text)
    }
}

impl gpui::RenderOnce for Label {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.render_chip(Theme::for_window(window, cx))
    }
}
