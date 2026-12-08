//! Settings › Personalization applied on top of the resolved theme: accent, window material,
//! transparency, corners and motion become theme tokens, so every surface (window, settings,
//! flyout, dock, notch) keeps reading only `--zuno-*` tokens and the native parts read the same
//! theme. The defaults leave a theme untouched.

use crate::{
    config::{Appearance, Corners, MaterialPref, MotionPref},
    theme::{Material, Theme},
};

/// Curated accents offered as swatches; each is adjusted per theme for contrast.
pub const ACCENT_PRESETS: [&str; 8] =
    ["#2F6BEB", "#0E9F9A", "#2E9E5B", "#D98A0B", "#E5583E", "#D9367A", "#7B5CF0", "#5B6B82"];

/// Tokens that draw panels and cards, scaled by the transparency option.
const TRANSLUCENT: [&str; 6] = ["surface", "panel", "card", "cardTop", "cardBottom", "cardSubtle"];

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

/// Moves a token's alpha for the transparency option: 50 keeps it, 0 makes it opaque and 100
/// leaves a fifth of it.
fn transparent(alpha: f64, transparency: u8) -> f64 {
    let t = f64::from(transparency.min(100));
    if t <= 50.0 { alpha + (1.0 - alpha) * (50.0 - t) / 50.0 } else { alpha * (1.0 - 0.8 * (t - 50.0) / 50.0) }
}

/// `(window, control)` radii of a corner style, logical px.
pub fn radii(corners: Corners) -> (f64, f64) {
    match corners {
        Corners::Sharp => (0.0, 2.0),
        Corners::Default => (8.0, 4.0),
        Corners::Rounded => (12.0, 8.0),
    }
}

/// `(shoulder, corner)` of the expanded dock, logical px, from the theme's window radius: the
/// default 8 px gives the v6 shape (24, 12); square windows give tight shoulders, rounder ones a
/// rounder outer corner. Every pair leaves a straight side on the lowest taskbar body (40 px).
pub fn dock_shape(theme: &Theme) -> (f64, f64) {
    let window =
        theme.radius.get("window").and_then(|r| r.trim().strip_suffix("px")?.trim().parse::<f64>().ok()).unwrap_or(8.0);
    let shoulder = if window < 4.0 { 8.0 } else { crate::geometry::SHOULDER };
    let corner = (window * 1.5).round().clamp(4.0, 15.0);
    (shoulder, corner)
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
    if let Some(transparency) = prefs.transparency {
        for key in TRANSLUCENT {
            if let Some((rgb, alpha)) = out.color.get(key).and_then(|c| parse_rgba(c)) {
                out.color.insert(key.into(), hex_alpha(rgb, transparent(alpha, transparency)));
            }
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
        let prefs = Appearance {
            material: MaterialPref::Acrylic,
            corners: Corners::Sharp,
            transparency: Some(0),
            ..Appearance::default()
        };
        let t = apply(&theme("frost"), &prefs, true);
        assert_eq!(t.material.window, Material::Acrylic);
        assert_eq!(t.material.dock, Material::Solid);
        assert_eq!((t.radius["window"].as_str(), t.radius["control"].as_str()), ("0px", "2px"));
        assert!(TRANSLUCENT.iter().all(|k| t.color[*k].len() == 7), "0 % transparency is opaque");
        let clear = apply(&theme("frost"), &Appearance { transparency: Some(100), ..Appearance::default() }, true);
        let alpha = |th: &Theme| parse_rgba(&th.color["surface"]).unwrap().1;
        assert!(alpha(&clear) < alpha(&theme("frost")));
        assert_eq!(
            apply(&theme("frost"), &Appearance { transparency: Some(50), ..Appearance::default() }, true),
            theme("frost")
        );
    }

    #[test]
    fn dock_shapes_follow_the_corners_and_fit_the_taskbar_body() {
        let shape =
            |corners| dock_shape(&apply(&theme("frost"), &Appearance { corners, ..Appearance::default() }, true));
        assert_eq!(shape(Corners::Default), (24.0, 12.0));
        assert_eq!(shape(Corners::Sharp), (8.0, 4.0));
        assert_eq!(shape(Corners::Rounded), (24.0, 15.0));
        for corners in [Corners::Sharp, Corners::Default, Corners::Rounded] {
            let (s, c) = shape(corners);
            let spec = crate::geometry::NotchSpec { width: 200.0, height: 40.0, shoulder: s, corner: c };
            assert!(spec.is_sane() && s + c < 40.0, "{corners:?}");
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
    fn only_six_digit_hex_is_an_accent() {
        assert_eq!(parse_rgb("#2f6beb"), Some([0x2F, 0x6B, 0xEB]));
        for bad in ["2F6BEB", "#2F6", "#2F6BEB80", "#GG0000", ""] {
            assert_eq!(parse_rgb(bad), None, "{bad}");
        }
    }
}
