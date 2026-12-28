//! A collapsible hub section (`Section.svelte`): a header button with a turning chevron and the
//! title (plus a hint while collapsed), and a body that folds its height smoothly.

use std::rc::Rc;

use zuno_core::tokens::{DurationToken, EasingToken};
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};

use super::{Glyph, Handler};
use crate::{
    actions::{Activate, CONTEXT},
    i18n::t_with,
    motion::{Transition, animate, child_id, lerp},
    style::{
        PRESSED_OPACITY, bounds_state, focus_handle, focus_ring, focus_visible, measured, mix, pointer, track_pointer,
    },
    theme::{TextSize, Theme, hsla},
};

#[derive(IntoElement)]
pub struct Section {
    id: ElementId,
    title: SharedString,
    collapsed: bool,
    hint: Option<SharedString>,
    aside: Option<AnyElement>,
    children: Vec<AnyElement>,
    on_toggle: Option<Handler>,
}

impl Section {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>, collapsed: bool) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            collapsed,
            hint: None,
            aside: None,
            children: Vec::new(),
            on_toggle: None,
        }
    }

    /// Shown after the title while collapsed (e.g. an item count).
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Trailing header content (buttons).
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Rc::new(handler));
        self
    }
}

impl gpui::ParentElement for Section {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Section {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let open = !self.collapsed;
        let interactive = self.on_toggle.is_some();
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = interactive && focus_visible(&focus, window);
        let hover = animate(
            child_id(&id, "hover"),
            f32::from(u8::from(interactive && p.hovered)),
            Transition::hover(cx),
            window,
            cx,
        );
        let chevron = animate(child_id(&id, "chevron"), f32::from(u8::from(open)), Transition::enter(cx), window, cx);
        // Opening eases the height smoothly; closing is quicker on the standard curve and fades faster.
        let (fold_t, fade_t) = if open {
            (Transition::enter(cx), Transition::token(cx, DurationToken::Fast, EasingToken::Standard))
        } else {
            (Transition::token(cx, DurationToken::Fast, EasingToken::Standard), Transition::exit(cx))
        };
        let fold = animate(child_id(&id, "fold"), f32::from(u8::from(open)), fold_t, window, cx);
        let fade = animate(child_id(&id, "fade"), f32::from(u8::from(open)), fade_t, window, cx);
        let body_bounds = bounds_state(&child_id(&id, "body"), window, cx);
        let label = t_with(cx, if open { "section.collapse" } else { "section.expand" }, &[("name", &self.title)]);

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let pressed_bg = hsla(c.subtle_pressed);
        let mut toggle = div()
            .id(id.clone())
            .relative()
            .flex_1()
            .min_w_0()
            .h(s(19.0))
            .flex()
            .items_center()
            .gap(s(6.0))
            .rounded(theme.radius_control())
            .bg(mix(hsla(c.subtle_hover).opacity(0.0), hsla(c.subtle_hover), hover))
            .child(
                Glyph::new("chevronDown")
                    .size(12.0)
                    .color(mix(hsla(c.text_secondary), hsla(c.text_primary), hover))
                    .rotated(lerp(-90.0, 0.0, chevron)),
            )
            .child(
                div()
                    .text_size(theme.text_size(TextSize::Body))
                    .font_weight(theme.semibold())
                    .text_color(hsla(c.text_primary))
                    .whitespace_nowrap()
                    .child(self.title.clone()),
            )
            .when_some(self.hint.filter(|_| !open), |el, hint| {
                el.child(
                    div()
                        .ml(s(2.0))
                        .text_size(theme.text_size(TextSize::Caption))
                        .text_color(hsla(c.text_tertiary))
                        .whitespace_nowrap()
                        .child(hint),
                )
            })
            .when(ring, |el| el.child(focus_ring(theme, theme.radius_control(), 2.0)));
        if let Some(handler) = self.on_toggle {
            let key = handler.clone();
            toggle = track_pointer(toggle, &pointer_state)
                .cursor_pointer()
                .active(move |s| s.bg(pressed_bg).opacity(PRESSED_OPACITY))
                .track_focus(&focus)
                .key_context(CONTEXT)
                .role(Role::Button)
                .aria_label(label)
                .aria_expanded(open)
                .on_click(move |_, window, cx| handler(window, cx))
                .on_action(move |_: &Activate, window, cx| key(window, cx));
        }
        let header = div()
            .flex()
            .items_center()
            .px(s(4.0))
            .text_color(hsla(c.text_secondary))
            .text_size(theme.text_size(TextSize::Caption))
            .child(toggle)
            .children(self.aside);

        // The body stays out of the tree (and out of the tab order) once folded away. Its 12 px
        // gap lives inside the clip, so a collapsed section leaves no gap behind.
        let folded = !open && fold <= 0.001 && fade <= 0.001;
        let measured_height = body_bounds.read(cx).map(|b| b.size.height);
        let settled_open = open && fold >= 0.999;
        let body = (!folded).then(|| {
            let content = div()
                .flex()
                .flex_col()
                .flex_none()
                .pt(s(12.0))
                .relative()
                .top(s(-6.0 * (1.0 - fold)))
                .children(self.children);
            let clip = div().overflow_hidden().opacity(fade).child(measured(content, &body_bounds));
            match (settled_open, measured_height) {
                (true, _) => clip,
                (false, Some(h)) => clip.h(h * fold.max(0.0)),
                // Not measured yet: lay it out once at full height, invisibly, then fold from there.
                (false, None) => {
                    crate::motion::frame(window, cx);
                    clip.h(gpui::px(0.))
                }
            }
        });
        div().flex().flex_col().child(header).children(body)
    }
}
