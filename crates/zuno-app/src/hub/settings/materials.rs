//! Settings › Personalization › Window background: one live-looking tile per material, painted
//! from the material's own recipe, and why Windows may be showing the solid look instead.

use std::sync::Arc;

use image::{Frame, RgbaImage};
use zuno_core::{
    config::{Appearance, MaterialPref},
    material::Recipe,
    material_preview::{self, PANE, PANE_RADIUS},
    tokens::{ResolvedTheme, Rgba, Shadow},
};
use zuno_shell::{
    backdrop::{self, Effects},
    gpui::{
        self, AnyElement, App, Context, Div, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
        RenderImage, Role, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Toggled,
        Window, div, img, prelude::FluentBuilder as _, relative,
    },
};
use zuno_ui::{
    Theme,
    actions::{Activate, CONTEXT},
    components::InfoBar,
    i18n::{t, t_with},
    motion::{Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, mix, pointer, track_pointer},
    theme::{TextSize, hsla},
};

use super::{Hub, edit};
use crate::state::Store;

struct Offer {
    material: MaterialPref,
    key: &'static str,
}

const OFFERS: [Offer; 7] = [
    Offer { material: MaterialPref::Theme, key: "theme" },
    Offer { material: MaterialPref::Mica, key: "mica" },
    Offer { material: MaterialPref::MicaAlt, key: "micaAlt" },
    Offer { material: MaterialPref::Acrylic, key: "acrylic" },
    Offer { material: MaterialPref::LiquidGlass, key: "liquidGlass" },
    Offer { material: MaterialPref::Aurora, key: "aurora" },
    Offer { material: MaterialPref::Solid, key: "solid" },
];

/// Size of a tile's picture in logical px. It stretches to the tile's width.
const PICTURE: (f32, f32) = (196.0, 104.0);
const GAP: f32 = 8.0;

/// The tiles' looks and pictures. Pictures are painted off the main thread, all together, and
/// again when the theme or the transparency changes; the last ones show until then.
#[derive(Default)]
pub struct Previews {
    looks: Vec<ResolvedTheme>,
    pictures: Vec<Arc<RenderImage>>,
    /// The pictures before the last change, faded out under the new ones.
    before: Vec<Arc<RenderImage>>,
    /// Changes of `looks`, and the one `pictures` belong to.
    wanted: u32,
    painted: u32,
    painting: bool,
    /// Times `pictures` changed: the fade's target.
    shown: u32,
}

impl Previews {
    /// Takes the looks of every material under `prefs`.
    pub fn update(&mut self, prefs: &Appearance, store: &Store) {
        let looks: Vec<_> = OFFERS
            .iter()
            .map(|offer| store.window_theme(&Appearance { material: offer.material, ..prefs.clone() }))
            .collect();
        if looks != self.looks {
            self.looks = looks;
            self.wanted += 1;
        }
    }

    /// Forgets the pictures; the next visit paints them again.
    pub fn clear(&mut self, cx: &mut App) {
        for picture in self.pictures.drain(..).chain(self.before.drain(..)) {
            cx.drop_image(picture, None);
        }
        // `wanted` keeps counting so that a painting under way is not taken for a newer one.
        self.painted = self.wanted;
        self.wanted += 1;
    }
}

/// Paints the pictures that are out of date, one round at a time: dragging the slider skips the
/// steps in between instead of queueing them.
fn paint(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) {
    let previews = &mut hub.settings.previews;
    if previews.painting || previews.painted == previews.wanted || previews.looks.is_empty() {
        return;
    }
    previews.painting = true;
    let round = previews.wanted;
    let scale = window.scale_factor() * Theme::of(cx).tokens().ui_scale;
    let size = ((PICTURE.0 * scale).round() as usize, (PICTURE.1 * scale).round() as usize);
    let jobs: Vec<_> = previews
        .looks
        .iter()
        .map(|look| (look.recipe.clone(), [look.colors.surface_top, look.colors.surface_solid]))
        .collect();
    let work = cx.background_executor().spawn(async move {
        jobs.into_iter().filter_map(|(recipe, solid)| picture(recipe.as_ref(), solid, size, scale)).collect::<Vec<_>>()
    });
    cx.spawn_in(window, async move |this, cx| {
        let pictures = work.await;
        let _ = this.update_in(cx, |hub, window, cx| {
            let previews = &mut hub.settings.previews;
            previews.painting = false;
            if !hub.settings.open {
                return;
            }
            previews.painted = round;
            previews.shown += 1;
            let before = std::mem::replace(&mut previews.pictures, pictures);
            for old in std::mem::replace(&mut previews.before, before) {
                let _ = window.drop_image(old);
            }
            cx.notify();
        });
    })
    .detach();
}

fn picture(recipe: Option<&Recipe>, solid: [Rgba; 2], size: (usize, usize), scale: f32) -> Option<Arc<RenderImage>> {
    let mut bytes = material_preview::paint(recipe, solid, size, scale);
    // GPUI reads frames as BGRA.
    bytes.as_chunks_mut::<4>().0.iter_mut().for_each(|px| px.swap(0, 2));
    let image = RgbaImage::from_raw(size.0 as u32, size.1 as u32, bytes)?;
    Some(Arc::new(RenderImage::new([Frame::new(image)])))
}

/// The tiles in a page `width` logical px wide: all in one row where they fit.
pub fn grid(hub: &mut Hub, width: f32, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    paint(hub, window, cx);
    let columns = [OFFERS.len(), 4, 3].into_iter().find(|&n| width / n as f32 >= 165.0).unwrap_or(2);
    let theme = Theme::of(cx).clone();
    let selected = Store::of(cx).config.appearance.material;
    let fade =
        animate("settings-materials-fade", hub.settings.previews.shown as f32, Transition::enter(cx), window, cx);
    let fresh = (fade - (hub.settings.previews.shown as f32 - 1.0)).clamp(0.0, 1.0);
    let previews = &hub.settings.previews;
    let mut tiles = Vec::new();
    for (index, offer) in OFFERS.iter().enumerate() {
        let Some(look) = previews.looks.get(index) else { break };
        let pictures = [previews.before.get(index).cloned(), previews.pictures.get(index).cloned()];
        tiles.push((offer, look.clone(), pictures));
    }
    let mut rows = Vec::new();
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        let mut row = div().w_full().flex().gap(theme.px(GAP));
        for _ in 0..columns {
            let cell = tiles.next().map(|(offer, look, pictures)| {
                tile(offer, look, pictures, fresh, offer.material == selected, window, cx)
            });
            row = row.child(div().flex_1().flex_basis(gpui::px(0.)).min_w_0().children(cell));
        }
        rows.push(row);
    }
    div()
        .id("settings-materials")
        .flex_none()
        .w_full()
        .flex()
        .flex_col()
        .gap(theme.px(GAP))
        .role(Role::RadioGroup)
        .aria_label(t(cx, "settings.material"))
        .children(rows)
        .into_any_element()
}

/// A sample of what sits on the material: a title, a card with an accent mark, and lines of text.
fn sample(theme: &Theme, look: &ResolvedTheme) -> Div {
    let c = &look.colors;
    let s = |v: f32| theme.px(v);
    let line = |width: f32, color: Rgba| div().h(s(4.0)).w(relative(width)).rounded(s(2.0)).bg(hsla(color));
    let card = |child: Div| {
        div()
            .flex_1()
            .h(s(30.0))
            .flex()
            .flex_col()
            .justify_center()
            .gap(s(4.0))
            .px(s(7.0))
            .rounded(s(4.0))
            .bg(theme.gradient(&look.gradients.card))
            .shadow(vec![theme.ring(c.card_stroke)])
            .child(child)
    };
    div()
        .absolute()
        .left(relative(PANE[0]))
        .top(relative(PANE[1]))
        .w(relative(PANE[2] - PANE[0]))
        .h(relative(PANE[3] - PANE[1]))
        .rounded(s(PANE_RADIUS))
        .flex()
        .flex_col()
        .justify_between()
        .p(s(9.0))
        .child(
            div().flex().flex_col().gap(s(4.0)).child(line(0.42, c.text_primary)).child(line(0.64, c.text_secondary)),
        )
        .child(
            div()
                .flex()
                .gap(s(6.0))
                .child(card(line(0.7, c.accent)).child(line(0.9, c.text_secondary)))
                .child(card(line(0.5, c.text_primary)).child(line(0.8, c.text_secondary))),
        )
}

fn tile(
    offer: &'static Offer,
    look: ResolvedTheme,
    [before, picture]: [Option<Arc<RenderImage>>; 2],
    fresh: f32,
    selected: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let name = t(cx, &format!("settings.material.{}", offer.key));
    let about = t(cx, &format!("settings.material.{}.desc", offer.key));
    let id = gpui::ElementId::from(SharedString::from(format!("settings-material:{}", offer.key)));
    let state = pointer(&id, window, cx);
    let hovered = state.read(cx).hovered;
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let on = |on: bool| f32::from(u8::from(on));
    let hover = animate(child_id(&id, "hover"), on(hovered), Transition::hover(cx), window, cx);
    let radio = animate(child_id(&id, "radio"), on(selected), Transition::enter(cx), window, cx);

    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let radius = theme.radius_control();
    let layer = |image: Arc<RenderImage>, opacity: f32| {
        let filled = img(image).size_full().object_fit(ObjectFit::Fill).rounded(radius).opacity(opacity);
        div().absolute().top_0().left_0().size_full().child(filled)
    };
    let preview = div()
        .relative()
        .w_full()
        .h(s(PICTURE.1))
        .rounded(radius)
        .bg(hsla(c.surface_solid))
        .children(before.filter(|_| fresh < 1.0).map(|image| layer(image, 1.0)))
        .children(picture.map(|image| layer(image, fresh)))
        .child(sample(&theme, &look));
    let dot =
        div().flex_none().mt(s(1.0)).size(s(16.0)).rounded(s(8.0)).border(s(1.0 + 4.0 * radio)).border_color(mix(
            hsla(c.toggle_off_knob),
            hsla(c.accent),
            radio,
        ));
    let text = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(s(1.0))
        .child(
            div()
                .text_size(theme.text_size(TextSize::Control))
                .line_height(s(18.0))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .when(selected, |el| el.font_weight(theme.semibold()))
                .child(name.clone()),
        )
        .child(
            // Two lines, so every tile of a row is as tall as the next one.
            div()
                .h(s(30.0))
                .overflow_hidden()
                .text_size(theme.text_size(TextSize::Small))
                .line_height(s(15.0))
                .text_color(hsla(c.text_secondary))
                .child(about.clone()),
        );
    let mut shadows =
        vec![theme.shadow(&Shadow {
            spread: 1.0 + radio,
            ..Shadow::inset(0.0, 0.0, 0.0, c.accent.mix(radio, c.card_stroke))
        })];
    shadows.extend(theme.shadows(&theme.tokens().shadows.setting_card));
    let select = move |cx: &mut App| edit(cx, |c| c.appearance.material = offer.material);
    let card = div()
        .id(id)
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .gap(s(8.0))
        .p(s(8.0))
        .rounded(radius)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .track_focus(&focus)
        .key_context(CONTEXT)
        .role(Role::RadioButton)
        .aria_label(t_with(cx, "settings.material.label", &[("name", &name), ("about", &about)]))
        .aria_toggled(if selected { Toggled::True } else { Toggled::False })
        .when(hover > 0.001, |el| {
            el.child(
                div().absolute().inset_0().rounded(radius).bg(hsla(c.card_top).opacity(hover * hsla(c.card_top).a)),
            )
        })
        .child(preview)
        .child(div().flex().gap(s(9.0)).px(s(2.0)).child(dot).child(text))
        .when(ring, |el| el.child(focus_ring(&theme, radius, 2.0)))
        .on_click(move |_, _, cx| select(cx))
        .on_action(move |_: &Activate, _, cx| select(cx));
    track_pointer(card, &state)
}

/// Why the chosen material shows as a solid window, if Windows holds it back.
pub fn hint(cx: &App) -> Option<AnyElement> {
    let key = match backdrop::effects() {
        Effects::On => return None,
        Effects::Off => "settings.material.hint.off",
        Effects::Saver => "settings.material.hint.saver",
        Effects::Unsupported => "settings.material.hint.unsupported",
    };
    Some(InfoBar::new("settings-material-hint", t(cx, key)).into_any_element())
}
