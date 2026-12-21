//! Flyout panel (`Popover.svelte`): grows out of its anchor (fades in while sliding 8 px away
//! from it), takes focus on its first control, closes on Esc or a click outside.

use std::rc::Rc;

use zuno_shell::gpui::{
    self, Anchor, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, anchored, deferred, div,
    prelude::FluentBuilder as _,
};

use super::Handler;
use crate::{
    actions::{Cancel, OVERLAY},
    style::{focus_handle, just_opened, presence},
    theme::Theme,
};

#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    open: bool,
    label: SharedString,
    position: Point<Pixels>,
    anchor: Anchor,
    width: Option<f32>,
    inset: (f32, f32),
    children: Vec<AnyElement>,
    on_close: Handler,
}

impl Popover {
    /// `position` (window px) is where the popover's `anchor` corner sits; keep rendering it while
    /// closed so it can play its exit.
    pub fn new(
        id: impl Into<ElementId>,
        open: bool,
        label: impl Into<SharedString>,
        position: Point<Pixels>,
        anchor: Anchor,
        on_close: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            open,
            label: label.into(),
            position,
            anchor,
            width: None,
            inset: (10.0, 4.0),
            children: Vec::new(),
            on_close: Rc::new(on_close),
        }
    }
}

impl Popover {
    /// A fixed width (logical px) instead of fitting the content.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Padding and the gap between children (logical px).
    pub fn inset(mut self, padding: f32, gap: f32) -> Self {
        self.inset = (padding, gap);
        self
    }
}

impl gpui::ParentElement for Popover {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let focus = focus_handle(&id, window, cx);
        if just_opened(&id, self.open, window, cx) {
            let focus = focus.clone();
            // Into the panel, then on to its first control.
            window.defer(cx, move |window, cx| {
                focus.focus(window, cx);
                window.focus_next(cx);
            });
        }
        let Some(t) = presence(&id, self.open, window, cx) else {
            return div().into_any_element();
        };
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let below = matches!(self.anchor, Anchor::TopLeft | Anchor::TopRight | Anchor::TopCenter);
        let slide = if below { -8.0 } else { 8.0 } * (1.0 - t);
        let mut panel = div()
            .id(id.clone())
            .track_focus(&focus)
            .key_context(OVERLAY)
            .role(Role::Dialog)
            .aria_label(self.label.clone())
            .relative()
            .top(s(slide))
            .opacity((t * 1.6).min(1.0))
            .min_w(s(230.0))
            .flex()
            .flex_col()
            .gap(s(self.inset.1))
            .p(s(self.inset.0))
            .when_some(self.width, |el, w| el.w(s(w)))
            .rounded(theme.radius_window())
            .bg(theme.gradient(&theme.tokens().gradients.popup))
            .shadow(theme.popup_shadows(4.0, 14.0, c.shadow_popup))
            .font_family(theme.font_family())
            .children(self.children);
        if self.open {
            let (a, b) = (self.on_close.clone(), self.on_close.clone());
            panel = panel
                .occlude()
                .on_action(move |_: &Cancel, window, cx| a(window, cx))
                .on_mouse_down_out(move |_, window, cx| b(window, cx));
        }
        deferred(anchored().anchor(self.anchor).position(self.position).snap_to_window_with_margin(s(8.0)).child(panel))
            .with_priority(2)
            .into_any_element()
    }
}
