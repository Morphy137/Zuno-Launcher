//! Typed design tokens: the resolved theme as values instead of CSS strings.
//!
//! [`ResolvedTheme`] is built from a palette that [`personalize::apply`] has personalized, the
//! appearance options and the animations switch. It has no UI-framework dependency; converting to
//! a framework's types is the UI crate's job.
//!
//! The theme files keep their CSS-like value syntax (`12px`, `#RRGGBBAA`, `cubic-bezier(…)`,
//! `box-shadow` lists). The tests write every typed token back to that syntax
//! (`ResolvedTheme::css_variables`) and compare it with the string pipeline, so no value is lost
//! or misread. `docs/theme-tokens.md` has the inventory.

pub mod color;
mod colors;
pub mod motion;
pub mod shadow;
pub mod sizes;

use std::{collections::BTreeMap, time::Duration};

pub use color::{Gradient, Rgba, Stop};
pub use colors::Colors;
pub use motion::{CubicBezier, DurationToken, EasingToken, Motion};
pub use shadow::{Shadow, Shadows};

use crate::{
    config::{Appearance, Density, IconStyle, TileSize},
    material::{self, Recipe},
    personalize::{self, DockGeometry},
    theme::{DEFAULT_THEME_ID, Material, Materials, SurfaceTreatment, Theme},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

impl Scheme {
    /// The token the theme files and the pages use (`light` or `dark`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn is_dark(self) -> bool {
        self == Self::Dark
    }

    /// File name of a cached app icon (`<stem>-<size>[-light].png`): packaged apps ship a
    /// dark-glyph icon for light backgrounds (`appIconSources` in `icon-scheme.svelte.ts`).
    pub fn app_icon_file(self, stem: &str, size: u32) -> String {
        let suffix = if self.is_dark() { "" } else { "-light" };
        format!("{stem}-{size}{suffix}.png")
    }
}

/// How a theme draws app icons that come in light and dark variants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconMode {
    Color,
    Mono,
}

impl IconMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Mono => "mono",
        }
    }
}

/// Reads tokens out of a [`Theme`]; a missing or unusable token takes the default theme's value,
/// so resolving never fails.
pub(crate) struct Source<'a> {
    theme: &'a Theme,
    fallback: Theme,
}

type Group = fn(&Theme) -> &BTreeMap<String, String>;

impl<'a> Source<'a> {
    fn new(theme: &'a Theme) -> Self {
        Self { theme, fallback: Theme::resolve(DEFAULT_THEME_ID) }
    }

    fn read<T>(&self, group: Group, key: &str, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
        [self.theme, &self.fallback].into_iter().find_map(|t| group(t).get(key).and_then(|v| parse(v)))
    }

    fn color(&self, key: &str) -> Rgba {
        if let Some(color) = self.theme.color.get(key).and_then(|v| Rgba::parse(v)) {
            return color;
        }
        // Older custom themes lack dedicated control surface tokens; fall back to the theme's own
        // opaque control fills before falling back to the default (light) theme.
        let compat = match key {
            "control" => Some("cardSolid"),
            "controlHover" => Some("fieldFocus"),
            _ => None,
        };
        if let Some(color) = compat.and_then(|k| self.theme.color.get(k)).and_then(|v| Rgba::parse(v)) {
            return color;
        }
        self.fallback.color.get(key).and_then(|v| Rgba::parse(v)).unwrap_or(Rgba::TRANSPARENT)
    }

    fn opacity(&self, key: &str) -> f32 {
        self.read(|t| &t.color, key, |v| v.trim().parse::<f32>().ok()).unwrap_or(1.0)
    }

    fn shadow(&self, key: &str) -> Shadows {
        self.read(|t| &t.shadow, key, Shadows::parse).unwrap_or(Shadows::NONE)
    }

    fn px(&self, group: Group, key: &str) -> f32 {
        self.read(group, key, parse_px).unwrap_or(0.0)
    }

    fn font_weight(&self, key: &str) -> u16 {
        self.read(|t| &t.font, key, |v| v.trim().parse().ok()).unwrap_or(400)
    }

    fn duration(&self, key: &str) -> Duration {
        self.read(|t| &t.motion, key, motion::parse_ms).unwrap_or(Duration::ZERO)
    }

    fn easing(&self, key: &str) -> CubicBezier {
        self.read(|t| &t.motion, key, CubicBezier::parse).unwrap_or(CubicBezier::LINEAR)
    }

    fn families(&self) -> Vec<String> {
        self.read(|t| &t.font, "family", |v| Some(parse_families(v)).filter(|f| !f.is_empty())).unwrap_or_default()
    }
}

fn parse_px(value: &str) -> Option<f32> {
    value.trim().strip_suffix("px")?.trim().parse().ok()
}

#[cfg(test)]
fn css_px(value: f32) -> String {
    format!("{value}px")
}

/// `"Segoe UI Variable Text", "Segoe UI", system-ui` → the names without quotes.
fn parse_families(value: &str) -> Vec<String> {
    let (mut names, mut current, mut quote) = (Vec::new(), String::new(), None);
    for c in value.chars() {
        match (c, quote) {
            ('"' | '\'', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            (',', None) => names.push(std::mem::take(&mut current)),
            (c, _) => current.push(c),
        }
    }
    names.push(current);
    names.into_iter().map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()
}

#[cfg(test)]
fn css_families(names: &[String]) -> String {
    names
        .iter()
        .map(|n| if n.contains(char::is_whitespace) { format!("\"{n}\"") } else { n.clone() })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The `font` group. `families` is the fallback stack in order (CSS generic names such as
/// `system-ui` included); sizes are logical px.
#[derive(Clone, Debug, PartialEq)]
pub struct Fonts {
    pub families: Vec<String>,
    pub size_caption: f32,
    pub size_body: f32,
    pub size_control: f32,
    pub size_small: f32,
    pub size_subtitle: f32,
    pub weight_regular: u16,
    pub weight_semibold: u16,
}

impl Fonts {
    fn read(src: &Source) -> Self {
        let size = |key| src.px(|t| &t.font, key);
        Self {
            families: src.families(),
            size_caption: size("sizeCaption"),
            size_body: size("sizeBody"),
            size_control: size("sizeControl"),
            size_small: size("sizeSmall"),
            size_subtitle: size("sizeSubtitle"),
            weight_regular: src.font_weight("weightRegular"),
            weight_semibold: src.font_weight("weightSemibold"),
        }
    }

    #[cfg(test)]
    fn write(&self, out: &mut BTreeMap<&'static str, String>) {
        out.insert("family", css_families(&self.families));
        out.insert("sizeCaption", css_px(self.size_caption));
        out.insert("sizeBody", css_px(self.size_body));
        out.insert("sizeControl", css_px(self.size_control));
        out.insert("sizeSmall", css_px(self.size_small));
        out.insert("sizeSubtitle", css_px(self.size_subtitle));
        out.insert("weightRegular", self.weight_regular.to_string());
        out.insert("weightSemibold", self.weight_semibold.to_string());
    }
}

/// Corner radii, logical px (Settings › Personalization › Corners changes both).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    pub window: f32,
    pub control: f32,
}

impl Radii {
    fn read(src: &Source) -> Self {
        Self { window: src.px(|t| &t.radius, "window"), control: src.px(|t| &t.radius, "control") }
    }

    #[cfg(test)]
    fn write(&self, out: &mut BTreeMap<&'static str, String>) {
        out.insert("window", css_px(self.window));
        out.insert("control", css_px(self.control));
    }
}

macro_rules! shadow_tokens {
    ($($field:ident => $key:literal),* $(,)?) => {
        /// Every `--zuno-shadow-*` token: layered `box-shadow` values (depth, top highlight, glow).
        #[derive(Clone, Debug, PartialEq)]
        pub struct ShadowTokens {
            $(pub $field: Shadows,)*
        }

        impl ShadowTokens {
            fn read(src: &Source) -> Self {
                Self { $($field: src.shadow($key),)* }
            }

            #[cfg(test)]
            fn write(&self, out: &mut BTreeMap<&'static str, String>) {
                $(out.insert($key, self.$field.css());)*
            }
        }
    };
}

shadow_tokens! {
    card => "card",
    card_raised => "cardRaised",
    setting_card => "settingCard",
    folder => "folder",
    field => "field",
    control => "control",
    keycap => "keycap",
    toggle => "toggle",
    indicator => "indicator",
    success => "success",
    mark => "mark",
}

impl Motion {
    fn read(src: &Source, enabled: bool) -> Self {
        Self {
            enabled,
            faster: src.duration("durationFaster"),
            fast: src.duration("durationFast"),
            normal: src.duration("durationNormal"),
            slow: src.duration("durationSlow"),
            enter: src.easing("easingEnter"),
            exit: src.easing("easingExit"),
            standard: src.easing("easingStandard"),
            spring: src.easing("easingSpring"),
            bounce: src.easing("easingBounce"),
        }
    }

    #[cfg(test)]
    fn write(&self, out: &mut BTreeMap<&'static str, String>) {
        out.insert("durationFaster", motion::css_ms(self.faster));
        out.insert("durationFast", motion::css_ms(self.fast));
        out.insert("durationNormal", motion::css_ms(self.normal));
        out.insert("durationSlow", motion::css_ms(self.slow));
        out.insert("easingEnter", self.enter.css());
        out.insert("easingExit", self.exit.css());
        out.insert("easingStandard", self.standard.css());
        out.insert("easingSpring", self.spring.css());
        out.insert("easingBounce", self.bounce.css());
    }
}

/// Hub tile metrics, logical px (`tileMetrics()` of `app/src/lib/layout.svelte.ts`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileMetrics {
    pub width: f32,
    pub height: f32,
    /// App icon size.
    pub icon: f32,
    /// Set folder tile and its mini icons.
    pub folder: f32,
    pub mini: f32,
    /// Inset of the 2×2 mini icons inside the folder.
    pub folder_pad: f32,
    /// Grid gap between tiles.
    pub gap: f32,
}

impl TileMetrics {
    /// Medium, labelled and comfortable is the v8 grid (126 × 84, 32 px icons).
    pub fn new(size: TileSize, labels: bool, density: Density) -> Self {
        let (width, height, icon, folder, mini) = match size {
            TileSize::Small => (100.0, 72.0, 24.0, 34.0, 11.0),
            TileSize::Medium => (126.0, 84.0, 32.0, 42.0, 13.0),
            TileSize::Large => (150.0, 104.0, 44.0, 54.0, 17.0),
        };
        let compact = density == Density::Compact;
        let pick = |full: f32, tight: f32| if compact { full - tight } else { full };
        // Without labels a tile is a square around its icon.
        let square = (folder * 1.6f32).round();
        // Medium keeps the v8 inset; other sizes centre two mini icons and their 3 px gap.
        let folder_pad = if size == TileSize::Medium { 6.0 } else { (folder - 2.0 * mini - 3.0) / 2.0 };
        Self {
            width: if labels { pick(width, 8.0) } else { pick(square, 6.0) },
            height: if labels { pick(height, 10.0) } else { pick(square, 6.0) },
            icon,
            folder,
            mini,
            folder_pad,
            gap: if compact { 2.0 } else { 4.0 },
        }
    }
}

/// Personalization › Layout, resolved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub tile_size: TileSize,
    pub labels: bool,
    pub density: Density,
    pub tile: TileMetrics,
    /// Row height of Recent, All apps and search (36, compact 30).
    pub row_height: f32,
    /// Gap between those rows (2, compact 0).
    pub row_gap: f32,
}

impl Layout {
    fn new(prefs: &Appearance) -> Self {
        let compact = prefs.density == Density::Compact;
        Self {
            tile_size: prefs.tile_size,
            labels: prefs.labels,
            density: prefs.density,
            tile: TileMetrics::new(prefs.tile_size, prefs.labels, prefs.density),
            row_height: if compact { 30.0 } else { 36.0 },
            row_gap: if compact { 0.0 } else { 2.0 },
        }
    }
}

/// The vertical gradients the stylesheets compose from color tokens.
#[derive(Clone, Debug, PartialEq)]
pub struct Gradients {
    /// Window background over the DWM material: `backdropTop` → `backdrop`.
    pub window_backdrop: Gradient,
    /// Window background of a solid window and the dock's capsule: `surfaceTop` → `surfaceSolid`.
    pub window_solid: Gradient,
    /// Menus, dropdowns, dialogs and the quick flyout: `surfaceTop` → `popup`.
    pub popup: Gradient,
    /// The card of every dock preview (the popup surface), so the glide between two kinds never
    /// changes its fill.
    pub preview: Gradient,
    /// Tiles, set folders and setting cards: `cardTop` → `cardBottom`.
    pub card: Gradient,
    /// Toggles, primary buttons and the media play button: `accentTop` → `accentBottom`.
    pub accent: Gradient,
    /// The Zuno mark: `markStart` → `markEnd`.
    pub mark: Gradient,
}

impl Gradients {
    fn new(colors: &Colors) -> Self {
        let gradient = |top: Rgba, bottom: Rgba| Gradient::vertical(top, bottom);
        Self {
            window_backdrop: gradient(colors.backdrop_top, colors.backdrop),
            window_solid: gradient(colors.surface_top, colors.surface_solid),
            popup: gradient(colors.surface_top, colors.popup),
            preview: gradient(colors.surface_top, colors.popup),
            card: gradient(colors.card_top, colors.card_bottom),
            accent: gradient(colors.accent_top, colors.accent_bottom),
            mark: gradient(colors.mark_start, colors.mark_end),
        }
    }
}

/// The dock's D2 look (glass slab, recessed wells) as values; shapes in logical px.
#[derive(Clone, Debug, PartialEq)]
pub struct DockLook {
    /// Concave shoulder, bottom corner, top gap and top outer corner radius of the expanded dock.
    pub shoulder: f32,
    pub corner: f32,
    pub top_gap: f32,
    pub top_corner: f32,
    /// One vertical gradient over the full dock height, shoulders included: `surfaceSolid` at the
    /// screen edge to `surfaceTop`.
    pub slab: Gradient,
    /// Soft sheen on the lower half (clear until 40 %, then `sheen`).
    pub sheen: Gradient,
    /// The 1 px inner rim light along the whole outline.
    pub rim: Rgba,
    /// The soft outer shadow painted by the shadow window (0 12 32).
    pub body_shadow: Shadow,
    /// Drop shadows of an app icon at rest and while hovered (the CSS `drop-shadow` filters).
    pub icon_shadow: [Shadow; 2],
    pub icon_shadow_hover: [Shadow; 2],
    pub well: Rgba,
    pub well_radius: f32,
    pub well_height: f32,
    /// Shadow carved at the top of a well plus the light lip at its bottom.
    pub well_shadows: Shadows,
    /// Opacity of the blurred artwork glow inside the media well.
    pub well_glow: f32,
    pub artwork_shadows: Shadows,
    /// The engraved separator: a 1 px `strokeStrong` rim and a 1 px `highlight` beside it.
    pub divider: [Rgba; 2],
    /// The slab's colour along its lower edge: `surfaceTop` under the full sheen. The drip label,
    /// which grows out of that edge, is painted in it so the two read as one surface.
    pub edge: Rgba,
    pub drip_shadow: Shadow,
}

impl DockLook {
    fn new(colors: &Colors, geometry: DockGeometry, well_radius: f32) -> Self {
        let c = colors;
        let well_shadows =
            Shadows(vec![Shadow::inset(0.0, 2.0, 4.0, c.well_shadow), Shadow::inset(0.0, -1.0, 0.0, c.highlight)]);
        Self {
            shoulder: geometry.shoulder as f32,
            corner: geometry.corner as f32,
            top_gap: geometry.top_gap as f32,
            top_corner: geometry.top_corner as f32,
            slab: Gradient::vertical(c.surface_solid, c.surface_top),
            sheen: Gradient {
                stops: vec![
                    Stop { at: 0.0, color: Rgba::TRANSPARENT },
                    Stop { at: 0.4, color: Rgba::TRANSPARENT },
                    Stop { at: 1.0, color: c.sheen },
                ],
            },
            rim: c.highlight,
            body_shadow: Shadow::new(0.0, 12.0, 32.0, c.shadow_dock),
            icon_shadow: [Shadow::new(0.0, 1.0, 1.0, c.shadow_menu), Shadow::new(0.0, 4.0, 6.0, c.shadow)],
            icon_shadow_hover: [Shadow::new(0.0, 1.0, 1.0, c.shadow_menu), Shadow::new(0.0, 6.0, 8.0, c.shadow)],
            well: c.well,
            well_radius,
            well_height: sizes::WELL_HEIGHT,
            well_shadows,
            well_glow: c.well_glow,
            artwork_shadows: Shadows(vec![
                Shadow::new(0.0, 2.0, 5.0, c.well_shadow),
                Shadow::inset(0.0, 1.0, 0.0, c.highlight),
            ]),
            divider: [c.stroke_strong, c.highlight],
            edge: Rgba { a: 255, ..c.sheen }.mix(f32::from(c.sheen.a) / 255.0, c.surface_top),
            drip_shadow: Shadow::new(0.0, 12.0, 9.0, c.shadow),
        }
    }
}

/// A theme with the personalization options applied, as typed values.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTheme {
    pub id: String,
    pub treatment: SurfaceTreatment,
    pub scheme: Scheme,
    pub materials: Materials,
    /// What the window material is composed of; `None` for a solid window that does not move.
    pub recipe: Option<Recipe>,
    pub icon_mode: IconMode,
    /// Windows 11 rounds the window's corners (the window radius is not 0).
    pub rounded_window: bool,
    pub fonts: Fonts,
    pub radii: Radii,
    pub colors: Colors,
    pub shadows: ShadowTokens,
    pub gradients: Gradients,
    pub dock: DockLook,
    pub motion: Motion,
    pub layout: Layout,
    /// Which glyph set variants the UI shows (Duotone with highlight, Fluent Color, Monochrome).
    pub icons: IconStyle,
    /// Interface size as a factor (1.0 = 100 %), on top of the Windows display scaling.
    pub ui_scale: f32,
}

impl ResolvedTheme {
    /// `theme` must already be personalized ([`personalize::apply`]); `animations` is whether
    /// anything animates ([`personalize::animations_on`]).
    pub fn new(theme: &Theme, prefs: &Appearance, animations: bool) -> Self {
        let src = Source::new(theme);
        let colors = Colors::read(&src);
        let radii = Radii::read(&src);
        let gradients = Gradients::new(&colors);
        Self {
            id: theme.id.clone(),
            treatment: theme.treatment,
            scheme: if theme.is_dark() { Scheme::Dark } else { Scheme::Light },
            materials: theme.material.clone(),
            recipe: Recipe::new(
                theme.material.window,
                theme.transparency.unwrap_or(material::DEFAULT_TRANSPARENCY),
                &colors,
                theme.is_dark(),
                personalize::background_moves(prefs, animations),
            ),
            icon_mode: if theme.icon_mode == "color" { IconMode::Color } else { IconMode::Mono },
            rounded_window: personalize::rounded_window(theme),
            fonts: Fonts::read(&src),
            shadows: ShadowTokens::read(&src),
            gradients,
            dock: DockLook::new(&colors, personalize::dock_geometry(prefs.dock_shape), radii.window),
            radii,
            motion: Motion::read(&src, animations),
            layout: Layout::new(prefs),
            icons: prefs.icons,
            ui_scale: prefs.ui_scale as f32 / 100.0,
            colors,
        }
    }

    /// Personalizes the palette `base` with `prefs` and resolves it. `windows_animations` is the
    /// Windows "Animation effects" setting.
    pub fn resolve(base: &Theme, prefs: &Appearance, windows_animations: bool) -> Self {
        let personalized = personalize::apply(base, prefs, windows_animations);
        Self::new(&personalized, prefs, personalize::animations_on(prefs.motion, windows_animations))
    }

    /// A palette with the default options (theme previews).
    pub fn of_palette(base: &Theme) -> Self {
        Self::resolve(base, &Appearance::default(), true)
    }

    /// This theme with its colors still on the way from `from`, at `t` (0..=1): what a change of
    /// theme or material shows while it glides.
    pub fn blended(&self, from: &Self, t: f32) -> Self {
        let colors = self.colors.blended(&from.colors, t);
        Self { gradients: Gradients::new(&colors), colors, ..self.clone() }
    }

    /// The window or dock material (the dock never uses a DWM backdrop).
    pub fn material(&self, dock: bool) -> Material {
        if dock { self.materials.dock } else { self.materials.window }
    }

    /// `(--zuno-<group>-<kebab-key>, value)` pairs, e.g. `--zuno-color-text-primary`, group then
    /// key: every token written back to the theme files' syntax (the tests' round-trip oracle).
    #[cfg(test)]
    pub fn css_variables(&self) -> Vec<(String, String)> {
        let tokens = || BTreeMap::<&'static str, String>::new();
        let (mut font, mut radius, mut color, mut shadow, mut motion) =
            (tokens(), tokens(), tokens(), tokens(), tokens());
        self.fonts.write(&mut font);
        self.radii.write(&mut radius);
        self.colors.write(&mut color);
        self.shadows.write(&mut shadow);
        self.motion.write(&mut motion);
        let groups = [("font", font), ("radius", radius), ("color", color), ("shadow", shadow), ("motion", motion)];
        groups
            .into_iter()
            .flat_map(|(group, tokens)| {
                tokens.into_iter().map(move |(k, v)| (format!("--zuno-{group}-{}", crate::theme::kebab(k)), v))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
