//! Modal dialog (the Settings and set dialogs): a scrim over the window and a panel that rises
//! and fades in; Esc or a click on the scrim closes it and Tab stays inside it. Render it as a
//! child of the surface's root element so the scrim covers the whole window.

use std::rc::Rc;

use zuno_core::tokens::Shadow;
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, deferred, div,
    prelude::FluentBuilder as _,
};

use super::Handler;
use crate::{
    actions::{Cancel, FocusNext, FocusPrev, OVERLAY},
    style::{focus_handle, just_opened, presence},
    theme::{TextSize, Theme, hsla},
};

/// Tab cycling gives up after this many stops (a dialog without focusable content).
const MAX_TAB_STOPS: usize = 64;

#[derive(IntoElement)]
pub struct Dialog {
    id: ElementId,
    open: bool,
    title: SharedString,
    description: Option<SharedString>,
    width: f32,
    children: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    on_close: Handler,
}

impl Dialog {
    /// Keep rendering it while closed so it can play its exit.
    pub fn new(
        id: impl Into<ElementId>,
        open: bool,
        title: impl Into<SharedString>,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            open,
            title: title.into(),
            description: None,
            width: 340.0,
            children: Vec::new(),
            actions: Vec::new(),
            on_close: Rc::new(on_close),
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// The footer buttons, default action last.
    pub fn actions(mut self, actions: impl IntoIterator<Item = AnyElement>) -> Self {
        self.actions.extend(actions);
        self
    }
}

impl gpui::ParentElement for Dialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Dialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let focus = focus_handle(&id, window, cx);
        if just_opened(&id, self.open, window, cx) {
            let focus = focus.clone();
            window.defer(cx, move |window, cx| {
                focus.focus(window, cx);
                window.focus_next(cx);
            });
        }
        let Some(t) = presence(&id, self.open, window, cx) else {
            return div().into_any_element();
        };
        let theme = Theme::of(cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);

        let body = div()
            .pt(s(20.0))
            .px(s(20.0))
            .pb(s(16.0))
            .child(
                div()
                    .mb(s(8.0))
                    .text_size(theme.text_size(TextSize::Body))
                    .font_weight(theme.semibold())
                    .child(self.title.clone()),
            )
            .when_some(self.description, |el, d| {
                el.child(
                    div()
                        .text_size(theme.text_size(TextSize::Caption))
                        .line_height(s(17.0))
                        .text_color(hsla(c.text_secondary))
                        .child(d),
                )
            })
            .children(self.children);
        let footer = (!self.actions.is_empty()).then(|| {
            div()
                .flex()
                .gap(s(8.0))
                .px(s(20.0))
                .py(s(16.0))
                .bg(hsla(c.panel))
                .shadow(vec![theme.shadow(&Shadow::inset(0.0, 1.0, 0.0, c.stroke))])
                .children(self.actions)
        });
        let mut panel = div()
            .id(id.clone())
            .track_focus(&focus)
            .key_context(OVERLAY)
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .relative()
            .top(s(6.0 * (1.0 - t)))
            .w(s(self.width))
            .overflow_hidden()
            .rounded(theme.radius_window())
            .bg(theme.gradient(&theme.tokens().gradients.popup))
            .shadow(theme.popup_shadows(6.0, 18.0, c.shadow_popup))
            .text_color(hsla(c.text_primary))
            .child(body)
            .children(footer);
        if self.open {
            let (esc, trap_next, trap_prev) = (self.on_close.clone(), focus.clone(), focus.clone());
            panel = panel
                .occlude()
                // A click inside must not reach the scrim.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_action(move |_: &Cancel, window, cx| esc(window, cx))
                .on_action(move |_: &FocusNext, window, cx| {
                    for _ in 0..MAX_TAB_STOPS {
                        window.focus_next(cx);
                        if trap_next.contains_focused(window, cx) && !trap_next.is_focused(window) {
                            break;
                        }
                    }
                })
                .on_action(move |_: &FocusPrev, window, cx| {
                    for _ in 0..MAX_TAB_STOPS {
                        window.focus_prev(cx);
                        if trap_prev.contains_focused(window, cx) && !trap_prev.is_focused(window) {
                            break;
                        }
                    }
                });
        }
        let close = self.on_close.clone();
        deferred(
            div()
                .id(crate::motion::child_id(&id, "scrim"))
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .font_family(theme.font_family())
                .child(div().absolute().inset_0().rounded(theme.radius_window()).bg(hsla(c.scrim)).opacity(t))
                .child(panel.opacity(t))
                .when(self.open, |el| {
                    el.occlude().on_mouse_down(MouseButton::Left, move |_, window, cx| close(window, cx))
                }),
        )
        .with_priority(1)
        .into_any_element()
    }
}
