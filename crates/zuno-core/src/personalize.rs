//! Settings › Personalization applied on top of the resolved theme: accent, window material,
//! transparency, corners and motion become theme tokens, so every surface (window, settings,
//! flyout, dock, notch) keeps reading only `--zuno-*` tokens and the native parts read the same
//! theme. The defaults leave a theme untouched.

use crate::{
    config::{Appearance, Corners, DockShape, MaterialPref, MotionPref},
    theme::{Material, Theme},
};

/// Curated accents offered as swatches; each is adjusted per theme for contrast.
pub const ACCENT_PRESETS: [&str; 8] =
    ["#2F6BEB", "#0E9F9A", "#2E9E5B", "#D98A0B", "#E5583E", "#D9367A", "#7B5CF0", "#5B6B82"];

/// The window's own background, painted straight over the DWM material.
const BACKDROP: [&str; 2] = ["backdrop", "backdropTop"];

/// Panels and cards drawn on the backdrop. Light themes fill them with real colors; dark themes
/// tint the backdrop with a few percent of white or black, which only reads right over it.
const LAYERS: [&str; 5] = ["panel", "card", "cardTop", "cardBottom", "cardSubtle"];

/// Interactive control surfaces (dropdowns, secondary buttons, keycaps, segmented controls).
/// Adapted alongside `LAYERS` so option controls harmonize with translucent and solid windows.
const CONTROLS: [&str; 2] = ["control", "controlHover"];

/// Below this alpha a layer is a tint of the backdrop rather than a fill of its own.
const TINT_ALPHA: f64 = 0.5;

/// Dark text used on light accents (the Graphite theme's `textOnAccent`).
const DARK_ON_ACCENT: [u8; 3] = [0x0B, 0x14, 0x26];

/// `#RRGGBB` (case-insensitive); anything else is not a usable accent.
pub fn parse_rgb(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#').filter(|h| h.len() == 6)?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Any `#RRGGBB` or `#RRGGBBAA` token as RGB plus alpha (0..=1).
fn parse_rgba(value: &str) -> Option<([u8; 3], f64)> {
    let [r, g, b, a] = crate::geometry::parse_hex_color(value)?;
    Some(([r, g, b], f64::from(a) / 255.0))
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn hex_alpha(rgb: [u8; 3], alpha: f64) -> String {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if a == 255 { hex(rgb) } else { format!("{}{a:02X}", hex(rgb)) }
}

/// WCAG relative luminance.
fn luminance(rgb: [u8; 3]) -> f64 {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// WCAG contrast ratio (1..=21).
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn to_hsl([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn from_hsl(h: f64, s: f64, l: f64) -> [u8; 3] {
    let channel = |t: f64| {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0)]
}

/// `rgb` with its HSL lightness moved by `delta` (−1..=1).
fn shift(rgb: [u8; 3], delta: f64) -> [u8; 3] {
    let (h, s, l) = to_hsl(rgb);
    from_hsl(h, s, (l + delta).clamp(0.0, 1.0))
}

/// Darkens (on a light surface) or lightens (on a dark one) `rgb` until it reaches `min`
/// contrast against `background`.
fn readable(rgb: [u8; 3], background: [u8; 3], min: f64, dark: bool) -> [u8; 3] {
    let mut out = rgb;
    for _ in 0..40 {
        if contrast(out, background) >= min {
            break;
        }
        out = shift(out, if dark { 0.02 } else { -0.02 });
    }
    out
}

/// Every accent token derived from one color, readable on the theme's surface: the accent fill
/// and glyph reach 3:1 against the surface, the text on the accent is whichever of white or
/// dark ink contrasts more.
pub fn accent_tokens(accent: [u8; 3], dark: bool, surface: [u8; 3]) -> Vec<(&'static str, String)> {
    let base = readable(accent, surface, 3.0, dark);
    let glyph = readable(base, surface, if dark { 4.5 } else { 3.0 }, dark);
    let top = shift(base, if dark { 0.07 } else { 0.08 });
    let bottom = shift(base, if dark { -0.05 } else { -0.06 });
    let mark_start = shift(base, if dark { 0.1 } else { 0.14 });
    let mark_end = shift(base, if dark { -0.15 } else { -0.06 });
    let on_accent = if contrast([255, 255, 255], base) >= contrast(DARK_ON_ACCENT, base) {
        [255, 255, 255]
    } else {
        DARK_ON_ACCENT
    };
    vec![
        ("accent", hex(base)),
        ("accentTop", hex(top)),
        ("accentBottom", hex(bottom)),
        ("accentGlyph", hex(glyph)),
        ("accentGlow", hex_alpha(base, if dark { 0.12 } else { 0.1 })),
        ("markStart", hex(mark_start)),
        ("markEnd", hex(mark_end)),
        ("textOnAccent", hex(on_accent)),
    ]
}

/// `rgb` at `alpha` over an opaque `under`.
fn blend(rgb: [u8; 3], alpha: f64, under: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|i| (f64::from(rgb[i]) * alpha + f64::from(under[i]) * (1.0 - alpha)).round() as u8)
}

/// The least alpha of a `backdrop` color that keeps `text` at 4.5:1 over it whatever shows
/// through, from white to black (before the material's own tint helps).
fn readable_floor(backdrop: [u8; 3], text: [u8; 3]) -> f64 {
    let readable = |a: f64| [[0; 3], [255; 3]].iter().all(|&under| contrast(text, blend(backdrop, a, under)) >= 4.5);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if readable(mid) { hi = mid } else { lo = mid }
    }
    hi
}

/// The backdrop's alpha for the transparency option: 50 keeps the theme's, 0 makes it opaque
/// and 100 goes down to `floor`, the most see-through the theme's text stays readable on.
fn backdrop_alpha(alpha: f64, transparency: u8, floor: f64) -> f64 {
    let t = f64::from(transparency.min(100));
    if t <= 50.0 {
        alpha + (1.0 - alpha) * (50.0 - t) / 50.0
    } else {
        alpha + (floor.min(alpha) - alpha) * (t - 50.0) / 50.0
    }
}

/// A layer's alpha for the transparency option. Tints keep theirs: over an opaque backdrop they
/// already give the theme's own card color, and raising them would paint the card white (or
/// black) under light text. Fills turn opaque toward 0 and keep half their alpha at 100.
fn layer_alpha(alpha: f64, transparency: u8) -> f64 {
    let t = f64::from(transparency.min(100));
    if alpha < TINT_ALPHA {
        alpha
    } else if t <= 50.0 {
        alpha + (1.0 - alpha) * (50.0 - t) / 50.0
    } else {
        alpha * (1.0 - 0.5 * (t - 50.0) / 50.0)
    }
}

/// `(window, control)` radii of a corner style, logical px.
pub fn radii(corners: Corners) -> (f64, f64) {
    match corners {
        Corners::Sharp => (0.0, 2.0),
        Corners::Default => (8.0, 4.0),
        Corners::Rounded => (12.0, 8.0),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockGeometry {
    pub shoulder: f64,
    pub corner: f64,
    pub top_gap: f64,
    pub top_corner: f64,
}

pub fn dock_geometry(shape: DockShape) -> DockGeometry {
    match shape {
        DockShape::TightNotch => DockGeometry { shoulder: 10.0, corner: 10.0, top_gap: 0.0, top_corner: 0.0 },
        DockShape::FloatingIsland => DockGeometry { shoulder: 0.0, corner: 16.0, top_gap: 6.0, top_corner: 16.0 },
        DockShape::FlushTab => DockGeometry { shoulder: 0.0, corner: 16.0, top_gap: 0.0, top_corner: 0.0 },
    }
}

/// Windows 11 rounds the window's corners unless the theme's window radius is 0.
pub fn rounded_window(theme: &Theme) -> bool {
    theme.radius.get("window").is_none_or(|r| r.trim() != "0px")
}

/// Whether anything animates: the motion option, or the Windows "Animation effects" setting
/// when it follows Windows.
pub fn animations_on(motion: MotionPref, windows_animations: bool) -> bool {
    match motion {
        MotionPref::System => windows_animations,
        MotionPref::Full | MotionPref::Reduced => true,
        MotionPref::Off => false,
    }
}

/// `theme` with the personalization options applied. `windows_animations` is the Windows
/// "Animation effects" setting.
pub fn apply(theme: &Theme, prefs: &Appearance, windows_animations: bool) -> Theme {
    let mut out = theme.clone();
    let dark = theme.is_dark();
    if let Some(accent) = prefs.accent.as_deref().and_then(parse_rgb) {
        let surface = theme.color.get("surfaceSolid").and_then(|c| parse_rgba(c)).map_or([0x80; 3], |(rgb, _)| rgb);
        for (key, value) in accent_tokens(accent, dark, surface) {
            out.color.insert(key.into(), value);
        }
        let glow = hex_alpha(parse_rgb(&out.color["accent"]).unwrap_or(accent), if dark { 0.15 } else { 0.13 });
        let toggle = if dark { format!("0 0 4px {glow}") } else { format!("0 1px 3px {glow}") };
        out.shadow.insert("toggle".into(), toggle);
    }
    out.material.window = match prefs.material {
        MaterialPref::Theme => theme.material.window,
        MaterialPref::Mica => Material::Mica,
        MaterialPref::MicaAlt => Material::MicaAlt,
        MaterialPref::Acrylic => Material::Acrylic,
        MaterialPref::Solid => Material::Solid,
    };
    if out.material.window == Material::Solid {
        // When Solid is explicitly selected, make semi-translucent control fills fully opaque
        // (leaving themes whose built-in default is Solid untouched for `Appearance::default()`).
        if prefs.material == MaterialPref::Solid {
            for key in CONTROLS {
                if let Some((rgb, alpha)) = out.color.get(key).and_then(|c| parse_rgba(c))
                    && alpha >= TINT_ALPHA
                {
                    out.color.insert(key.into(), hex_alpha(rgb, 1.0));
                }
            }
        }
    } else if let Some(transparency) = prefs.transparency {
        let text = out.color.get("textPrimary").and_then(|c| parse_rgba(c)).map_or([0x80; 3], |(rgb, _)| rgb);
        for key in BACKDROP {
            if let Some((rgb, alpha)) = out.color.get(key).and_then(|c| parse_rgba(c)) {
                let floor = readable_floor(rgb, text);
                out.color.insert(key.into(), hex_alpha(rgb, backdrop_alpha(alpha, transparency, floor)));
            }
        }
        for key in LAYERS.into_iter().chain(CONTROLS) {
            if let Some((rgb, alpha)) = out.color.get(key).and_then(|c| parse_rgba(c)) {
                out.color.insert(key.into(), hex_alpha(rgb, layer_alpha(alpha, transparency)));
            }
        }
        if transparency > 50
            && let Some((rgb, alpha)) = out.color.get("fieldFocus").and_then(|c| parse_rgba(c))
        {
            let softened = alpha * (1.0 - 0.25 * f64::from(transparency.min(100) - 50) / 50.0);
            out.color.insert("fieldFocus".into(), hex_alpha(rgb, softened));
        }
    }
    if prefs.corners != Corners::Default {
        let (window, control) = radii(prefs.corners);
        out.radius.insert("window".into(), format!("{window}px"));
        out.radius.insert("control".into(), format!("{control}px"));
    }
    if !animations_on(prefs.motion, windows_animations) {
        for (key, value) in out.motion.iter_mut() {
            if key.starts_with("duration") {
                *value = "0ms".into();
            }
        }
    } else if prefs.motion == MotionPref::Reduced {
        let enter = out.motion.get("easingEnter").cloned().unwrap_or_default();
        for (key, value) in out.motion.iter_mut() {
            if key.starts_with("duration") {
                let ms = value.trim().trim_end_matches("ms").parse::<f64>().unwrap_or(0.0);
                *value = format!("{}ms", (ms * 0.6).round());
            } else if key == "easingSpring" || key == "easingBounce" {
                *value = enter.clone();
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(id: &str) -> Theme {
        Theme::resolve(id)
    }

    fn rgb(theme: &Theme, key: &str) -> [u8; 3] {
        parse_rgba(&theme.color[key]).unwrap().0
    }

    #[test]
    fn defaults_leave_every_theme_untouched() {
        for id in ["frost", "graphite", "midnight"] {
            assert_eq!(apply(&theme(id), &Appearance::default(), true), theme(id), "{id}");
        }
    }

    #[test]
    fn accents_stay_readable_on_light_and_dark_themes() {
        for id in ["frost", "graphite", "midnight"] {
            let base = theme(id);
            let surface = rgb(&base, "surfaceSolid");
            for preset in ACCENT_PRESETS.iter().copied().chain(["#FFF200", "#101010", "#FFFFFF"]) {
                let prefs = Appearance { accent: Some(preset.into()), ..Appearance::default() };
                let t = apply(&base, &prefs, true);
                assert!(contrast(rgb(&t, "accent"), surface) >= 3.0, "{id} {preset} accent");
                assert!(contrast(rgb(&t, "accentGlyph"), surface) >= 3.0, "{id} {preset} glyph");
                assert!(contrast(rgb(&t, "textOnAccent"), rgb(&t, "accent")) >= 3.0, "{id} {preset} text");
                for key in ["accentTop", "accentBottom", "accentGlow", "markStart", "markEnd"] {
                    assert!(parse_rgba(&t.color[key]).is_some(), "{id} {preset} {key}");
                }
                assert!(t.shadow["toggle"].contains(&t.color["accent"][..7]), "{id} {preset} toggle");
            }
        }
    }

    #[test]
    fn material_corners_and_transparency_become_tokens() {
        let prefs = Appearance { material: MaterialPref::Acrylic, corners: Corners::Sharp, ..Appearance::default() };
        let t = apply(&theme("frost"), &prefs, true);
        assert_eq!(t.material.window, Material::Acrylic);
        assert_eq!(t.material.dock, Material::Solid);
        assert_eq!((t.radius["window"].as_str(), t.radius["control"].as_str()), ("0px", "2px"));
        assert_eq!(
            apply(&theme("frost"), &Appearance { transparency: Some(50), ..Appearance::default() }, true),
            theme("frost")
        );
    }

    fn alpha(theme: &Theme, key: &str) -> f64 {
        parse_rgba(&theme.color[key]).unwrap().1
    }

    /// The color a stack of layers shows over an opaque `under`.
    fn over(under: [u8; 3], layers: &[([u8; 3], f64)]) -> [u8; 3] {
        layers.iter().fold(under, |acc, (rgb, a)| {
            std::array::from_fn(|i| (f64::from(rgb[i]) * a + f64::from(acc[i]) * (1.0 - a)).round() as u8)
        })
    }

    #[test]
    fn transparency_runs_from_opaque_theme_cards_to_a_visible_material() {
        for id in ["frost", "graphite", "midnight"] {
            for material in [MaterialPref::Mica, MaterialPref::MicaAlt, MaterialPref::Acrylic] {
                let at = |transparency| {
                    apply(
                        &theme(id),
                        &Appearance { material, transparency: Some(transparency), ..Default::default() },
                        true,
                    )
                };
                let (opaque, clear) = (at(0), at(100));
                for key in BACKDROP {
                    assert_eq!(alpha(&opaque, key), 1.0, "{id} {material:?} {key} at 0");
                    assert!(alpha(&clear, key) < 0.75, "{id} {material:?} {key} at 100 lets the material show");
                }
                // At 0 % the card is the theme's own card color over the opaque backdrop, with
                // readable text whatever the material shows.
                let backdrop = rgb(&opaque, "backdrop");
                let card = over(backdrop, &[parse_rgba(&opaque.color["card"]).unwrap()]);
                let text = rgb(&opaque, "textPrimary");
                assert!(contrast(text, card) >= 7.0, "{id} {material:?} text on the opaque card");
                assert!(contrast(rgb(&opaque, "textSecondary"), card) >= 4.5, "{id} {material:?} secondary");
                for key in LAYERS {
                    let (rgb0, a0) = parse_rgba(&theme(id).color[key]).unwrap();
                    let (rgb1, a1) = parse_rgba(&opaque.color[key]).unwrap();
                    assert_eq!(rgb0, rgb1, "{id} {key} keeps its color");
                    assert!(a1 >= a0, "{id} {key} never gets more see-through at 0");
                }
                // At 100 % the text stays readable whatever shows through the material.
                for behind in [[0, 0, 0], [255, 255, 255], [255, 220, 0], [30, 136, 229]] {
                    for key in BACKDROP {
                        let backdrop = over(behind, &[parse_rgba(&clear.color[key]).unwrap()]);
                        let text = rgb(&clear, "textPrimary");
                        assert!(contrast(text, backdrop) >= 4.4, "{id} {material:?} text on {key} over {behind:?}");
                    }
                }
                for step in [0, 25, 50, 75, 100] {
                    let t = at(step);
                    assert!(LAYERS.iter().chain(BACKDROP.iter()).all(|k| alpha(&t, k) > 0.0), "{id} {step}");
                }
            }
            // A solid window ignores the option: nothing is behind it.
            let solid = Appearance { material: MaterialPref::Solid, transparency: Some(100), ..Default::default() };
            let base = Appearance { material: MaterialPref::Solid, ..Default::default() };
            assert_eq!(apply(&theme(id), &solid, true), apply(&theme(id), &base, true), "{id} solid");
        }
    }

    #[test]
    fn built_in_accent_text_contrasts_on_each_gradient_stop() {
        for id in ["frost", "graphite", "midnight", "aurora", "ember", "forest", "sand", "rose"] {
            let t = theme(id);
            for key in ["accent", "accentTop", "accentBottom"] {
                assert!(contrast(rgb(&t, "textOnAccent"), rgb(&t, key)) >= 4.5, "{id} {key}");
            }
        }
    }

    #[test]
    fn mark_glyph_contrasts_at_the_gradient_midpoint() {
        let mut themes: Vec<_> = ["frost", "graphite", "midnight", "aurora", "ember", "forest", "sand", "rose"]
            .iter()
            .map(|id| theme(id))
            .collect();
        themes.extend([false, true].map(|dark| crate::theme::ThemeChoice::Adaptive.resolve(dark, &[])));
        for t in themes {
            let start = rgb(&t, "markStart");
            let end = rgb(&t, "markEnd");
            let midpoint = std::array::from_fn(|i| ((u16::from(start[i]) + u16::from(end[i])) / 2) as u8);
            assert!(contrast(rgb(&t, "markGlyph"), midpoint) >= 4.5, "{}", t.id);
        }
    }

    #[test]
    fn adaptive_accent_text_contrasts_on_each_gradient_stop() {
        for dark in [false, true] {
            let t = crate::theme::ThemeChoice::Adaptive.resolve(dark, &[]);
            for key in ["accent", "accentTop", "accentBottom"] {
                assert!(contrast(rgb(&t, "textOnAccent"), rgb(&t, key)) >= 4.5, "adaptive {dark} {key}");
            }
        }
    }

    #[test]
    fn dock_geometry_matches_each_shape_and_fits_the_taskbar_body() {
        assert_eq!(
            dock_geometry(DockShape::TightNotch),
            DockGeometry { shoulder: 10.0, corner: 10.0, top_gap: 0.0, top_corner: 0.0 }
        );
        assert_eq!(
            dock_geometry(DockShape::FloatingIsland),
            DockGeometry { shoulder: 0.0, corner: 16.0, top_gap: 6.0, top_corner: 16.0 }
        );
        assert_eq!(
            dock_geometry(DockShape::FlushTab),
            DockGeometry { shoulder: 0.0, corner: 16.0, top_gap: 0.0, top_corner: 0.0 }
        );
        for shape in [DockShape::TightNotch, DockShape::FloatingIsland, DockShape::FlushTab] {
            let g = dock_geometry(shape);
            let spec = crate::geometry::NotchSpec {
                width: 200.0,
                height: 40.0,
                shoulder: g.shoulder,
                corner: g.corner,
                top_gap: g.top_gap,
                top_corner: g.top_corner,
            };
            assert!(spec.is_sane() && g.shoulder + g.corner < 40.0, "{shape:?}");
        }
        let sharp = apply(&theme("frost"), &Appearance { corners: Corners::Sharp, ..Appearance::default() }, true);
        assert!(!rounded_window(&sharp) && rounded_window(&theme("frost")));
    }

    #[test]
    fn motion_follows_the_option() {
        let t = |motion, windows| apply(&theme("frost"), &Appearance { motion, ..Appearance::default() }, windows);
        assert_eq!(t(MotionPref::Off, true).motion["durationNormal"], "0ms");
        assert_eq!(t(MotionPref::System, false).motion["durationNormal"], "0ms");
        assert_eq!(t(MotionPref::Full, false).motion["durationNormal"], "280ms");
        let reduced = t(MotionPref::Reduced, true);
        assert_eq!(reduced.motion["durationNormal"], "168ms");
        assert_eq!(reduced.motion["easingSpring"], reduced.motion["easingEnter"]);
    }

    #[test]
    fn control_surfaces_adapt_to_material_and_transparency_with_readable_contrast() {
        for id in ["frost", "graphite", "midnight"] {
            let base = theme(id);
            let text = rgb(&base, "textPrimary");

            // Solid material raises controls to crisp opaque fills with high contrast.
            let solid = apply(&base, &Appearance { material: MaterialPref::Solid, ..Default::default() }, true);
            let surface = rgb(&solid, "surfaceSolid");
            for key in CONTROLS {
                let (c_rgb, c_a) = parse_rgba(&solid.color[key]).unwrap();
                assert_eq!(c_a, 1.0, "{id} {key} is opaque on Solid");
                let shown = over(surface, &[(c_rgb, c_a)]);
                assert!(contrast(text, shown) >= 7.0, "{id} {key} readable on Solid");
            }

            // Translucent materials scale controls cleanly from 0 -> 50 -> 100 and stay readable.
            for material in [MaterialPref::Mica, MaterialPref::Acrylic] {
                let at = |transparency| {
                    apply(&base, &Appearance { material, transparency: Some(transparency), ..Default::default() }, true)
                };
                let (t0, t50, t100) = (at(0), at(50), at(100));
                assert_eq!(alpha(&t0, "control"), 1.0, "{id} {material:?} control at 0");
                assert!(alpha(&t50, "control") < 1.0 && alpha(&t50, "control") > 0.5, "{id} {material:?} at 50");
                assert!(alpha(&t100, "control") < alpha(&t50, "control"), "{id} {material:?} softens at 100");
                assert!(alpha(&t100, "fieldFocus") < alpha(&t50, "fieldFocus"), "{id} fieldFocus softens at 100");
                for behind in [[0, 0, 0], [255, 255, 255]] {
                    let bg_layer = parse_rgba(&t100.color["backdrop"]).unwrap();
                    let card_layer = parse_rgba(&t100.color["card"]).unwrap();
                    for key in CONTROLS.into_iter().chain(["fieldFocus"]) {
                        let ctl_layer = parse_rgba(&t100.color[key]).unwrap();
                        let shown = over(behind, &[bg_layer, card_layer, ctl_layer]);
                        assert!(
                            contrast(text, shown) >= 4.5,
                            "{id} {material:?} {key} readable at 100 over {behind:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn only_six_digit_hex_is_an_accent() {
        assert_eq!(parse_rgb("#2f6beb"), Some([0x2F, 0x6B, 0xEB]));
        for bad in ["2F6BEB", "#2F6", "#2F6BEB80", "#GG0000", ""] {
            assert_eq!(parse_rgb(bad), None, "{bad}");
        }
    }
}
