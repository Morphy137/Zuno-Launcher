//! The `color` token group as typed fields. One list drives the struct, the read from a theme
//! and the write back to CSS, so a token can never be added to one and forgotten in another.

#[cfg(test)]
use std::collections::BTreeMap;

use super::{Source, color::Rgba};

macro_rules! colors {
    ($($field:ident => $key:literal),* $(,)?) => {
        /// Every `--zuno-color-*` token except `wellGlow`, which is an opacity.
        #[derive(Clone, Debug, PartialEq)]
        pub struct Colors {
            $(pub $field: Rgba,)*
            /// Opacity of the blurred artwork glow inside the dock's media well.
            pub well_glow: f32,
        }

        impl Colors {
            /// Theme file keys, in the order of the struct.
            pub const KEYS: &'static [&'static str] = &[$($key,)* "wellGlow"];

            pub(super) fn read(src: &Source) -> Self {
                Self { $($field: src.color($key),)* well_glow: src.opacity("wellGlow") }
            }

            /// The colors on the way from `from` to these, at `t` (0..=1).
            pub(super) fn blended(&self, from: &Self, t: f32) -> Self {
                Self {
                    $($field: self.$field.mix(t, from.$field),)*
                    well_glow: from.well_glow + (self.well_glow - from.well_glow) * t,
                }
            }

            #[cfg(test)]
            pub(super) fn write(&self, out: &mut BTreeMap<&'static str, String>) {
                $(out.insert($key, self.$field.css());)*
                out.insert("wellGlow", self.well_glow.to_string());
            }
        }
    };
}

colors! {
    // Surfaces and the window backdrop
    surface => "surface",
    surface_top => "surfaceTop",
    surface_solid => "surfaceSolid",
    surface_notch => "surfaceNotch",
    backdrop => "backdrop",
    backdrop_top => "backdropTop",
    popup => "popup",
    scrim => "scrim",
    // Panels and cards
    panel => "panel",
    card => "card",
    card_top => "cardTop",
    card_bottom => "cardBottom",
    card_solid => "cardSolid",
    card_subtle => "cardSubtle",
    card_stroke => "cardStroke",
    // Text and glyphs
    text_primary => "textPrimary",
    text_secondary => "textSecondary",
    text_tertiary => "textTertiary",
    text_on_accent => "textOnAccent",
    glyph => "glyph",
    glyph_muted => "glyphMuted",
    // Accent
    accent => "accent",
    accent_top => "accentTop",
    accent_bottom => "accentBottom",
    accent_glyph => "accentGlyph",
    accent_glow => "accentGlow",
    mark_start => "markStart",
    mark_end => "markEnd",
    mark_glyph => "markGlyph",
    // Edges, fields and interaction states
    stroke => "stroke",
    stroke_strong => "strokeStrong",
    window_stroke => "windowStroke",
    highlight => "highlight",
    control => "control",
    control_hover => "controlHover",
    field_focus => "fieldFocus",
    subtle => "subtle",
    subtle_hover => "subtleHover",
    subtle_pressed => "subtlePressed",
    track => "track",
    toggle_off_knob => "toggleOffKnob",
    section_dot => "sectionDot",
    // Status and item kinds
    danger => "danger",
    success => "success",
    warning => "warning",
    icon_folder => "iconFolder",
    icon_script => "iconScript",
    // Resource series of the Open apps widget (CPU takes the accent)
    chart_memory => "chartMemory",
    chart_gpu => "chartGpu",
    // Dock depth (D2): sheen, recessed wells, notch
    sheen => "sheen",
    well => "well",
    well_shadow => "wellShadow",
    notch_hairline => "notchHairline",
    // Shadow colors (the dock, notch and flyout shadows are painted natively)
    shadow => "shadow",
    shadow_dock => "shadowDock",
    shadow_flyout => "shadowFlyout",
    shadow_menu => "shadowMenu",
    shadow_notch => "shadowNotch",
    shadow_popup => "shadowPopup",
    shadow_tooltip => "shadowTooltip",
}
