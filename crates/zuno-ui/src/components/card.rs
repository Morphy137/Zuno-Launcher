//! A widget's card (`WidgetCard.svelte`): gradient, stroke and raised shadow. It has no menu
//! button: right click, the Menu key or Shift+F10 on the focused card open the widget menu.

use std::rc::Rc;

use zuno_core::widgets::WidgetSize;
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};

use super::tile::ContextHandler;
use crate::{
    actions::{CONTEXT, ShowContextMenu},
    style::{focus_handle, focus_ring, focus_visible},
    theme::{Theme, hsla},
};

#[derive(IntoElement)]
pub struct WidgetCard {
    id: ElementId,
    label: SharedString,
    size: WidgetSize,
    children: Vec<AnyElement>,
    on_menu: Option<ContextHandler>,
    radius: Option<f32>,
    bare: bool,
    fill_height: bool,
}

impl WidgetCard {
    /// `label` names the widget for screen readers.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            size: WidgetSize::Medium,
            children: Vec::new(),
            on_menu: None,
            radius: None,
            bare: false,
            fill_height: false,
        }
    }

    /// Card density and scale preset (defaults to [`WidgetSize::Medium`]).
    pub fn size(mut self, size: WidgetSize) -> Self {
        self.size = size;
        self
    }

    /// Corner radius of the card, unscaled px (the theme's card radius by default).
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(radius);
        self
    }

    /// The content draws its own padding: no padding or gap between children.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    /// Fills its parent's fixed height and clips overflow, for desktop widget windows.
    pub fn fill_height(mut self) -> Self {
        self.fill_height = true;
        self
    }

    /// Opens the widget menu at a window position (right click, Menu key, Shift+F10). The card
    /// takes keyboard focus only when it has a menu to open.
    pub fn on_menu(mut self, handler: impl Fn(gpui::Point<gpui::Pixels>, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }
}

impl gpui::ParentElement for WidgetCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for WidgetCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let focus = self.on_menu.is_some().then(|| focus_handle(&id, window, cx));
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = self.radius.unwrap_or_else(|| theme.card_radius());
        let (pad, gap) = match (self.bare, self.size) {
            (true, _) => (0.0, 0.0),
            (false, WidgetSize::Small) => (10.0, 6.0),
            (false, WidgetSize::Medium) => (12.0, 8.0),
            (false, WidgetSize::Large) => (16.0, 12.0),
        };

        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
        let mut card = div()
            .id(id.clone())
            .relative()
            .w_full()
            .min_w_0()
            .when(self.fill_height, |el| el.h_full().min_h_0().overflow_hidden())
            .flex()
            .flex_col()
            .gap(s(gap))
            .p(s(pad))
            .rounded(s(radius))
            .bg(theme.gradient(&theme.tokens().gradients.card))
            .shadow(shadows)
            .text_color(hsla(c.text_primary))
            .role(Role::Group)
            .aria_label(self.label.clone())
            .children(self.children);
        if let (Some(menu), Some(focus)) = (self.on_menu, focus) {
            let ring = focus_visible(&focus, window);
            let (key, right) = (menu.clone(), menu);
            card = card
                .track_focus(&focus)
                .key_context(CONTEXT)
                .when(ring, |el| el.child(focus_ring(theme, s(radius), 1.0)))
                .on_mouse_down(MouseButton::Right, move |e, window, cx| {
                    cx.stop_propagation();
                    right(e.position, window, cx);
                })
                .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx));
        }
        card
    }
}
