//! Settings › Personalization applied on top of the resolved theme: accent, window material,
//! transparency, corners and motion become theme tokens, so every surface (window, settings,
//! flyout, dock, notch) keeps reading only `--zuno-*` tokens and the native parts read the same
//! theme. The defaults leave a theme untouched.

pub use crate::color::{contrast, parse_rgb};
use crate::{
    color::{hex, hex_alpha, parse_rgba, readable, shift},
    config::{Appearance, Corners, DockShape, MaterialPref, MotionPref},
    material,
    theme::{Material, Theme},
};

/// Curated accents offered as swatches; each is adjusted per theme for contrast.
pub const ACCENT_PRESETS: [&str; 8] =
    ["#2F6BEB", "#0E9F9A", "#2E9E5B", "#D98A0B", "#E5583E", "#D9367A", "#7B5CF0", "#5B6B82"];

/// Interactive control surfaces (dropdowns, secondary buttons, keycaps, segmented controls), opaque
/// on a window made solid by choice.
const CONTROLS: [&str; 2] = ["control", "controlHover"];

/// Below this alpha a control is a tint of what it sits on rather than a fill of its own.
const TINT_ALPHA: f64 = 0.5;

/// Dark text used on light accents (the Graphite theme's `textOnAccent`).
const DARK_ON_ACCENT: [u8; 3] = [0x0B, 0x14, 0x26];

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

/// `theme` with the personalization options applied, its surfaces adapted to the window material.
/// `windows_animations` is the Windows "Animation effects" setting.
pub fn apply(theme: &Theme, prefs: &Appearance, windows_animations: bool) -> Theme {
    let mut out = plain(theme, prefs, windows_animations);
    let transparency = out.transparency.unwrap_or(material::DEFAULT_TRANSPARENCY);
    material::dress(&mut out, transparency);
    out
}

/// Whether the window material moves by itself: the option is on and motion is neither reduced nor off.
pub fn background_moves(prefs: &Appearance, windows_animations: bool) -> bool {
    prefs.background_motion && prefs.motion != MotionPref::Reduced && animations_on(prefs.motion, windows_animations)
}

/// Like [`apply`] with the surfaces as the theme designed them, for saving the look as a theme.
pub fn plain(theme: &Theme, prefs: &Appearance, windows_animations: bool) -> Theme {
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
        MaterialPref::LiquidGlass => Material::LiquidGlass,
        MaterialPref::Aurora => Material::Aurora,
        MaterialPref::Solid => Material::Solid,
    };
    out.transparency = prefs.transparency.or(theme.transparency);
    if prefs.material == MaterialPref::Solid {
        for key in CONTROLS {
            if let Some((rgb, alpha)) = out.color.get(key).and_then(|c| parse_rgba(c))
                && alpha >= TINT_ALPHA
            {
                out.color.insert(key.into(), hex_alpha(rgb, 1.0));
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
    fn defaults_leave_solid_and_plain_themes_untouched() {
        for id in ["frost", "graphite", "midnight", "forest"] {
            let base = theme(id);
            assert_eq!(plain(&base, &Appearance::default(), true), base, "{id}");
            if base.material.window == Material::Solid {
                assert_eq!(apply(&base, &Appearance::default(), true), base, "{id}");
            }
        }
    }

    #[test]
    fn a_window_made_solid_has_opaque_controls_and_ignores_transparency() {
        for id in ["frost", "graphite", "midnight"] {
            let solid = Appearance { material: MaterialPref::Solid, ..Appearance::default() };
            let t = apply(&theme(id), &solid, true);
            for key in CONTROLS {
                let (fill, alpha) = parse_rgba(&t.color[key]).unwrap();
                assert_eq!(alpha, 1.0, "{id} {key}");
                assert!(contrast(rgb(&t, "textPrimary"), fill) >= 7.0, "{id} {key}");
            }
            let clear = apply(&theme(id), &Appearance { transparency: Some(100), ..solid }, true);
            assert_eq!(clear.color, t.color, "{id}");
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
    fn only_six_digit_hex_is_an_accent() {
        assert_eq!(parse_rgb("#2f6beb"), Some([0x2F, 0x6B, 0xEB]));
        for bad in ["2F6BEB", "#2F6", "#2F6BEB80", "#GG0000", ""] {
            assert_eq!(parse_rgb(bad), None, "{bad}");
        }
    }
}
