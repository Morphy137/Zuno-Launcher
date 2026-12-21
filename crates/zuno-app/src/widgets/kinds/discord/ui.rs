//! Drawing pieces shared by the surfaces. The design is drawn for Frost: surfaces and text come
//! from the theme, the blurple and the initials' colours are the widget's own.

use zuno_core::discord::{Mention, Message, Place, Thread, avatar_color, initial, server_color};
use zuno_shell::gpui::{
    AnyElement, App, Background, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, SharedString, Styled as _, div, linear_color_stop, linear_gradient, rgb, svg,
};
use zuno_ui::{Theme, i18n::t, style::Numeric as _, theme::hsla};

use super::feed::Data;
use crate::{
    brand::{self, Brand},
    picture::Shape,
};

pub fn blurple() -> Hsla {
    rgb(0x5865F2).into()
}

/// The header and rail fill.
pub fn blurple_gradient() -> Background {
    linear_gradient(150., linear_color_stop(rgb(0x7983F5), 0.0), linear_color_stop(rgb(0x5865F2), 1.0))
}

pub fn red() -> Hsla {
    rgb(0xEF4444).into()
}

pub fn white() -> Hsla {
    rgb(0xFFFFFF).into()
}

/// The theme at the scale of the surface being drawn.
#[derive(Clone)]
pub struct Paint {
    pub theme: Theme,
    k: f32,
}

impl Paint {
    pub fn new(theme: Theme, k: f32) -> Self {
        Self { theme, k }
    }

    pub fn of(cx: &App) -> Self {
        Self::new(Theme::of(cx).clone(), 1.0)
    }

    pub fn px(&self, value: f32) -> Pixels {
        self.theme.px(value * self.k)
    }

    /// Discord's app icon (the installed app's, else the bundled one) cut to `shape`.
    pub fn app_icon(&self, size: f32, shape: Shape) -> AnyElement {
        brand::icon(Brand::Discord, self.px(size), shape, &self.theme)
    }

    /// A rounded-square slot's corner: `designed` following Personalization › Corners.
    pub fn corner(&self, designed: f32) -> Pixels {
        self.px(self.theme.corners(designed))
    }

    pub fn primary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_primary)
    }

    pub fn secondary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_secondary)
    }

    pub fn tertiary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_tertiary)
    }

    /// The colour rings around badges and overlapping circles cut into.
    pub fn card(&self) -> Hsla {
        hsla(self.theme.tokens().colors.card_solid)
    }

    pub fn ink(&self, alpha: f32) -> Hsla {
        Hsla { a: alpha, ..self.primary() }
    }

    /// The fill of a message bubble.
    pub fn bubble_fill(&self) -> Hsla {
        Hsla { a: if self.theme.is_dark() { 0.28 } else { 0.12 }, ..blurple() }
    }

    pub fn text(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        div()
            .whitespace_nowrap()
            .text_size(self.px(size))
            .line_height(self.px((size * 1.35).round()))
            .text_color(color)
            .child(text.into())
    }

    /// One line, cut with an ellipsis when it does not fit.
    pub fn line(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        self.text(text, size, color).min_w_0().overflow_hidden().text_ellipsis()
    }

    pub fn icon(&self, name: &str, size: f32, color: Hsla) -> AnyElement {
        svg()
            .flex_none()
            .path(zuno_core::icons::style_path(self.theme.tokens().icons, "discord", name))
            .size(self.px(size))
            .text_color(color)
            .into_any_element()
    }

    /// A circle with the person's initial.
    pub fn avatar(&self, who: &str, size: f32) -> Div {
        div()
            .flex_none()
            .size(self.px(size))
            .rounded_full()
            .bg(rgb(avatar_color(who)))
            .flex()
            .items_center()
            .justify_center()
            .child(self.text(initial(who), (size * 0.4).round(), white()).font_weight(FontWeight::BOLD))
    }

    /// The count (or `@`) on a corner, `size` tall, cut out of what is behind it by `ring`.
    pub fn badge(&self, label: impl Into<SharedString>, fill: Hsla, ring: Hsla, size: f32) -> Div {
        div()
            .flex_none()
            .min_w(self.px(size))
            .max_w(self.px(size * 2.0))
            .overflow_hidden()
            .h(self.px(size))
            .px(self.px(3.0))
            .rounded_full()
            .border_2()
            .border_color(ring)
            .bg(fill)
            .flex()
            .items_center()
            .justify_center()
            .child(
                self.text(label, (size * 0.56).round(), white())
                    .numeric()
                    .line_height(self.px(size - 4.0))
                    .font_weight(FontWeight::BOLD),
            )
    }

    /// A server's square with its initial.
    pub fn server_tile(&self, server: &str, size: f32, radius: f32) -> Div {
        div()
            .flex_none()
            .size(self.px(size))
            .rounded(self.px(radius))
            .bg(rgb(server_color(server)))
            .flex()
            .items_center()
            .justify_center()
            .child(self.text(initial(server), (size * 0.5).round().max(8.0), white()).font_weight(FontWeight::BOLD))
    }

    /// The server tile and channel of a thread, or the group's name; `None` for a direct message.
    pub fn place(&self, place: &Place, pill: bool) -> Option<Div> {
        let row = div().flex().flex_none().items_center().gap(self.px(4.0));
        let row = match place {
            Place::Direct => return None,
            Place::Group(name) => row.child(self.text(name.clone(), 10.0, self.tertiary())),
            Place::Channel { server, channel } => {
                let row = if server.is_empty() { row } else { row.child(self.server_tile(server, 14.0, 4.0)) };
                row.child(self.text(format!("# {channel}"), 10.0, self.secondary()))
            }
        };
        Some(if pill { row.px(self.px(5.0)).py(self.px(1.0)).rounded(self.px(6.0)).bg(self.ink(0.045)) } else { row })
    }

    /// A message bubble at most `width` wide. With `blur` the text stays covered until the pointer
    /// is on it (`id` names the hover group).
    pub fn bubble(
        &self,
        id: SharedString,
        text: SharedString,
        size: f32,
        width: f32,
        lines: usize,
        blur: bool,
    ) -> AnyElement {
        let content = div()
            .whitespace_normal()
            .line_clamp(lines)
            .text_ellipsis()
            .text_size(self.px(size))
            .line_height(self.px((size * 1.4).round()))
            .text_color(self.primary())
            .child(text);
        let bubble = div()
            .relative()
            .max_w(self.px(width))
            .px(self.px(10.0))
            .py(self.px(if size > 11.0 { 7.0 } else { 6.0 }))
            .rounded(self.px(11.0))
            .bg(self.bubble_fill());
        if !blur {
            return bubble.child(content).into_any_element();
        }
        bubble
            .group(id.clone())
            .child(content.opacity(0.0).group_hover(id.clone(), |s| s.opacity(1.0)))
            .child(
                div()
                    .absolute()
                    .left(self.px(10.0))
                    .right(self.px(10.0))
                    .top_0()
                    .bottom_0()
                    .flex()
                    .items_center()
                    .group_hover(id, |s| s.opacity(0.0))
                    .child(div().w_full().h(self.px(8.0)).rounded_full().bg(self.ink(0.16))),
            )
            .into_any_element()
    }
}

/// The line a message draws: its text, or what stands in for it.
pub fn line_of(data: &Data, message: &Message, cx: &App) -> SharedString {
    if data.hidden {
        t(cx, "widgets.discord.hidden")
    } else if message.image {
        t(cx, "widgets.discord.sentImage")
    } else if data.settings.show_text {
        message.text.clone().into()
    } else if message.mention != Mention::None {
        t(cx, "widgets.discord.mentioned")
    } else {
        t(cx, "widgets.discord.newMessage")
    }
}

/// The `@` or count badge of a thread.
pub fn thread_badge(paint: &Paint, thread: &Thread, ring: Hsla, size: f32) -> Div {
    if thread.mentioned() {
        paint.badge("@", blurple(), ring, size)
    } else {
        paint.badge(thread.messages.len().to_string(), red(), ring, size)
    }
}
