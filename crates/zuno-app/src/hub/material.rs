//! The hub's side of the window material: what paints the window's background, and the glide from
//! one theme or material to the next.

use std::{
    sync::{Arc, LazyLock},
    time::Instant,
};

use image::{Frame, RgbaImage};
use zuno_core::{
    config::Appearance,
    platform,
    theme::Material,
    tokens::{DurationToken, EasingToken, Gradient, ResolvedTheme},
};
use zuno_shell::{
    backdrop::{self, Effects, Glide, Look},
    gpui::{
        App, Bounds, Context, Corners, IntoElement, ParentElement as _, RenderImage, Styled as _, Window,
        WindowBackgroundAppearance, canvas, div, point, px, size,
    },
};
use zuno_ui::{Theme, motion::Transition};

use super::{FRAME, Hub};
use crate::state::Store;

/// Who draws what is behind the hub's content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Backing {
    /// The hub paints the theme's solid window.
    #[default]
    Solid,
    /// `zuno-shell` composes the material; the hub leaves its background clear.
    Composed,
    /// Windows' closest own material under the theme's tint, when composing fails.
    System,
}

impl Backing {
    pub(super) fn paint(self, tokens: &ResolvedTheme) -> Option<&Gradient> {
        match self {
            Self::Solid => Some(&tokens.gradients.window_solid),
            Self::Composed => None,
            Self::System => Some(&tokens.gradients.window_backdrop),
        }
    }

    /// Opacity of the material's grain, which is too fine for the composed layer.
    pub(super) fn grain(self, tokens: &ResolvedTheme) -> Option<f32> {
        tokens.recipe.as_ref().map(|r| r.grain).filter(|grain| self != Self::Solid && *grain > 0.0)
    }
}

/// The tokens on screen before the last change, for the glide to the next ones.
pub(super) struct ThemeGlide {
    shown: ResolvedTheme,
    generation: u64,
}

impl ThemeGlide {
    pub(super) fn new(cx: &App) -> Self {
        Self { shown: Theme::of(cx).tokens().clone(), generation: 0 }
    }
}

/// Side of the noise tile, device px.
const GRAIN: u32 = 128;

/// Fine noise over the whole window, one device pixel per grain, tiled from one small image.
pub(super) fn grain(opacity: f32) -> impl IntoElement {
    static TILE: LazyLock<Arc<RenderImage>> = LazyLock::new(|| Arc::new(RenderImage::new([Frame::new(noise())])));
    let tiles = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let side = px(GRAIN as f32 / window.scale_factor());
            let mut y = bounds.top();
            while y < bounds.bottom() {
                let mut x = bounds.left();
                while x < bounds.right() {
                    let tile = Bounds::new(point(x, y), size(side, side));
                    let _ = window.paint_image(tile, tile, Corners::default(), TILE.clone(), 0, false);
                    x += side;
                }
                y += side;
            }
        },
    );
    div().absolute().size_full().opacity(opacity).child(tiles.size_full())
}

/// Black and white specks of random strength (a fixed xorshift sequence).
fn noise() -> RgbaImage {
    let mut state = 0x9E37_79B9u32;
    RgbaImage::from_fn(GRAIN, GRAIN, |_, _| {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let tone = if state & 1 == 0 { 0 } else { 255 };
        image::Rgba([tone, tone, tone, (state >> 8) as u8])
    })
}

fn system_material(material: Material) -> WindowBackgroundAppearance {
    match material {
        Material::Mica => WindowBackgroundAppearance::MicaBackdrop,
        Material::MicaAlt => WindowBackgroundAppearance::MicaAltBackdrop,
        Material::Acrylic | Material::LiquidGlass | Material::Aurora => WindowBackgroundAppearance::Blurred,
        Material::Solid => WindowBackgroundAppearance::Opaque,
    }
}

impl Hub {
    /// Follows Windows' transparency setting and battery saver.
    pub(super) fn watch_transparency(&self, window: &mut Window, cx: &mut Context<Self>) {
        let changes = backdrop::effects_changed();
        cx.spawn_in(window, async move |this, cx| {
            while changes.recv().await.is_ok() {
                let applied = this.update_in(cx, |hub, window, cx| {
                    hub.apply_material(window, cx);
                    // The dock and the desktop cards look when they draw.
                    cx.refresh_windows();
                });
                if applied.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// Puts the theme's material behind the window, with its dark frame tint, corner rounding and
    /// (for solid windows) caption row colour.
    pub fn apply_material(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let tokens = Theme::of(cx).tokens().clone();
        platform::set_dark_frame(self.hwnd, tokens.scheme.is_dark());
        platform::hide_accent_border(self.hwnd);
        platform::set_rounded_corners(self.hwnd, tokens.rounded_window);

        let recipe = tokens.recipe.clone().filter(|_| backdrop::effects() == Effects::On);
        let transition = if self.is_shown() {
            Transition::token(cx, DurationToken::Normal, EasingToken::Standard)
        } else {
            Transition::INSTANT
        };
        let glide = Glide { duration: transition.duration, easing: transition.easing };
        let look = Look {
            solid: [tokens.colors.surface_top, tokens.colors.surface_solid],
            rounded: tokens.rounded_window,
            recipe,
        };
        if look.recipe.is_some() {
            let backing = if self.surface.show_material(&look, glide) { Backing::Composed } else { Backing::System };
            self.set_backing(backing, &tokens, window, cx);
        } else if self.backing == Backing::Composed && self.surface.show_material(&look, glide) {
            // The layer covers itself with the solid colours, then the hub paints them again.
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(transition.duration + FRAME).await;
                let _ = this.update_in(cx, |hub, window, cx| {
                    let tokens = Theme::of(cx).tokens().clone();
                    if tokens.recipe.is_none() || backdrop::effects() != Effects::On {
                        hub.set_backing(Backing::Solid, &tokens, window, cx);
                    }
                });
            })
            .detach();
        } else {
            self.set_backing(Backing::Solid, &tokens, window, cx);
        }
    }

    fn set_backing(&mut self, backing: Backing, tokens: &ResolvedTheme, window: &mut Window, cx: &mut Context<Self>) {
        window.set_background_appearance(match backing {
            Backing::Solid => WindowBackgroundAppearance::Opaque,
            Backing::Composed => WindowBackgroundAppearance::Transparent,
            Backing::System => system_material(tokens.materials.window),
        });
        if backing == Backing::Solid {
            let top = tokens.colors.surface_top;
            platform::set_caption_color(self.hwnd, [top.r, top.g, top.b]);
        }
        if std::mem::replace(&mut self.backing, backing) == backing {
            return;
        }
        if backing != Backing::Composed {
            // Once the next frame, with its own background, is on screen.
            let surface = self.surface.clone();
            cx.on_next_frame(window, move |_, window, cx| {
                cx.on_next_frame(window, move |hub, _, _| {
                    if hub.backing != Backing::Composed {
                        surface.remove_material();
                    }
                });
            });
        }
        cx.notify();
    }

    /// Shows a transparency while its slider is dragged, without saving it.
    pub(super) fn try_transparency(&mut self, value: u8, window: &mut Window, cx: &mut Context<Self>) {
        let store = Store::of(cx);
        let prefs = Appearance { transparency: Some(value), ..store.config.appearance.clone() };
        let themes = store.themes_with(&prefs);
        let tokens = themes.window;
        self.settings.try_materials(&prefs, cx);
        // A glide still running ends here.
        self.glide.generation += 1;
        self.glide.shown = tokens.clone();
        Theme::set_frame(tokens, cx);
        Theme::set_widget(themes.widget, cx);
        crate::dock::DockTheme::set_frame(themes.dock, cx);
        self.apply_material(window, cx);
        cx.refresh_windows();
    }

    /// Glides the colours of panels, cards and text from the theme that was showing.
    pub(super) fn blend_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if *Theme::of(cx).tokens() == self.glide.shown {
            // Nothing new, or only this glide's own last frame.
            return;
        }
        let to = Theme::of(cx).tokens().clone();
        let from = std::mem::replace(&mut self.glide.shown, to.clone());
        self.glide.generation += 1;
        let transition = Transition::token(cx, DurationToken::Fast, EasingToken::Standard);
        if !self.is_shown() || transition.duration.is_zero() || from.colors == to.colors {
            return;
        }
        let (generation, start) = (self.glide.generation, Instant::now());
        Theme::set_frame(to.blended(&from, 0.0), cx);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let progress = transition.progress(start.elapsed()).clamp(0.0, 1.0);
                let going = this.update(cx, |hub, cx| {
                    if hub.glide.generation != generation {
                        return false;
                    }
                    let frame = if progress < 1.0 { to.blended(&from, progress) } else { to.clone() };
                    hub.glide.shown = frame.clone();
                    Theme::set_frame(frame, cx);
                    cx.notify();
                    progress < 1.0
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }
}
