//! A selectable theme (`ThemeCard.svelte`): a miniature Zuno window drawn in the theme's own
//! colours (Adaptive shows its light and dark palettes side by side), its name and description,
//! and for user themes a menu (button or right-click).

use std::rc::Rc;

use zuno_core::{
    theme::Material,
    tokens::{Colors, Shadow},
};
use zuno_shell::gpui::{
    self, App, Div, ElementId, Hsla, IntoElement, ParentElement as _, Pixels, Point, RenderOnce, SharedString,
    Styled as _, Window, div, linear_color_stop, linear_gradient, prelude::FluentBuilder as _, relative,
};

use super::{Handler, PreviewCard, tile::ContextHandler};
use crate::{
    surface::{dock_decoration, window_decoration},
    theme::{Theme, hsla},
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
        let theme = Theme::for_window(window, cx);
        let preview = div().h(theme.px(100.0)).w_full().flex().map(|el| match &self.dark {
            Some(dark) => el.child(mini(theme, &self.light, Some(false))).child(mini(theme, dark, Some(true))),
            None => el.child(mini(theme, &self.light, None)),
        });
        let select = self.on_select;
        let card =
            PreviewCard::new(self.id, self.name, self.description, preview, move |window, cx| select(window, cx))
                .selected(self.selected);
        match self.on_menu {
            Some(menu) => card.on_menu(move |at, window, cx| menu(at, window, cx)),
            None => card,
        }
    }
}
