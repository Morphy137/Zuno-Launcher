//! One option of a gallery, told by a picture: the preview over its name and a line about it, a
//! radio mark, and optionally a menu (button or right-click). Themes and materials use it.

use std::rc::Rc;

use zuno_core::tokens::Shadow;
use zuno_shell::gpui::{
    self, AnyElement, App, Bounds, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div,
    point, prelude::FluentBuilder as _, px,
};

use super::{Glyph, Handler, tile::ContextHandler};
use crate::{
    actions::{Activate, CONTEXT, ShowContextMenu},
    i18n::t,
    motion::{Transition, animate, child_id},
    style::{bounds_state, focus_handle, focus_ring, focus_visible, measured, mix, pointer, track_pointer},
    theme::{TextSize, Theme, hsla},
};

#[derive(IntoElement)]
pub struct PreviewCard {
    id: ElementId,
    name: SharedString,
    description: SharedString,
    label: Option<SharedString>,
    preview: AnyElement,
    selected: bool,
    on_select: Handler,
    on_menu: Option<ContextHandler>,
}

impl PreviewCard {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        description: impl Into<SharedString>,
        preview: impl IntoElement,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            label: None,
            preview: preview.into_any_element(),
            selected: false,
            on_select: Rc::new(on_select),
            on_menu: None,
        }
    }

    /// What a screen reader says instead of the name.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Opens the option's menu at a window position.
    pub fn on_menu(mut self, handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for PreviewCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let more_id = child_id(&id, "more");
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let more_pointer = pointer(&more_id, window, cx);
        let more_p = *more_pointer.read(cx);
        let more_focus = focus_handle(&more_id, window, cx);
        let more_ring = focus_visible(&more_focus, window);
        let more_hover = animate(
            child_id(&more_id, "hover"),
            f32::from(u8::from(more_p.hovered)),
            Transition::hover(cx),
            window,
            cx,
        );
        let more_pressed = animate(
            child_id(&more_id, "press"),
            f32::from(u8::from(more_p.pressed)),
            Transition::hover(cx),
            window,
            cx,
        );
        let hover = animate(child_id(&id, "hover"), f32::from(u8::from(p.hovered)), Transition::hover(cx), window, cx);
        let pressed =
            animate(child_id(&id, "press"), f32::from(u8::from(p.pressed)), Transition::hover(cx), window, cx);
        let radio =
            animate(child_id(&id, "radio"), f32::from(u8::from(self.selected)), Transition::enter(cx), window, cx);
        let anchor = bounds_state(&more_id, window, cx);
        let menu_text = t(cx, "settings.theme.menu");

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_window();
        let dot = div().flex_none().size(s(16.0)).rounded(s(8.0)).border(s(1.0 + 4.0 * radio)).border_color(mix(
            hsla(c.toggle_off_knob),
            hsla(c.accent),
            radio,
        ));
        let one_line = |text: SharedString| div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(text);
        let text = div()
            .flex_1()
            .min_w_0()
            .when(self.on_menu.is_some(), |el| el.pr(s(28.0)))
            .flex()
            .flex_col()
            .gap(s(1.0))
            .child(
                one_line(self.name.clone())
                    .text_size(theme.text_size(TextSize::Control))
                    .line_height(s(18.0))
                    .when(self.selected, |el| el.font_weight(theme.semibold())),
            )
            .child(
                one_line(self.description.clone())
                    .text_size(theme.text_size(TextSize::Small))
                    .line_height(s(15.0))
                    .text_color(hsla(c.text_secondary)),
            );
        let label = div().flex().items_center().gap(s(10.0)).px(s(4.0)).child(dot).child(text);
        let mut shadows = vec![theme.shadow(&Shadow {
            spread: 1.0 + radio,
            ..Shadow::inset(0.0, 0.0, 0.0, c.accent.mix(radio, c.card_stroke))
        })];
        shadows.extend(theme.shadows(&theme.tokens().shadows.setting_card));
        let (select, key) = (self.on_select.clone(), self.on_select.clone());
        let card = div()
            .id(id.clone())
            .relative()
            .top(s(pressed))
            .w_full()
            .flex()
            .flex_col()
            .gap(s(8.0))
            .pt(s(8.0))
            .px(s(8.0))
            .pb(s(9.0))
            .rounded(radius)
            .cursor_pointer()
            .bg(theme.gradient(&theme.tokens().gradients.card))
            .shadow(shadows)
            .text_color(hsla(c.text_primary))
            .track_focus(&focus)
            .key_context(CONTEXT)
            .role(Role::RadioButton)
            .aria_label(self.label.unwrap_or(self.name))
            .aria_toggled(if self.selected { Toggled::True } else { Toggled::False })
            .when(hover > 0.001 || pressed > 0.001, |el| {
                // Short of a second fill: the description must stay readable.
                let lit = hsla(c.card_top.with_opacity(hover * 0.6));
                let overlay = mix(lit, hsla(c.subtle_pressed), pressed);
                el.child(div().absolute().inset_0().rounded(radius).bg(overlay))
            })
            // Only around the card: a shadow would tint its see-through fill, and the text on it.
            .when(radio > 0.001, |el| {
                let glow = hsla(c.accent_glow.with_opacity(radio));
                el.child(div().absolute().inset(-s(2.0)).rounded(radius + s(2.0)).border(s(2.0)).border_color(glow))
            })
            .child(self.preview)
            .child(label)
            .when(ring, |el| el.child(focus_ring(theme, radius, 2.0)))
            .on_click(move |_, window, cx| select(window, cx))
            .on_action(move |_: &Activate, window, cx| key(window, cx));
        let mut card = track_pointer(card, &pointer_state);

        let mut more = None;
        if let Some(menu) = self.on_menu {
            let (click, key, right) = (menu.clone(), menu.clone(), menu);
            let keyed = right.clone();
            card = card
                .on_mouse_down(MouseButton::Right, move |e, window, cx| right(e.position, window, cx))
                .on_action(move |_: &ShowContextMenu, window, cx| keyed(window.mouse_position(), window, cx));
            let below = |b: &Option<Bounds<Pixels>>| b.map_or(point(px(0.), px(0.)), |b| b.bottom_left());
            let (a1, a2) = (anchor.clone(), anchor.clone());
            let button = div()
                .id(more_id.clone())
                .relative()
                .top(s(more_pressed))
                .size(s(28.0))
                .flex()
                .items_center()
                .justify_center()
                .block_mouse_except_scroll()
                .cursor_pointer()
                .rounded(theme.radius_control())
                .bg(mix(
                    mix(hsla(c.subtle_hover).opacity(0.0), hsla(c.subtle_hover), more_hover),
                    hsla(c.subtle_pressed),
                    more_pressed,
                ))
                .track_focus(&more_focus)
                .key_context(CONTEXT)
                .role(Role::Button)
                .aria_label(menu_text)
                .child(Glyph::new("more").size(16.0).color(hsla(c.glyph_muted)))
                .when(more_ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)))
                .on_click(move |_, window, cx| {
                    let at = below(a1.read(cx));
                    click(at, window, cx)
                })
                .on_action(move |_: &Activate, window, cx| {
                    let at = below(a2.read(cx));
                    key(at, window, cx)
                });
            more = Some(
                div()
                    .absolute()
                    .right(s(8.0))
                    .bottom(s(9.0))
                    .child(measured(track_pointer(button, &more_pointer), &anchor)),
            );
        }
        div().relative().w_full().child(card).children(more)
    }
}
