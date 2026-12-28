//! An accent colour dot (`.swatch` in `SettingsView.svelte`, 24 px): a radio button, or the
//! button that opens the colour picker. GPUI has no conic or hard-stop gradients, so the "theme
//! default" and "custom" faces are small generated SVGs.

use std::{
    rc::Rc,
    sync::{Arc, LazyLock},
};

use zuno_core::tokens::{Rgba, Shadow};
use zuno_shell::gpui::{
    self, App, ElementId, Image, ImageFormat, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, img,
    prelude::FluentBuilder as _, px, white,
};

use super::{Glyph, Handler};
use crate::{
    actions::{Activate, CONTEXT},
    motion::{Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, pointer, track_pointer},
    theme::{Theme, hsla},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SwatchStyle {
    /// A flat colour.
    Plain(Rgba),
    /// The theme's own accent, with a diagonal mark.
    ThemeDefault(Rgba),
    /// Any colour: a rainbow with a plus.
    Custom,
}

/// The hues around the custom swatch.
const WHEEL: [[u8; 3]; 7] =
    [[229, 88, 62], [217, 138, 11], [46, 158, 91], [14, 159, 154], [47, 107, 235], [123, 92, 240], [217, 54, 122]];

fn wheel_svg() -> String {
    const SLICES: usize = 42;
    let point = |i: f32| {
        let a = i / SLICES as f32 * std::f32::consts::TAU;
        (12.0 + 12.0 * a.sin(), 12.0 - 12.0 * a.cos())
    };
    let mut paths = String::new();
    for i in 0..SLICES {
        let at = i as f32 / SLICES as f32 * WHEEL.len() as f32;
        let (from, to) = (WHEEL[at as usize % WHEEL.len()], WHEEL[(at as usize + 1) % WHEEL.len()]);
        let mix = |c: usize| (f32::from(from[c]) + (f32::from(to[c]) - f32::from(from[c])) * at.fract()).round() as u8;
        // Slices overlap a little so no seam shows between them.
        let ((x0, y0), (x1, y1)) = (point(i as f32), point(i as f32 + 1.2));
        paths += &format!(
            r##"<path d="M12 12L{x0:.2} {y0:.2}A12 12 0 0 1 {x1:.2} {y1:.2}Z" fill="#{:02x}{:02x}{:02x}"/>"##,
            mix(0),
            mix(1),
            mix(2)
        );
    }
    format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 24 24">{paths}</svg>"##)
}

fn diagonal_svg(accent: Rgba, gap: Rgba) -> String {
    let hex = |c: Rgba| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b);
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 24 24"><clipPath id="c"><circle cx="12" cy="12" r="12"/></clipPath><circle cx="12" cy="12" r="12" fill="{}"/><path d="M-2 26L26 -2" stroke="{}" stroke-width="2.7" clip-path="url(#c)"/></svg>"##,
        hex(accent),
        hex(gap)
    )
}

#[derive(IntoElement)]
pub struct Swatch {
    id: ElementId,
    style: SwatchStyle,
    name: SharedString,
    checked: bool,
    on_click: Option<Handler>,
}

impl Swatch {
    pub fn new(id: impl Into<ElementId>, style: SwatchStyle, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), style, name: name.into(), checked: false, on_click: None }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

static WHEEL_IMAGE: LazyLock<Arc<Image>> =
    LazyLock::new(|| Arc::new(Image::from_bytes(ImageFormat::Svg, wheel_svg().into_bytes())));

impl RenderOnce for Swatch {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let grow = animate(child_id(&id, "grow"), f32::from(u8::from(p.hovered)), Transition::enter(cx), window, cx);

        let press = animate(child_id(&id, "press"), f32::from(u8::from(p.pressed)), Transition::hover(cx), window, cx);
        let on = animate(child_id(&id, "on"), f32::from(u8::from(self.checked)), Transition::enter(cx), window, cx);

        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let size = 24.0 * (1.0 + 0.1 * grow) * (1.0 - 0.1 * press);
        let radius = s(size / 2.0);
        let face = |svg: String| {
            img(Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))).size(s(size)).rounded(radius)
        };
        let mut shadows = if on > 0.01 {
            // A card-coloured gap and a text-coloured ring around the dot, which open out of it.
            vec![
                theme.shadow(&Shadow { spread: 4.0 * on, ..Shadow::new(0.0, 0.0, 0.0, c.text_primary) }),
                theme.shadow(&Shadow { spread: 2.0 * on, ..Shadow::new(0.0, 0.0, 0.0, c.card_solid) }),
            ]
        } else {
            vec![theme.ring(c.stroke_strong)]
        };
        shadows.iter_mut().for_each(|shadow| shadow.blur_radius = px(0.));
        let dot = div()
            .relative()
            .flex_none()
            .size(s(size))
            .rounded(radius)
            .flex()
            .items_center()
            .justify_center()
            .shadow(shadows);
        let dot = match self.style {
            SwatchStyle::Plain(color) => dot.bg(hsla(color)),
            SwatchStyle::ThemeDefault(accent) => dot.child(face(diagonal_svg(accent, c.card_solid))),
            SwatchStyle::Custom => dot
                .child(img(WHEEL_IMAGE.clone()).size(s(size)).rounded(radius).absolute().top_0().left_0())
                .child(div().relative().child(Glyph::new("plus").size(12.0).color(white()))),
        };

        // A 24 px slot, so growing on hover never moves the neighbours.
        let el = div()
            .id(id.clone())
            .relative()
            .flex_none()
            .size(s(24.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .track_focus(&focus)
            .key_context(CONTEXT)
            .aria_label(self.name.clone())
            .child(dot)
            .when(ring, |el| el.child(focus_ring(theme, s(12.0), 2.0)));
        let el = match self.style {
            SwatchStyle::Custom => el.role(Role::Button),
            _ => el.role(Role::RadioButton).aria_toggled(if self.checked { Toggled::True } else { Toggled::False }),
        };
        let mut el = track_pointer(el, &pointer_state);
        if let Some(handler) = self.on_click {
            let key = handler.clone();
            el = el
                .on_click(move |_, window, cx| handler(window, cx))
                .on_action(move |_: &Activate, window, cx| key(window, cx));
        }
        el
    }
}
