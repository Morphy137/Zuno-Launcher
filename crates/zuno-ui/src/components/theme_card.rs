//! A selectable theme (`ThemeCard.svelte`): a miniature Zuno window drawn in the theme's own
//! colours (Adaptive shows its light and dark palettes side by side), its name and description,
//! and for user themes a menu (button or right-click).

use std::rc::Rc;

use zuno_core::{
    theme::Material,
    tokens::{Colors, Shadow},
};
use zuno_shell::gpui::{
    self, App, Bounds, Div, ElementId, Hsla, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div,
    linear_color_stop, linear_gradient, point, prelude::FluentBuilder as _, px, relative,
};

use super::{Glyph, Handler, tile::ContextHandler};
use crate::{
    actions::{Activate, CONTEXT, ShowContextMenu},
    i18n::t,
    motion::{Transition, animate, child_id},
    style::{bounds_state, focus_handle, focus_ring, focus_visible, measured, mix, pointer, track_pointer},
    surface::{dock_decoration, window_decoration},
    theme::{TextSize, Theme, hsla},
};

#[derive(IntoElement)]
pub struct ThemeCard {
    id: ElementId,
    name: SharedString,
    description: SharedString,
    light: Theme,
    dark: Option<Theme>,
    selected: bool,
    on_select: Handler,
    on_menu: Option<ContextHandler>,
}

impl ThemeCard {
    pub fn new(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        description: impl Into<SharedString>,
        light: Theme,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            light,
            dark: None,
            selected: false,
            on_select: Rc::new(on_select),
            on_menu: None,
        }
    }

    /// The second palette of a theme that follows Windows.
    pub fn dark(mut self, dark: Option<Theme>) -> Self {
        self.dark = dark;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// Opens the theme's menu at a window position.
    pub fn on_menu(mut self, handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self {
        self.on_menu = Some(Rc::new(handler));
        self
    }
}

fn vertical(top: Hsla, bottom: Hsla) -> gpui::Background {
    linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.))
}

/// One miniature window. `half`: `Some(false)` is the left half of a split preview, `Some(true)`
/// the right one; halves drop the widgets column.
fn mini(theme: &Theme, preview: &Theme, half: Option<bool>) -> Div {
    let p: &Colors = &preview.tokens().colors;
    let radii = preview.tokens().radii;
    let s = |v: f32| theme.px(v);
    let card = || vertical(hsla(p.card_top), hsla(p.card_bottom));
    let tile = |lit: bool, color: Hsla| {
        div()
            .flex_1()
            .h(s(22.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(s(3.0))
            .when(lit, |el| el.bg(card()).shadow(vec![theme.ring(p.card_stroke)]))
            .child(div().size(s(12.0)).rounded(s(3.0)).bg(color))
    };
    let line = |width: f32, color: Hsla| div().h(s(4.0)).w(relative(width)).rounded(s(2.0)).bg(color);
    let main = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(s(5.0))
        .pt(s(6.0))
        .px(s(9.0))
        .child(div().h(s(10.0)).rounded(s(3.0)).bg(hsla(p.card_top)).shadow(vec![theme.ring(p.stroke)]))
        .child(
            div()
                .flex()
                .gap(s(4.0))
                .child(tile(true, hsla(p.accent)))
                .child(tile(false, hsla(p.icon_folder)))
                .child(tile(false, hsla(p.icon_script))),
        )
        .child(line(0.7, hsla(p.text_primary).opacity(0.55)))
        .child(line(0.4, hsla(p.text_tertiary).opacity(0.55)));
    let widget = || {
        div()
            .h(s(18.0))
            .flex()
            .items_end()
            .px(s(5.0))
            .pb(s(5.0))
            .rounded(s(3.0))
            .bg(card())
            .shadow(vec![theme.ring(p.card_stroke)])
    };
    let side = half.is_none().then(|| {
        div()
            .flex_none()
            .w(relative(0.34))
            .flex()
            .flex_col()
            .gap(s(5.0))
            .pt(s(8.0))
            .px(s(7.0))
            .bg(hsla(p.panel))
            .shadow(vec![theme.shadow(&Shadow::inset(1.0, 0.0, 0.0, p.stroke))])
            .child(widget().child(div().w(relative(0.6)).h(s(3.0)).rounded(s(2.0)).bg(hsla(p.accent))))
            .child(widget())
    });
    let (left, right) = (half != Some(true), half != Some(false));
    let tokens = preview.tokens();
    let backdrop = if tokens.materials.window == Material::Solid {
        &tokens.gradients.window_solid
    } else {
        &tokens.gradients.window_backdrop
    };
    let window = div()
        .relative()
        .flex_1()
        .min_w_0()
        .flex()
        .overflow_hidden()
        .when(left, |el| el.rounded_tl(s(radii.window * 0.5)))
        .when(right, |el| el.rounded_tr(s(radii.window * 0.5)))
        // Under the translucent tint, or the accent behind the miniature would show through.
        .bg(hsla(p.surface_solid))
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(theme.gradient(backdrop))
                .when(left, |el| el.rounded_tl(s(radii.window * 0.5)))
                .when(right, |el| el.rounded_tr(s(radii.window * 0.5))),
        )
        .shadow(vec![theme.ring(p.window_stroke)])
        .child(window_decoration(preview))
        .child(main)
        .children(side);
    // The dock uses its own solid slab and recessed well, just like the real surface.
    let dock = div()
        .relative()
        .h(s(22.0))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(s(3.0))
        .px(s(5.0))
        .rounded(s(5.0))
        .bg(vertical(hsla(p.surface_solid), hsla(p.surface_top)))
        .shadow(vec![theme.ring(p.highlight), theme.shadow(&Shadow::new(0.0, 2.0, 5.0, p.shadow_dock))])
        .child(dock_decoration(preview))
        .child(div().size(s(11.0)).rounded(s(3.0)).bg(vertical(hsla(p.mark_start), hsla(p.mark_end))))
        .child(div().size(s(3.0)).rounded_full().bg(hsla(p.section_dot)))
        .child(div().size(s(10.0)).rounded(s(3.0)).bg(hsla(p.icon_folder)))
        .child(div().size(s(10.0)).rounded(s(3.0)).bg(hsla(p.accent)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h(s(14.0))
                .rounded(s(tokens.dock.well_radius * 14.0 / tokens.dock.well_height))
                .bg(hsla(p.well))
                .flex()
                .items_center()
                .gap(s(3.0))
                .px(s(3.0))
                .child(div().size(s(8.0)).rounded(s(2.0)).bg(vertical(hsla(p.mark_start), hsla(p.mark_end))))
                .child(div().flex_1().h(s(2.0)).rounded_full().bg(hsla(p.text_secondary).opacity(0.6))),
        );
    // The preview's corners clip nothing in GPUI, so each backdrop rounds its own outer ones.
    let corner = theme.radius_control();
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .gap(s(4.0))
        .pt(s(6.0))
        .when(left, |el| el.pl(s(12.0)).rounded_l(corner))
        .when(right, |el| el.pr(s(12.0)).rounded_r(corner))
        .bg(linear_gradient(160., linear_color_stop(hsla(p.accent), 0.), linear_color_stop(hsla(p.mark_end), 1.)))
        .child(dock)
        .child(window)
}

impl RenderOnce for ThemeCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let more_id = child_id(&id, "more");
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let more_pointer = pointer(&more_id, window, cx);
        let more_hovered = more_pointer.read(cx).hovered;
        let more_focus = focus_handle(&more_id, window, cx);
        let more_ring = focus_visible(&more_focus, window);
        let more_hover =
            animate(child_id(&more_id, "hover"), f32::from(u8::from(more_hovered)), Transition::hover(cx), window, cx);
        let hover = animate(child_id(&id, "hover"), f32::from(u8::from(p.hovered)), Transition::hover(cx), window, cx);
        let radio =
            animate(child_id(&id, "radio"), f32::from(u8::from(self.selected)), Transition::enter(cx), window, cx);
        let anchor = bounds_state(&more_id, window, cx);
        let menu_text = t(cx, "settings.theme.menu");

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_window();
        let preview = div().h(s(100.0)).w_full().flex().map(|el| match &self.dark {
            Some(dark) => el.child(mini(theme, &self.light, Some(false))).child(mini(theme, dark, Some(true))),
            None => el.child(mini(theme, &self.light, None)),
        });
        let dot = div().flex_none().size(s(16.0)).rounded(s(8.0)).border(s(1.0 + 4.0 * radio)).border_color(mix(
            hsla(c.toggle_off_knob),
            hsla(c.accent),
            radio,
        ));
        let one_line = |text: SharedString| div().whitespace_nowrap().overflow_hidden().text_ellipsis().child(text);
        let text = div()
            .flex_1()
            .min_w_0()
            .pr(s(28.0))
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
        let mut shadows = if self.selected {
            vec![
                theme.shadow(&Shadow { spread: 2.0, ..Shadow::inset(0.0, 0.0, 0.0, c.accent) }),
                theme.shadow(&Shadow { spread: 2.0, ..Shadow::new(0.0, 0.0, 0.0, c.accent_glow) }),
            ]
        } else {
            vec![theme.ring(c.card_stroke)]
        };
        shadows.extend(theme.shadows(&theme.tokens().shadows.setting_card));
        let (select, key) = (self.on_select.clone(), self.on_select.clone());
        let card = div()
            .id(id.clone())
            .relative()
            .w_full()
            .flex()
            .flex_col()
            .gap(s(8.0))
            .pt(s(8.0))
            .px(s(8.0))
            .pb(s(9.0))
            .rounded(radius)
            .bg(theme.gradient(&theme.tokens().gradients.card))
            .shadow(shadows)
            .text_color(hsla(c.text_primary))
            .track_focus(&focus)
            .key_context(CONTEXT)
            .role(Role::RadioButton)
            .aria_label(self.name.clone())
            .aria_toggled(if self.selected { Toggled::True } else { Toggled::False })
            .when(hover > 0.001, |el| {
                el.child(div().absolute().inset_0().rounded(radius).bg(mix(
                    hsla(c.card_top).opacity(0.0),
                    hsla(c.card_top),
                    hover,
                )))
            })
            .child(preview)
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
                .size(s(28.0))
                .flex()
                .items_center()
                .justify_center()
                .block_mouse_except_scroll()
                .rounded(theme.radius_control())
                .bg(mix(hsla(c.subtle_hover).opacity(0.0), hsla(c.subtle_hover), more_hover))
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
