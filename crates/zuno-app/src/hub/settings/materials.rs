//! Settings › Personalization › Background: the gallery with one live-looking card per material,
//! painted from the material's own recipe, and why Windows may be showing the solid look instead.

use std::sync::Arc;

use image::{Frame, RgbaImage};
use zuno_core::{
    config::{Appearance, MaterialPref},
    material::Recipe,
    material_preview::{self, PANE, PANE_RADIUS},
    tokens::{ResolvedTheme, Rgba},
};
use zuno_shell::{
    backdrop::{self, Effects},
    gpui::{
        AnyElement, App, Context, Div, IntoElement, ObjectFit, ParentElement as _, RenderImage, SharedString,
        Styled as _, StyledImage as _, Window, div, img, relative,
    },
};
use zuno_ui::{
    Theme,
    components::{InfoBar, PreviewCard},
    i18n::{t, t_with},
    motion::{Transition, animate},
    theme::hsla,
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

/// Size of a card's picture in logical px. It stretches to the card's width.
const PICTURE: (f32, f32) = (270.0, 104.0);

/// The cards' looks and pictures. Pictures are painted off the main thread, all together, and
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

/// The gallery's cards, one per material.
pub fn cards(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    paint(hub, window, cx);
    let selected = Store::of(cx).config.appearance.material;
    let shown = hub.settings.previews.shown as f32;
    let fade = animate("settings-materials-fade", shown, Transition::enter(cx), window, cx);
    let fresh = (fade - (shown - 1.0)).clamp(0.0, 1.0);
    let previews = &hub.settings.previews;
    let options = OFFERS.iter().zip(&previews.looks).enumerate().map(|(index, (offer, look))| {
        let pictures = [previews.before.get(index).cloned(), previews.pictures.get(index).cloned()];
        let name = t(cx, &format!("settings.material.{}", offer.key));
        let about = t(cx, &format!("settings.material.{}.desc", offer.key));
        let label = t_with(cx, "settings.material.label", &[("name", &name), ("about", &about)]);
        let id = SharedString::from(format!("settings-material:{}", offer.key));
        let select = |_: &mut Window, cx: &mut App| edit(cx, |c| c.appearance.material = offer.material);
        PreviewCard::new(id, name, about, preview(look, pictures, fresh, cx), select)
            .label(label)
            .selected(offer.material == selected)
            .into_any_element()
    });
    options.collect()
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

fn preview(
    look: &ResolvedTheme,
    [before, picture]: [Option<Arc<RenderImage>>; 2],
    fresh: f32,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let radius = theme.radius_control();
    let layer = |image: Arc<RenderImage>, opacity: f32| {
        let filled = img(image).size_full().object_fit(ObjectFit::Fill).rounded(radius).opacity(opacity);
        div().absolute().top_0().left_0().size_full().child(filled)
    };
    div()
        .relative()
        .w_full()
        .h(theme.px(PICTURE.1))
        .rounded(radius)
        .bg(hsla(theme.tokens().colors.surface_solid))
        .children(before.filter(|_| fresh < 1.0).map(|image| layer(image, 1.0)))
        .children(picture.map(|image| layer(image, fresh)))
        .child(sample(theme, look))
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
