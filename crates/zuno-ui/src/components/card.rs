//! A widget's card (`WidgetCard.svelte`): gradient, stroke and raised shadow, with the widget
//! menu button that shows on hover or keyboard focus.

use std::rc::Rc;

use zuno_core::widgets::WidgetSize;
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, point,
    prelude::FluentBuilder as _, px,
};

use super::{Glyph, tile::ContextHandler};
use crate::{
    actions::{Activate, CONTEXT, ShowContextMenu},
    i18n::t_with,
    motion::{Transition, animate, child_id},
    style::{bounds_state, focus_handle, focus_ring, focus_visible, measured, mix, pointer, track_pointer},
    theme::{Theme, hsla},
};

#[derive(IntoElement)]
pub struct WidgetCard {
    id: ElementId,
    label: SharedString,
    size: WidgetSize,
    hovered: bool,
    menu_button: bool,
    children: Vec<AnyElement>,
    on_menu: Option<ContextHandler>,
    bare: Option<f32>,
}

impl WidgetCard {
    /// `label` names the widget (and its menu) for screen readers.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            size: WidgetSize::Medium,
            hovered: false,
            menu_button: true,
            children: Vec::new(),
            on_menu: None,
            bare: None,
        }
    }

    /// Card density and scale preset (defaults to [`WidgetSize::Medium`]).
    pub fn size(mut self, size: WidgetSize) -> Self {
        self.size = size;
        self
    }

    /// Forces the menu button visible (e.g. from window-level hover tracking).
    pub fn hovered(mut self, hovered: bool) -> Self {
        self.hovered = hovered;
        self
    }

    /// A card whose content draws its own padding and background: corners of `radius` px, no
    /// padding or gap, and no menu button (right-click and the menu key still open the menu).
    pub fn bare(mut self, radius: f32) -> Self {
        self.bare = Some(radius);
        self
    }

    /// No menu button on hover: the menu opens on right click; the button still takes keyboard
    /// focus and shows only then.
    pub fn without_menu_button(mut self) -> Self {
        self.menu_button = false;
        self
    }

    /// Opens the widget menu at a window position.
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
        let menu_id = child_id(&id, "menu");
        let card_pointer = pointer(&id, window, cx);
        let menu_pointer = pointer(&menu_id, window, cx);
        let (cp, mp) = (*card_pointer.read(cx), *menu_pointer.read(cx));
        let menu_focus = focus_handle(&menu_id, window, cx);
        let ring = focus_visible(&menu_focus, window);
        let pointed = self.hovered || ((cp.hovered || mp.hovered) && window.is_window_hovered());
        let shown = (self.menu_button && pointed) || menu_focus.is_focused(window);
        // Without the button, an unfocused one takes no room, so it covers nothing.
        let collapsed = !self.menu_button && !menu_focus.is_focused(window);
        let show = animate(child_id(&id, "show"), f32::from(u8::from(shown)), Transition::hover(cx), window, cx);
        let pop = animate(
            child_id(&id, "pop"),
            f32::from(u8::from(shown && !mp.pressed)),
            Transition::spring(cx),
            window,
            cx,
        );
        let hover =
            animate(child_id(&menu_id, "hover"), f32::from(u8::from(mp.hovered)), Transition::hover(cx), window, cx);
        let anchor = bounds_state(&menu_id, window, cx);
        let menu_label = t_with(cx, "widgets.menu", &[("name", &self.label)]);

        let theme = Theme::of(cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_control();
        let (pad, gap, btn_inset) = match self.size {
            WidgetSize::Small => (10.0, 6.0, 6.0),
            WidgetSize::Medium => (12.0, 8.0, 7.0),
            WidgetSize::Large => (16.0, 12.0, 10.0),
        };
        let (pad, gap, corner) = match self.bare {
            Some(radius) => (0.0, 0.0, radius),
            None => (pad, gap, 8.0),
        };
        // `scale(0.9)` at rest: the 24 px button is drawn 21.6 px around its centre.
        let btn_size = 24.0 * (0.9 + 0.1 * pop);
        let inset = btn_inset + (24.0 - btn_size) / 2.0;
        let mut button = div()
            .id(menu_id.clone())
            .relative()
            .size(s(if collapsed { 0.0 } else { btn_size }))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius)
            .bg(mix(hsla(c.card_solid), hsla(c.popup), hover))
            .shadow(vec![theme.ring(c.stroke)])
            .opacity(show)
            .track_focus(&menu_focus)
            .key_context(CONTEXT)
            .role(Role::Button)
            .aria_label(menu_label)
            .child(Glyph::new("more").size(14.0).color(mix(hsla(c.text_secondary), hsla(c.text_primary), hover)))
            .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)));
        button = track_pointer(button, &menu_pointer);

        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
        let mut card = div()
            .id(id.clone())
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s(gap))
            .p(s(pad))
            .rounded(s(corner))
            .bg(theme.gradient(&theme.tokens().gradients.card))
            .shadow(shadows)
            .text_color(hsla(c.text_primary))
            .role(Role::Group)
            .aria_label(self.label.clone())
            .children(self.children);
        card = track_pointer(card, &card_pointer);
        if let Some(menu) = self.on_menu {
            let (click, key, right) = (menu.clone(), menu.clone(), menu);
            let (a1, a2) = (anchor.clone(), anchor.clone());
            let below =
                move |b: &Option<gpui::Bounds<gpui::Pixels>>| b.map_or(point(px(0.), px(0.)), |b| b.bottom_left());
            button = button
                .on_click(move |_, window, cx| {
                    let at = below(a1.read(cx));
                    click(at, window, cx)
                })
                .on_action(move |_: &Activate, window, cx| {
                    let at = below(a2.read(cx));
                    key(at, window, cx)
                });
            let k2 = right.clone();
            card = card
                .on_mouse_down(MouseButton::Right, move |e, window, cx| right(e.position, window, cx))
                .on_action(move |_: &ShowContextMenu, window, cx| k2(window.mouse_position(), window, cx));
        }
        if self.bare.is_some() {
            return card;
        }
        card.child(div().absolute().top(s(inset)).right(s(inset)).child(measured(button, &anchor)))
    }
}
