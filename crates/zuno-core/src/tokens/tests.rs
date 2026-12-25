use std::time::Duration;

use super::*;
use crate::{
    config::{Corners, DockShape, MaterialPref, MotionPref},
    personalize::{ACCENT_PRESETS, animations_on, apply},
    theme::{ADAPTIVE_ID, CHOICES, ThemeChoice},
    user_themes::UserTheme,
};

/// The variables built straight from the palette's string maps: the oracle the typed output,
/// written back, must match byte for byte.
fn legacy_css_variables(theme: &Theme) -> Vec<(String, String)> {
    [
        ("font", &theme.font),
        ("radius", &theme.radius),
        ("color", &theme.color),
        ("shadow", &theme.shadow),
        ("motion", &theme.motion),
    ]
    .into_iter()
    .flat_map(|(group, tokens)| {
        tokens.iter().map(move |(k, v)| (format!("--zuno-{group}-{}", crate::theme::kebab(k)), v.clone()))
    })
    .collect()
}

fn palettes() -> Vec<Theme> {
    CHOICES.iter().filter(|id| **id != ADAPTIVE_ID).map(|id| Theme::builtin(id).unwrap()).collect()
}

/// Default options plus the extremes of every option that changes a token.
fn option_sets() -> Vec<Appearance> {
    let base = Appearance::default;
    let mut sets = vec![base()];
    for accent in ACCENT_PRESETS.iter().copied().chain(["#FFF200", "#101010", "#FFFFFF"]) {
        sets.push(Appearance { accent: Some(accent.into()), ..base() });
    }
    for material in [
        MaterialPref::Mica,
        MaterialPref::MicaAlt,
        MaterialPref::Acrylic,
        MaterialPref::LiquidGlass,
        MaterialPref::Aurora,
        MaterialPref::Solid,
    ] {
        for transparency in [None, Some(0), Some(50), Some(100)] {
            sets.push(Appearance { material, transparency, ..base() });
        }
    }
    for corners in [Corners::Sharp, Corners::Default, Corners::Rounded] {
        sets.push(Appearance { corners, ..base() });
    }
    for motion in [MotionPref::System, MotionPref::Full, MotionPref::Reduced, MotionPref::Off] {
        sets.push(Appearance { motion, ..base() });
    }
    for (tile_size, labels, density) in [
        (TileSize::Small, false, Density::Compact),
        (TileSize::Large, true, Density::Comfortable),
        (TileSize::Large, false, Density::Compact),
    ] {
        sets.push(Appearance { tile_size, labels, density, icons: IconStyle::Phosphor, ui_scale: 150, ..base() });
    }
    // Everything at once, at the extremes.
    sets.push(Appearance {
        accent: Some("#FFF200".into()),
        material: MaterialPref::Acrylic,
        transparency: Some(100),
        corners: Corners::Sharp,
        motion: MotionPref::Reduced,
        ..base()
    });
    sets
}

#[test]
fn css_variables_match_the_string_pipeline_for_every_theme_and_option() {
    for base in palettes() {
        for prefs in option_sets() {
            for windows_animations in [true, false] {
                let personalized = apply(&base, &prefs, windows_animations);
                let resolved = ResolvedTheme::resolve(&base, &prefs, windows_animations);
                assert_eq!(
                    resolved.css_variables(),
                    legacy_css_variables(&personalized),
                    "{} {prefs:?} animations={windows_animations}",
                    base.id
                );
            }
        }
    }
}

#[test]
fn css_variables_match_for_user_themes_and_the_palette_helper() {
    let mut current = Theme::resolve("graphite");
    current.color.insert("accent".into(), "#E5583E".into());
    current.radius.insert("window".into(), "12px".into());
    let user = UserTheme::capture("user-ember", "Ember", "graphite", &current);
    let theme =
        ThemeChoice::parse("user-ember", std::slice::from_ref(&user)).resolve(false, std::slice::from_ref(&user));
    let dressed = |palette: &Theme| legacy_css_variables(&apply(palette, &Appearance::default(), true));
    assert_eq!(ResolvedTheme::of_palette(&theme).css_variables(), dressed(&theme));
    for palette in palettes() {
        assert_eq!(
            ResolvedTheme::of_palette(&palette).css_variables(),
            dressed(&palette),
            "{}",
            palette.id
        );
    }
}

#[test]
fn every_theme_token_has_a_typed_counterpart() {
    let frost = Theme::resolve("frost");
    let color_keys: Vec<_> = frost.color.keys().map(String::as_str).collect();
    let mut typed: Vec<_> = Colors::KEYS.to_vec();
    typed.sort_unstable();
    assert_eq!(typed, color_keys);
    // Counts per group; the CSS parity test proves each key and value is written back.
    let vars = ResolvedTheme::of_palette(&frost).css_variables();
    let count = |group: &str| vars.iter().filter(|(k, _)| k.starts_with(&format!("--zuno-{group}-"))).count();
    assert_eq!(
        [count("font"), count("radius"), count("color"), count("shadow"), count("motion")],
        [frost.font.len(), frost.radius.len(), frost.color.len(), frost.shadow.len(), frost.motion.len()]
    );
}

#[test]
fn frost_resolves_to_the_v11_values() {
    let t = ResolvedTheme::of_palette(&Theme::resolve("frost"));
    assert_eq!(t.scheme, Scheme::Light);
    assert_eq!(t.icon_mode, IconMode::Mono);
    assert_eq!(t.materials, Materials { window: Material::Mica, dock: Material::Solid });
    assert_eq!(t.colors.accent, Rgba::new(0x2F, 0x6B, 0xEB, 255));
    assert_eq!(t.colors.highlight, Rgba::new(255, 255, 255, 0xCC));
    assert_eq!(t.colors.sheen, Rgba::new(0x62, 0xBE, 0xED, 0x24));
    assert_eq!(t.colors.well, Rgba::new(0xCB, 0xE3, 0xEF, 255));
    assert_eq!(t.colors.well_glow, 0.45);
    assert_eq!((t.radii.window, t.radii.control), (10.0, 5.0));
    assert_eq!(t.fonts.families, ["Segoe UI Variable Text", "Segoe UI", "system-ui", "sans-serif"]);
    assert_eq!((t.fonts.size_body, t.fonts.weight_semibold), (14.0, 600));
    assert_eq!(t.shadows.card_raised.layers().len(), 3);
    assert!(t.shadows.card_raised.layers()[2].inset);
    assert_eq!(t.shadows.indicator, Shadows::NONE);
    assert_eq!(t.ui_scale, 1.0);
    assert!(t.rounded_window);
}

#[test]
fn midnight_dock_look_uses_its_own_tokens() {
    let t = ResolvedTheme::of_palette(&Theme::resolve("midnight"));
    assert_eq!(t.scheme, Scheme::Dark);
    assert_eq!(t.dock.well, Rgba::new(0x09, 0x0C, 0x1C, 255));
    assert_eq!(t.dock.sheen.bottom(), Rgba::new(0xC9, 0xB8, 0xFF, 0x18));
    assert_eq!(t.dock.well_glow, 0.6);
    assert_eq!(t.dock.slab.top(), t.colors.surface_solid);
    assert_eq!(t.dock.slab.bottom(), t.colors.surface_top);
    assert_eq!((t.dock.shoulder, t.dock.corner, t.dock.top_gap, t.dock.top_corner), (10.0, 10.0, 0.0, 0.0));
    assert_eq!(t.dock.well_shadows.layers()[0], Shadow::inset(0.0, 2.0, 4.0, t.colors.well_shadow));
    assert_eq!((t.dock.well_radius, t.dock.well_height), (8.0, 34.0));
}

#[test]
fn the_dock_edge_is_surface_top_under_the_full_sheen() {
    let graphite = ResolvedTheme::of_palette(&Theme::resolve("graphite"));
    assert_eq!(graphite.dock.edge, Rgba::new(74, 83, 85, 255));
    let frost = ResolvedTheme::of_palette(&Theme::resolve("frost"));
    assert_eq!(frost.dock.edge, Rgba::new(225, 243, 252, 255));
    let mixed = Rgba::new(255, 0, 0, 255).mix(0.5, Rgba::new(0, 0, 255, 0));
    assert_eq!(mixed, Rgba::new(255, 0, 0, 128), "premultiplied: the transparent side adds no color");
}

#[test]
fn motion_tokens_match_decisions_md() {
    let m = ResolvedTheme::of_palette(&Theme::resolve("frost")).motion;
    assert!(m.enabled);
    assert_eq!(
        [m.faster, m.fast, m.normal, m.slow].map(|d| d.as_millis()),
        [120, 190, 280, 380],
        "faster, fast, normal, slow"
    );
    assert_eq!(m.enter, CubicBezier::new(0.22, 0.9, 0.32, 1.0));
    assert_eq!(m.exit, CubicBezier::new(0.55, 0.0, 0.8, 0.4));
    assert_eq!(m.spring, CubicBezier::new(0.22, 1.15, 0.36, 1.0));
    assert_eq!(m.bounce, CubicBezier::new(0.22, 1.22, 0.36, 1.0));
    assert_eq!(m.standard, CubicBezier::new(0.33, 0.0, 0.67, 1.0));
    assert_eq!(m.duration(DurationToken::Normal), Duration::from_millis(280));
    assert_eq!(m.easing(EasingToken::Exit), m.exit);
    assert_eq!(m.dock_content_delay(), Duration::from_millis(112));
    assert_eq!(m.stagger(), Duration::from_millis(10));
}

#[test]
fn motion_options_reach_the_typed_values() {
    let motion = |pref, windows| {
        ResolvedTheme::resolve(&Theme::resolve("frost"), &Appearance { motion: pref, ..Default::default() }, windows)
            .motion
    };
    let off = motion(MotionPref::Off, true);
    assert!(!off.enabled);
    assert_eq!(off.duration(DurationToken::Slow), Duration::ZERO);
    assert_eq!(motion(MotionPref::System, false).normal, Duration::ZERO);
    assert!(motion(MotionPref::System, true).enabled);
    let reduced = motion(MotionPref::Reduced, true);
    assert_eq!(reduced.normal, Duration::from_millis(168));
    assert_eq!((reduced.spring, reduced.bounce), (reduced.enter, reduced.enter));
    assert_eq!(motion(MotionPref::Full, false).normal, Duration::from_millis(280));
    for (pref, windows) in [(MotionPref::System, false), (MotionPref::Full, true), (MotionPref::Off, false)] {
        assert_eq!(motion(pref, windows).enabled, animations_on(pref, windows));
    }
}

#[test]
fn easing_solver_matches_the_css_curves() {
    let ease = CubicBezier::new(0.25, 0.1, 0.25, 1.0);
    assert!((ease.ease(0.5) - 0.8024).abs() < 1e-3);
    for curve in [CubicBezier::LINEAR, CubicBezier::new(0.22, 0.9, 0.32, 1.0), CubicBezier::new(0.55, 0.0, 0.8, 0.4)] {
        assert_eq!((curve.ease(0.0), curve.ease(1.0)), (0.0, 1.0));
        let samples: Vec<f32> = (0..=20).map(|i| curve.ease(i as f32 / 20.0)).collect();
        assert!(samples.windows(2).all(|w| w[0] <= w[1] + 1e-6), "{curve:?} is monotonic");
    }
    assert!((CubicBezier::LINEAR.ease(0.3) - 0.3).abs() < 1e-5);
    let spring = CubicBezier::new(0.22, 1.15, 0.36, 1.0);
    assert!((0..=20).any(|i| spring.ease(i as f32 / 20.0) > 1.0), "the spring overshoots");
    assert_eq!(CubicBezier::parse("cubic-bezier(0.22, 0.9, 0.32, 1)"), Some(CubicBezier::new(0.22, 0.9, 0.32, 1.0)));
    assert_eq!(CubicBezier::parse("ease"), None);
    assert_eq!(CubicBezier::parse("cubic-bezier(2, 0, 0, 1)"), None, "x must stay in 0..=1");
}

#[test]
fn tile_metrics_match_the_svelte_layout() {
    let m = |size, labels, density| TileMetrics::new(size, labels, density);
    let v8 = m(TileSize::Medium, true, Density::Comfortable);
    assert_eq!(
        (v8.width, v8.height, v8.icon, v8.folder, v8.mini, v8.folder_pad, v8.gap),
        (126.0, 84.0, 32.0, 42.0, 13.0, 6.0, 4.0)
    );
    let compact = m(TileSize::Medium, true, Density::Compact);
    assert_eq!((compact.width, compact.height, compact.gap), (118.0, 74.0, 2.0));
    let small = m(TileSize::Small, false, Density::Comfortable);
    assert_eq!((small.width, small.height, small.folder_pad), (54.0, 54.0, 4.5));
    let large = m(TileSize::Large, false, Density::Compact);
    assert_eq!((large.width, large.height, large.folder_pad), (80.0, 80.0, 8.5));
    let layout = ResolvedTheme::of_palette(&Theme::resolve("frost")).layout;
    assert_eq!((layout.row_height, layout.row_gap), (36.0, 2.0));
    let tight = Layout::new(&Appearance { density: Density::Compact, ..Default::default() });
    assert_eq!((tight.row_height, tight.row_gap), (30.0, 0.0));
}

#[test]
fn personalization_lands_in_the_typed_values() {
    let prefs = Appearance {
        accent: Some("#D9367A".into()),
        corners: Corners::Rounded,
        dock_shape: DockShape::FloatingIsland,
        ui_scale: 125,
        icons: IconStyle::Tabler,
        ..Default::default()
    };
    let t = ResolvedTheme::resolve(&Theme::resolve("graphite"), &prefs, true);
    assert_eq!(Some(t.colors.accent), Rgba::parse(&apply(&Theme::resolve("graphite"), &prefs, true).color["accent"]));
    assert_eq!((t.radii.window, t.radii.control), (12.0, 8.0));
    assert_eq!((t.dock.shoulder, t.dock.corner, t.dock.top_gap, t.dock.top_corner), (0.0, 16.0, 6.0, 16.0));
    assert_eq!((t.ui_scale, t.icons), (1.25, IconStyle::Tabler));
    let sharp = ResolvedTheme::resolve(
        &Theme::resolve("frost"),
        &Appearance { corners: Corners::Sharp, dock_shape: DockShape::FlushTab, ..Default::default() },
        true,
    );
    assert!(!sharp.rounded_window);
    assert_eq!(
        (sharp.dock.shoulder, sharp.dock.corner, sharp.dock.top_gap, sharp.dock.top_corner),
        (0.0, 16.0, 0.0, 0.0)
    );
    let solid = ResolvedTheme::resolve(
        &Theme::resolve("frost"),
        &Appearance { material: MaterialPref::Acrylic, ..Default::default() },
        true,
    );
    assert_eq!((solid.material(false), solid.material(true)), (Material::Acrylic, Material::Solid));
}

#[test]
fn colors_parse_and_print_the_theme_forms() {
    assert_eq!(Rgba::parse("#2F6BEB"), Some(Rgba::new(0x2F, 0x6B, 0xEB, 255)));
    assert_eq!(Rgba::parse("#2f6beb1a").map(Rgba::css).as_deref(), Some("#2F6BEB1A"));
    assert_eq!(Rgba::parse("rgba(0, 0, 0, 0.2)"), Some(Rgba::new(0, 0, 0, 51)));
    assert_eq!(Rgba::parse("rgb(255,128,0)").map(Rgba::css).as_deref(), Some("#FF8000"));
    for bad in ["", "#12", "red", "rgb(1,2)", "rgba(a,b,c,d)"] {
        assert_eq!(Rgba::parse(bad), None, "{bad}");
    }
    assert_eq!(Rgba::new(0, 0, 0, 255).to_f32(), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(Rgba::new(10, 20, 30, 200).with_opacity(0.5).a, 100);
}

#[test]
fn shadows_round_trip_and_reject_unknown_syntax() {
    for css in [
        "none",
        "0 1px 2px #1B263B0D, inset 0 1px 0 #FFFFFFB3",
        "inset 0 -1px 0 #00000040, inset 0 1px 0 #FFFFFF0C",
        "0 12px 32px 2px #1B263B1C",
    ] {
        assert_eq!(Shadows::parse(css).unwrap().css(), css);
    }
    assert_eq!(Shadows::parse("0 2px 4px rgba(0, 0, 0, 0.2)").unwrap().css(), "0 2px 4px #00000033");
    assert_eq!(Shadows::parse("NONE"), Some(Shadows::NONE));
    for bad in ["", "0 1px", "1px 2px 3px 4px 5px #000000", "0 1px 2px", "0 1em 2px #000000", "url(x)"] {
        assert_eq!(Shadows::parse(bad), None, "{bad}");
    }
}

#[test]
fn a_broken_token_takes_the_default_themes_value() {
    let mut theme = Theme::resolve("midnight");
    theme.color.insert("accent".into(), "not a color".into());
    theme.color.remove("sheen");
    theme.shadow.insert("card".into(), "bogus".into());
    theme.motion.insert("easingEnter".into(), "ease-in".into());
    let t = ResolvedTheme::of_palette(&theme);
    let frost = ResolvedTheme::of_palette(&Theme::resolve("frost"));
    assert_eq!(t.colors.accent, frost.colors.accent);
    assert_eq!(t.colors.sheen, frost.colors.sheen);
    assert_eq!(t.shadows.card, frost.shadows.card);
    assert_eq!(t.motion.enter, frost.motion.enter);
    assert_eq!(t.colors.surface_solid, ResolvedTheme::of_palette(&Theme::resolve("midnight")).colors.surface_solid);
}

#[test]
fn missing_control_tokens_fall_back_to_own_theme_fills() {
    let mut theme = Theme::resolve("graphite");
    theme.color.remove("control");
    theme.color.remove("controlHover");
    let t = ResolvedTheme::of_palette(&theme);
    assert_eq!(t.colors.control, t.colors.card_solid);
    assert_eq!(t.colors.control_hover, t.colors.field_focus);
}

#[test]
fn every_theme_and_option_resolves_to_sane_values() {
    for base in palettes() {
        for prefs in option_sets() {
            let t = ResolvedTheme::resolve(&base, &prefs, true);
            assert_eq!(t.scheme.is_dark(), base.is_dark());
            assert!(t.colors.well_glow > 0.0 && t.colors.well_glow <= 1.0);
            assert!(t.fonts.size_body > 0.0 && !t.fonts.families.is_empty());
            assert!(t.dock.shoulder + t.dock.corner < 40.0);
            assert!(t.gradients.card.top().a > 0 && t.dock.slab.top().a == 255, "{} {prefs:?}", base.id);
            assert!(t.motion.enabled || t.motion.duration(DurationToken::Normal).is_zero());
        }
    }
}

#[test]
fn app_icons_follow_the_scheme() {
    assert_eq!(Scheme::Light.app_icon_file("ab12", 32), "ab12-32-light.png");
    assert_eq!(Scheme::Dark.app_icon_file("ab12", 64), "ab12-64.png");
}

#[test]
fn built_in_palettes_have_distinct_surfaces_and_wells() {
    let ids = ["frost", "graphite", "midnight", "aurora", "ember", "forest", "sand", "rose"];
    for key in ["surfaceSolid", "surfaceTop", "well", "panel", "markStart", "popup"] {
        let values: std::collections::HashSet<_> = ids.iter().map(|id| Theme::resolve(id).color[key].clone()).collect();
        assert_eq!(values.len(), ids.len(), "{key} should distinguish every theme");
    }
}
