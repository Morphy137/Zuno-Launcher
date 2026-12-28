//! The header of a drill-in Settings page ("Settings · <Kind>" in the design): a small
//! breadcrumb that leads back, the title, a one-line description and, on the right, the page's
//! options card. Narrow windows wrap the options under the text.

use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::{Glyph, Handler};
use crate::{
    actions::{Activate, CONTEXT},
    motion::{Transition, animate, child_id},
    style::{PRESSED_OPACITY, focus_handle, focus_ring, focus_visible, mix, pointer, track_pointer},
    theme::{TextSize, Theme, hsla},
};

#[derive(IntoElement)]
pub struct PageHeader {
    id: ElementId,
    parent: SharedString,
    back_label: SharedString,
    title: SharedString,
    description: SharedString,
    options: Option<AnyElement>,
    actions: Option<AnyElement>,
    on_back: Option<Handler>,
}

impl PageHeader {
    /// `parent` is the breadcrumb that leads back (named `back_label` for screen readers).
    pub fn new(
        id: impl Into<ElementId>,
        parent: impl Into<SharedString>,
        back_label: impl Into<SharedString>,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            parent: parent.into(),
            back_label: back_label.into(),
            title: title.into(),
            description: description.into(),
            options: None,
            actions: None,
            on_back: None,
        }
    }

    pub fn on_back(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_back = Some(std::rc::Rc::new(handler));
        self
    }

    /// The card of widget-wide options, drawn on the right.
    pub fn options(mut self, options: impl IntoElement) -> Self {
        self.options = Some(options.into_any_element());
        self
    }

    /// Compact actions aligned to the top-right of the header (alongside the breadcrumb).
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }
}

impl RenderOnce for PageHeader {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let clickable = self.on_back.is_some();
        let ring = clickable && focus_visible(&focus, window);
        let hover = animate(
            child_id(&id, "hover"),
            f32::from(u8::from(clickable && p.hovered)),
            Transition::hover(cx),
            window,
            cx,
        );
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let small = theme.text_size(TextSize::Small);
        let radius = theme.radius_control();

        let mut crumb = div()
            .id(id.clone())
            .relative()
            .rounded(radius)
            .text_color(mix(hsla(c.text_tertiary), hsla(c.text_primary), hover))
            .child(self.parent.clone())
            .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)));
        if let Some(back) = self.on_back {
            let key = back.clone();
            crumb = track_pointer(
                crumb
                    .cursor_pointer()
                    .active(|s| s.opacity(PRESSED_OPACITY))
                    .role(Role::Button)
                    .aria_label(self.back_label.clone())
                    .track_focus(&focus)
                    .key_context(CONTEXT),
                &pointer_state,
            )
            .on_click(move |_, window, cx| back(window, cx))
            .on_action(move |_: &Activate, window, cx| key(window, cx));
        }
        let mut breadcrumb = Some(
            div()
                .flex()
                .items_center()
                .gap(s(6.0))
                .text_size(small)
                .child(crumb)
                .child(Glyph::new("chevronRight").size(10.0).color(hsla(c.text_tertiary)))
                .child(
                    div().font_weight(theme.semibold()).text_color(hsla(c.text_secondary)).child(self.title.clone()),
                ),
        );
        let top_bar = self.actions.map(|actions| {
            div().flex().items_center().justify_between().gap(s(12.0)).children(breadcrumb.take()).child(actions)
        });
        let text = div()
            .flex()
            .flex_col()
            .gap(s(2.0))
            .children(breadcrumb)
            .child(
                div()
                    .text_size(theme.text_size(TextSize::Subtitle))
                    .line_height(s(27.0))
                    .font_weight(theme.semibold())
                    .child(self.title),
            )
            .child(div().text_size(small).text_color(hsla(c.text_secondary)).child(self.description));
        let main =
            div().flex().flex_wrap().items_end().justify_between().gap(s(12.0)).child(text).children(self.options);
        if let Some(top_bar) = top_bar {
            div().flex().flex_col().gap(s(6.0)).mb(s(12.0)).child(top_bar).child(main)
        } else {
            main.mb(s(12.0))
        }
    }
}
