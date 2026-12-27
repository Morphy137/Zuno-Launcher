//! What each window material is made of. A [`Recipe`] holds the numbers `zuno-shell` composes behind
//! the hub (what shows through, blur, saturation, tint, edge light); [`dress`] adapts the theme's
//! panels, cards and controls so they sit on that material with readable text.
//!
//! The transparency option runs from 0 (the tint is opaque) through 50 (the material as designed)
//! to 100 (as clear as the theme's text allows).

use crate::{
    color::{blend, contrast, from_hsl, hex_alpha, parse_rgba, shift, to_hsl},
    theme::{Material, Theme},
    tokens::{Colors, Rgba},
};

/// The transparency of a material as designed.
pub const DEFAULT_TRANSPARENCY: u8 = 50;

/// What shows through a material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The desktop wallpaper, whatever windows are in between.
    Wallpaper,
    /// The windows and the desktop right behind.
    Behind,
    /// Nothing: the tint is opaque.
    Nothing,
}

/// The layers of a material, from the back to the front. Lengths are logical px.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    pub source: Source,
    /// Standard deviation of the blur over what is behind (Windows blurs the wallpaper itself).
    pub blur: f32,
    pub saturation: f32,
    /// Theme colour over it, top to bottom.
    pub tint: [Rgba; 2],
    /// Colour clouds (Aurora), transparent when there are none.
    pub wash: [Rgba; 3],
    /// The background moves by itself: these lights, or the clouds, wander slowly.
    pub moving: bool,
    /// Two faint lights of a moving background, transparent when it is still or has clouds.
    pub drift: [Rgba; 2],
    /// Light falling from the top edge.
    pub sheen: Rgba,
    /// Light following the pointer.
    pub light: Rgba,
    /// Bright line along the window's edge.
    pub rim: Rgba,
    /// Width of the band along the edges where what is behind stays sharp, like a lens.
    pub lens: f32,
    /// Opacity of the fine noise.
    pub grain: f32,
    /// The theme's solid window, shown when the material cannot be or should not be.
    pub solid: [Rgba; 2],
}

/// The numbers that tell the materials apart. Pairs are the values at 50 and at 100 transparency.
struct Spec {
    source: Source,
    blur: (f64, f64),
    saturation: (f64, f64),
    /// Opacity of the tint; never below what the theme's text needs.
    tint: (f64, f64),
    /// The lightest a dark theme's tint may be: the darker it is, the thinner it can stay under
    /// light text.
    depth: f64,
    /// Opacity of panels, and of the cards that carry the text.
    panel: (f64, f64),
    card: (f64, f64),
    grain: f64,
    lens: f64,
    /// White light by scheme (dark, light): falling from the top, following the pointer, on the rim.
    sheen: [f64; 2],
    light: [f64; 2],
    rim: [f64; 2],
}

const MICA: Spec = Spec {
    source: Source::Wallpaper,
    blur: (0.0, 0.0),
    saturation: (1.0, 1.2),
    tint: (0.84, 0.70),
    depth: 1.0,
    panel: (0.55, 0.40),
    card: (0.80, 0.62),
    grain: 0.0,
    lens: 0.0,
    sheen: [0.0; 2],
    light: [0.0; 2],
    rim: [0.0; 2],
};

fn spec(material: Material) -> Option<Spec> {
    Some(match material {
        Material::Solid => return None,
        Material::Mica => MICA,
        Material::MicaAlt => Spec {
            saturation: (1.7, 2.0),
            tint: (0.70, 0.0),
            depth: 0.10,
            panel: (0.42, 0.26),
            card: (0.66, 0.44),
            ..MICA
        },
        Material::Acrylic => Spec {
            source: Source::Behind,
            blur: (30.0, 16.0),
            saturation: (1.3, 1.5),
            tint: (0.74, 0.0),
            depth: 0.10,
            panel: (0.42, 0.24),
            card: (0.62, 0.42),
            grain: 0.05,
            ..MICA
        },
        Material::LiquidGlass => Spec {
            source: Source::Behind,
            blur: (9.0, 2.5),
            saturation: (2.2, 2.5),
            tint: (0.64, 0.0),
            depth: 0.05,
            panel: (0.22, 0.12),
            card: (0.46, 0.32),
            lens: 7.0,
            sheen: [0.05, 0.55],
            light: [0.06, 0.50],
            rim: [0.85, 1.0],
            ..MICA
        },
        Material::Aurora => Spec {
            source: Source::Behind,
            blur: (48.0, 36.0),
            saturation: (1.2, 1.4),
            tint: (0.90, 0.70),
            depth: 0.12,
            panel: (0.36, 0.22),
            card: (0.58, 0.42),
            rim: [0.16, 0.5],
            ..MICA
        },
    })
}

/// `at_zero` → `mid` → `clear` along the transparency option.
fn along(transparency: u8, at_zero: f64, (mid, clear): (f64, f64)) -> f64 {
    let t = f64::from(transparency.min(100));
    if t <= 50.0 { at_zero + (mid - at_zero) * t / 50.0 } else { mid + (clear - mid) * (t - 50.0) / 50.0 }
}

/// A theme token as the opaque color it gives over the theme's solid surface.
fn opaque(theme: &Theme, key: &str) -> [u8; 3] {
    let read = |key: &str| theme.color.get(key).and_then(|c| parse_rgba(c));
    let surface = read("surfaceSolid").map_or([0x80; 3], |(rgb, _)| rgb);
    read(key).map_or(surface, |(rgb, alpha)| blend(rgb, alpha, surface))
}

const WHITE: [u8; 3] = [255; 3];
const EXTREMES: [[u8; 3]; 2] = [[0; 3], WHITE];

/// A light or cloud over the tint: its color and alpha.
type Glow = ([u8; 3], f64);

/// The least contrast of `text` on `tint` at `alpha` over anything from black to white, with and
/// without each glow.
fn worst(text: [u8; 3], tint: [u8; 3], alpha: f64, glows: &[Glow]) -> f64 {
    let bases = EXTREMES.map(|under| blend(tint, alpha, under));
    let lit = bases.iter().flat_map(|&base| glows.iter().map(move |&(color, a)| blend(color, a, base)));
    bases.iter().copied().chain(lit).map(|shown| contrast(text, shown)).fold(f64::MAX, f64::min)
}

/// The least alpha of `tint` that keeps `text` at 4.5:1 whatever shows through.
fn readable_floor(tint: [u8; 3], text: [u8; 3], glows: &[Glow]) -> f64 {
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if worst(text, tint, mid, glows) >= 4.6 { hi = mid } else { lo = mid }
    }
    hi
}

/// Aurora's three clouds: the accent and two neighbouring hues, as bright as `text` allows on
/// both ends of the tint.
fn wash(accent: [u8; 3], tints: [[u8; 3]; 2], text: [u8; 3], dark: bool, transparency: u8) -> [Glow; 3] {
    let alpha = along(transparency, 0.34, (0.52, 0.64));
    // Dimmer once clear, so that they leave room for what is behind.
    let ratio = along(transparency, 5.6, (5.6, 7.2));
    let (h, s, _) = to_hsl(accent);
    [0.0, 0.14, -0.17].map(|turn| {
        let mut color = from_hsl((h + turn).rem_euclid(1.0), s.max(0.55), if dark { 0.5 } else { 0.68 });
        for _ in 0..40 {
            if tints.iter().all(|&tint| contrast(text, blend(color, alpha, tint)) >= ratio) {
                break;
            }
            color = shift(color, if dark { -0.015 } else { 0.015 });
        }
        (color, alpha)
    })
}

/// The two lights that wander over a moving background: white on glass, else the accent and a hue
/// beside it. They take nothing from `text` where it reads worst on the bare `tints`, so the tint
/// stays as thin as in a still background.
fn drift(material: Material, accent: [u8; 3], tints: [Glow; 2], text: [u8; 3], dark: bool) -> [Glow; 2] {
    let (h, s, _) = to_hsl(accent);
    let glass = material == Material::LiquidGlass;
    let alpha = if dark { 0.24 } else { 0.30 };
    [0.0, 0.10].map(|turn| {
        let hue = from_hsl((h + turn).rem_euclid(1.0), s.max(0.5), if dark { 0.56 } else { 0.66 });
        let mut color = if glass { WHITE } else { hue };
        for _ in 0..60 {
            let kept = |&(tint, under): &Glow| {
                worst(text, tint, under, &[(color, alpha)]) >= worst(text, tint, under, &[]).min(ENOUGH)
            };
            if tints.iter().all(kept) {
                break;
            }
            color = shift(color, if dark { -0.015 } else { 0.015 });
        }
        (color, alpha)
    })
}

/// Contrast above which a light may cost the text some.
const ENOUGH: f64 = 6.5;

/// The color of the tint: the theme's own, taken darker or lighter where the material asks for a
/// thin one.
fn ink(rgb: [u8; 3], depth: f64, dark: bool) -> [u8; 3] {
    let (h, s, l) = to_hsl(rgb);
    let l = if dark { l.min(depth) } else { l.max(1.0 - depth * 0.3) };
    from_hsl(h, s, l)
}

/// `quiet` text moved towards `text` until it reaches `min` over the worst backdrop.
fn lift(quiet: [u8; 3], text: [u8; 3], min: f64, (tint, alpha): Glow, glows: &[Glow]) -> [u8; 3] {
    let mut steps = (0..=8).map(|i| blend(text, f64::from(i) / 10.0, quiet));
    steps.clone().find(|&c| worst(c, tint, alpha, glows) >= min).or_else(|| steps.next_back()).unwrap_or(quiet)
}

/// Adapts `theme`'s backdrop, panels, cards, controls and quiet text to its window material. A
/// solid window keeps the theme's tokens.
///
/// Panels and cards become fills in the colour they have on the theme's solid surface: the window
/// itself can then be clear, and what carries the text is not.
pub fn dress(theme: &mut Theme, transparency: u8) {
    let material = theme.material.window;
    let Some(spec) = spec(material) else { return };
    let dark = theme.is_dark();
    let glass = material == Material::LiquidGlass;
    let text = opaque(theme, "textPrimary");

    let [top, bottom] = ["backdropTop", "backdrop"].map(|key| {
        let base = theme.color.get(key).and_then(|c| parse_rgba(c)).map_or([0x80; 3], |(rgb, _)| rgb);
        ink(base, spec.depth, dark)
    });
    let glows: Vec<Glow> = if material == Material::Aurora {
        wash(opaque(theme, "accent"), [top, bottom], text, dark, transparency).to_vec()
    } else {
        [spec.sheen, spec.light].map(|by_scheme| (WHITE, by_scheme[usize::from(!dark)])).to_vec()
    };
    let floor = [top, bottom].map(|tint| readable_floor(tint, text, &glows)).into_iter().fold(0.0, f64::max);
    let alpha = along(transparency, 1.0, (spec.tint.0.max(floor), spec.tint.1.max(floor)));

    let solid = |key: &str| opaque(theme, key);
    let (panel, card) = (along(transparency, 1.0, spec.panel), along(transparency, 1.0, spec.card));
    let control = card + (1.0 - card) * 0.3;
    // Glass cards catch the light at the top and thin out downwards.
    let (upper, lower) = if glass { ((card * 1.2).min(1.0), card * 0.8) } else { (card, card) };
    let sheet = |key: &str| if glass && !dark { WHITE } else { solid(key) };
    let mut tokens = vec![
        ("backdropTop", hex_alpha(top, alpha)),
        ("backdrop", hex_alpha(bottom, alpha)),
        ("panel", hex_alpha(solid("panel"), panel)),
        ("card", hex_alpha(solid("card"), card)),
        ("cardTop", hex_alpha(sheet("cardTop"), upper)),
        ("cardBottom", hex_alpha(sheet("cardBottom"), lower)),
        ("cardSubtle", hex_alpha(solid("cardSubtle"), card * 0.7)),
        ("control", hex_alpha(solid("control"), control)),
        ("controlHover", hex_alpha(solid("controlHover"), control + (1.0 - control) * 0.5)),
        ("fieldFocus", hex_alpha(solid("fieldFocus"), control + (1.0 - control) * 0.5)),
    ];
    for (key, min) in [("textSecondary", 3.6), ("glyphMuted", 3.6), ("textTertiary", 2.6)] {
        tokens.push((key, hex_alpha(lift(solid(key), text, min, (bottom, alpha), &glows), 1.0)));
    }
    if glass {
        let ring = if dark { (0.20, 0.15, 0.32) } else { (0.72, 0.0, 0.95) };
        tokens.extend([("cardStroke", hex_alpha(WHITE, ring.0)), ("highlight", hex_alpha(WHITE, ring.2))]);
        tokens.push(("stroke", if dark { hex_alpha(WHITE, ring.1) } else { hex_alpha(text, 0.10) }));
        glass_edges(theme, text, dark);
    }
    for (key, value) in tokens {
        // A token an older custom theme lacks keeps its own fallback.
        if let Some(token) = theme.color.get_mut(key) {
            *token = value;
        }
    }
}

/// How much of the cards' fill stays on a surface that is itself one card.
const SHEET: f64 = 0.3;

/// Thins the cards of a [`dress`]ed theme for a desktop widget: its material already is the card,
/// and a second fill would hide it. A solid card has something to show only while it is `moving`.
pub fn sheet(theme: &mut Theme, moving: bool) {
    if theme.material.window == Material::Solid && !moving {
        return;
    }
    for key in ["card", "cardTop", "cardBottom"] {
        if let Some(token) = theme.color.get_mut(key)
            && let Some((rgb, alpha)) = parse_rgba(token)
        {
            *token = hex_alpha(rgb, alpha * SHEET);
        }
    }
}

/// Bright upper and lower edges and a soft shadow for everything that sits on glass. The shadow is
/// also seen through the card, so it stays faint where the card should be light.
fn glass_edges(theme: &mut Theme, text: [u8; 3], dark: bool) {
    let shade = |alpha: f64| hex_alpha(if dark { [0; 3] } else { text }, alpha);
    let white = |alpha: f64| hex_alpha(WHITE, alpha);
    let (upper, lower, near, far) = if dark { (0.34, 0.10, 0.22, 0.16) } else { (1.0, 0.7, 0.05, 0.04) };
    let edges = format!("inset 0 1px 0 {}, inset 0 -1px 0 {}", white(upper), white(lower));
    for key in ["card", "cardRaised", "settingCard", "folder"] {
        theme.shadow.insert(key.into(), format!("0 1px 2px {}, 0 4px 12px {}, {edges}", shade(near), shade(far)));
    }
    for key in ["control", "field"] {
        theme.shadow.insert(key.into(), format!("inset 0 1px 0 {}", white(upper * 0.8)));
    }
}

impl Recipe {
    /// The recipe of a [`dress`]ed theme; `None` for a solid window, unless it is `moving`.
    pub fn new(material: Material, transparency: u8, colors: &Colors, dark: bool, moving: bool) -> Option<Self> {
        let solid = [colors.surface_top, colors.surface_solid];
        let tone = |[r, g, b]: [u8; 3], alpha: f64| Rgba::new(r, g, b, (alpha * 255.0).round() as u8);
        let lights = |tint: [Rgba; 2]| {
            if !moving || material == Material::Aurora {
                return [Rgba::TRANSPARENT; 2];
            }
            let (accent, text) = (colors.accent.rgb(), colors.text_primary.rgb());
            let tints = tint.map(|t| (t.rgb(), f64::from(t.a) / 255.0));
            drift(material, accent, tints, text, dark).map(|(c, a)| tone(c, a))
        };
        let Some(spec) = spec(material) else {
            return moving.then(|| Self {
                source: Source::Nothing,
                blur: 0.0,
                saturation: 1.0,
                tint: solid,
                wash: [Rgba::TRANSPARENT; 3],
                moving,
                drift: lights(solid),
                sheen: Rgba::TRANSPARENT,
                light: Rgba::TRANSPARENT,
                rim: Rgba::TRANSPARENT,
                lens: 0.0,
                grain: 0.0,
                solid,
            });
        };
        let white = |by_scheme: [f64; 2]| tone(WHITE, by_scheme[usize::from(!dark)]);
        let clouds = if material == Material::Aurora {
            let tints = [colors.backdrop_top.rgb(), colors.backdrop.rgb()];
            wash(colors.accent.rgb(), tints, colors.text_primary.rgb(), dark, transparency).map(|(c, a)| tone(c, a))
        } else {
            [Rgba::TRANSPARENT; 3]
        };
        Some(Self {
            source: spec.source,
            blur: along(transparency, spec.blur.0 * 1.4, spec.blur) as f32,
            saturation: along(transparency, 1.0, spec.saturation) as f32,
            tint: [colors.backdrop_top, colors.backdrop],
            wash: clouds,
            moving,
            drift: lights([colors.backdrop_top, colors.backdrop]),
            sheen: white(spec.sheen),
            light: white(spec.light),
            rim: white(spec.rim),
            lens: spec.lens as f32,
            grain: along(transparency, 0.0, (spec.grain, spec.grain)) as f32,
            solid,
        })
    }

    /// The colour shown at `at` (0 top, 1 bottom) where `behind` shows through, without the clouds
    /// and lights.
    pub fn shown(&self, behind: [u8; 3], at: f32) -> [u8; 3] {
        let tint = self.tint[1].mix(at, self.tint[0]);
        blend(tint.rgb(), f64::from(tint.a) / 255.0, saturate(behind, f64::from(self.saturation)))
    }
}

/// `rgb` with its distance to its own grey multiplied by `amount` (Direct2D's saturation matrix).
fn saturate(rgb: [u8; 3], amount: f64) -> [u8; 3] {
    let [r, g, b] = rgb.map(f64::from);
    let grey = 0.213 * r + 0.715 * g + 0.072 * b;
    [r, g, b].map(|c| (grey + (c - grey) * amount).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{Appearance, MaterialPref, MotionPref},
        personalize::plain,
        theme::{ADAPTIVE_ID, CHOICES, ThemeChoice},
        tokens::ResolvedTheme,
        user_themes::UserTheme,
    };

    const TRANSLUCENT: [MaterialPref; 5] = [
        MaterialPref::Mica,
        MaterialPref::MicaAlt,
        MaterialPref::Acrylic,
        MaterialPref::LiquidGlass,
        MaterialPref::Aurora,
    ];
    /// A white window, a black one, and colours of a wallpaper.
    const BEHIND: [[u8; 3]; 6] = [[255; 3], [0; 3], [255, 220, 0], [30, 136, 229], [220, 20, 60], [0, 230, 118]];

    fn palettes() -> Vec<Theme> {
        let fixed = CHOICES.iter().filter(|id| **id != ADAPTIVE_ID).map(|id| Theme::resolve(id));
        fixed.chain([false, true].map(|dark| ThemeChoice::Adaptive.resolve(dark, &[]))).collect()
    }

    fn look(base: &Theme, material: MaterialPref, transparency: u8) -> ResolvedTheme {
        let prefs = Appearance { material, transparency: Some(transparency), ..Appearance::default() };
        ResolvedTheme::resolve(base, &prefs, true)
    }

    fn over(under: [u8; 3], layer: Rgba) -> [u8; 3] {
        blend(layer.rgb(), f64::from(layer.a) / 255.0, under)
    }

    /// The least contrast of `text` on every bare backdrop and on every card, whatever is behind.
    fn least(look: &ResolvedTheme, text: Rgba) -> (f64, f64) {
        let (recipe, c) = (look.recipe.as_ref().unwrap(), &look.colors);
        let (mut bare, mut card) = (f64::MAX, f64::MAX);
        for behind in BEHIND {
            for at in [0.0, 1.0] {
                let shown = recipe.shown(behind, at);
                let lights =
                    recipe.wash.into_iter().chain(recipe.drift).chain([Rgba::TRANSPARENT, recipe.sheen, recipe.light]);
                for base in lights.map(|light| over(shown, light)) {
                    bare = bare.min(contrast(text.rgb(), base));
                    for under in [base, over(base, c.panel)] {
                        for fill in [c.card, c.card_top, c.card_bottom] {
                            card = card.min(contrast(text.rgb(), over(under, fill)));
                        }
                        for fill in [c.control, c.control_hover, c.field_focus] {
                            card = card.min(contrast(text.rgb(), over(over(under, c.card), fill)));
                        }
                    }
                }
            }
        }
        (bare, card)
    }

    #[test]
    fn text_is_readable_on_every_material_whatever_is_behind() {
        for base in palettes() {
            for material in TRANSLUCENT {
                for transparency in [0, 25, 50, 75, 100] {
                    let look = look(&base, material, transparency);
                    let at = format!("{} {material:?} {transparency}", base.id);
                    let (bare, card) = least(&look, look.colors.text_primary);
                    assert!(bare >= 4.5 && card >= 5.5, "{at} primary {bare:.2} {card:.2}");
                    let (bare, card) = least(&look, look.colors.text_secondary);
                    assert!(bare >= 3.0 && card >= 4.0, "{at} secondary {bare:.2} {card:.2}");
                }
            }
        }
    }

    #[test]
    fn a_moving_background_leaves_the_text_readable() {
        for base in palettes() {
            for material in TRANSLUCENT.into_iter().chain([MaterialPref::Solid]) {
                let still = Appearance { material, background_motion: false, ..Appearance::default() };
                let still = ResolvedTheme::resolve(&base, &still, true);
                assert!(still.recipe.is_none_or(|r| !r.moving && r.drift.iter().all(|light| light.a == 0)));
                let moving = look(&base, material, DEFAULT_TRANSPARENCY);
                let recipe = moving.recipe.as_ref().unwrap();
                let clouds = material == MaterialPref::Aurora;
                assert!(recipe.moving && recipe.drift.iter().all(|light| (light.a > 0) != clouds), "{}", base.id);
                let (bare, _) = least(&moving, moving.colors.text_primary);
                assert!(bare >= 4.5, "{} {material:?} {bare:.2}", base.id);
                let (bare, _) = least(&moving, moving.colors.text_secondary);
                assert!(bare >= 3.0, "{} {material:?} secondary {bare:.2}", base.id);
            }
        }
        let quiet = |motion| Appearance { motion, ..Appearance::default() };
        for (prefs, windows) in
            [(quiet(MotionPref::Off), true), (quiet(MotionPref::Reduced), true), (quiet(MotionPref::System), false)]
        {
            let look = ResolvedTheme::resolve(&Theme::resolve("frost"), &prefs, windows);
            assert!(look.recipe.is_some_and(|r| !r.moving), "{prefs:?}");
        }
    }

    #[test]
    fn a_desktop_card_is_its_material_with_readable_text() {
        for base in palettes() {
            for material in TRANSLUCENT.into_iter().chain([MaterialPref::Solid]) {
                let prefs = Appearance { material, ..Appearance::default() };
                let mut palette = crate::personalize::apply(&base, &prefs, true);
                sheet(&mut palette, true);
                let card = ResolvedTheme::new(&palette, &prefs, true);
                assert!(card.colors.card_top.a < look(&base, material, DEFAULT_TRANSPARENCY).colors.card_top.a);
                let mut recipe = card.recipe.clone().unwrap();
                if recipe.source == Source::Nothing {
                    recipe.tint = [card.colors.card_solid; 2];
                }
                for behind in BEHIND {
                    let shown = recipe.shown(behind, 0.5);
                    for light in recipe.wash.into_iter().chain(recipe.drift).chain([recipe.sheen, recipe.light]) {
                        for fill in [card.colors.card_top, card.colors.card_bottom] {
                            let ratio = contrast(card.colors.text_primary.rgb(), over(over(shown, light), fill));
                            assert!(ratio >= 4.5, "{} {material:?} {ratio:.2}", base.id);
                        }
                    }
                }
            }
        }
    }

    /// How far apart black and white are once seen through the window.
    fn see_through(look: &ResolvedTheme) -> i32 {
        let recipe = look.recipe.as_ref().unwrap();
        i32::from(recipe.shown([255; 3], 0.5)[1]) - i32::from(recipe.shown([0; 3], 0.5)[1])
    }

    #[test]
    fn the_transparency_option_shows_along_its_whole_range() {
        for base in palettes() {
            for material in TRANSLUCENT {
                let steps = [0, 25, 50, 75, 100].map(|t| look(&base, material, t));
                assert_eq!(see_through(&steps[0]), 0, "{} {material:?} is opaque at 0", base.id);
                for (i, pair) in steps.windows(2).enumerate() {
                    let (less, more) = (&pair[0], &pair[1]);
                    let (a, b) = (less.recipe.as_ref().unwrap(), more.recipe.as_ref().unwrap());
                    let at = format!("{} {material:?} step {i}", base.id);
                    assert!(more.colors.card.a < less.colors.card.a, "{at} cards");
                    assert!(more.colors.panel.a < less.colors.panel.a, "{at} panels");
                    assert!(see_through(more) >= see_through(less), "{at}");
                    // Where the text allows little more light through, the picture gets sharper.
                    let sharper = b.blur < a.blur * 0.8;
                    assert!(see_through(more) - see_through(less) >= 7 || sharper, "{at} is evident");
                }
            }
        }
    }

    #[test]
    fn every_material_has_its_own_recipe() {
        for base in palettes() {
            let of = |material| look(&base, material, DEFAULT_TRANSPARENCY);
            let [mica, alt, acrylic, glass, aurora] = TRANSLUCENT.map(of);
            let recipe = |look: &ResolvedTheme| look.recipe.clone().unwrap();
            assert_eq!([recipe(&mica).source, recipe(&alt).source], [Source::Wallpaper; 2]);
            assert_eq!([recipe(&acrylic).source, recipe(&glass).source], [Source::Behind; 2]);
            assert!(see_through(&alt) > see_through(&mica) + 25, "{}", base.id);
            assert!(recipe(&alt).saturation > recipe(&mica).saturation + 0.5);
            assert!(see_through(&glass) > see_through(&acrylic) + 15, "{}", base.id);
            assert!(recipe(&glass).blur * 3.0 < recipe(&acrylic).blur);
            assert!(glass.colors.card.a < acrylic.colors.card.a && glass.colors.panel.a < acrylic.colors.panel.a);
            assert!(recipe(&acrylic).grain > 0.0 && recipe(&glass).grain == 0.0);
            assert!(recipe(&glass).lens > 0.0 && recipe(&glass).rim.a > 0 && recipe(&acrylic).rim.a == 0);
            assert!(recipe(&aurora).wash.iter().all(|c| c.a > 0) && recipe(&glass).wash.iter().all(|c| c.a == 0));
        }
        let solid = Appearance { material: MaterialPref::Solid, background_motion: false, ..Appearance::default() };
        assert_eq!(ResolvedTheme::resolve(&Theme::resolve("frost"), &solid, true).recipe, None);
    }

    #[test]
    fn a_saved_look_is_the_same_once_selected() {
        for base in ["frost", "forest"] {
            for material in TRANSLUCENT {
                let prefs = Appearance { material, transparency: Some(80), ..Appearance::default() };
                let current = plain(&Theme::resolve(base), &prefs, true);
                let saved = UserTheme::capture("user-look", "Look", base, &current);
                let read = UserTheme::parse(&saved.to_json(), "user-look").unwrap();
                let again = ResolvedTheme::resolve(&read.theme(), &Appearance::default(), true);
                let before = ResolvedTheme::resolve(&Theme::resolve(base), &prefs, true);
                assert_eq!((again.colors, again.recipe), (before.colors, before.recipe), "{base} {material:?}");
            }
        }
    }
}
