//! The theme bridge: `zuno_core::tokens::ResolvedTheme` as a GPUI global with GPUI types.
//!
//! Components read [`Theme::of`] while rendering. [`Theme::set`] swaps the tokens (theme,
//! accent, corners, interface size, motion…) and redraws every window, so a change in
//! Personalization shows at once without rebuilding any view.

use std::collections::HashSet;
use std::sync::Arc;

use zuno_core::tokens::{Gradient, ResolvedTheme, Rgba, Shadow, Shadows, sizes::Elevation};
use zuno_shell::gpui::{
    App, Background, BorrowAppContext, BoxShadow, Font, FontWeight, Global, Hsla, Pixels, SharedString, Window,
    WindowId, font, linear_color_stop, linear_gradient, point, px,
};

/// The window radius of the default Corners setting.
const DEFAULT_WINDOW_RADIUS: f32 = 8.0;

/// Families tried when none of the theme's families is installed (DirectWrite names).
const SYSTEM_FAMILIES: [&str; 2] = ["Segoe UI Variable Text", "Segoe UI"];

/// CSS generic family names: they are not DirectWrite families.
const GENERIC_FAMILIES: [&str; 5] = ["system-ui", "sans-serif", "serif", "monospace", "-apple-system"];

/// Text sizes of the `font` token group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextSize {
    /// 11 px: secondary lines of setting cards.
    Small,
    /// 12 px: tiles, menus, hints.
    Caption,
    /// 13 px: section titles, dialog titles.
    Body,
    /// 14 px: buttons, fields, card titles.
    Control,
    /// 20 px: page titles.
    Subtitle,
}

#[derive(Clone, Debug)]
pub struct Theme {
    tokens: Arc<ResolvedTheme>,
    font_family: SharedString,
}

impl Global for Theme {}

struct WidgetThemes {
    theme: Theme,
    windows: HashSet<WindowId>,
}

impl Global for WidgetThemes {}

impl Theme {
    /// `installed` lists the DirectWrite families available (`TextSystem::all_font_names`).
    pub fn new(tokens: ResolvedTheme, installed: &[String]) -> Self {
        let font_family = pick_family(&tokens.fonts.families, installed).into();
        Self { tokens: Arc::new(tokens), font_family }
    }

    /// The active theme. Panics before [`crate::init`].
    pub fn of(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn for_window<'a>(window: &Window, cx: &'a App) -> &'a Self {
        cx.try_global::<WidgetThemes>()
            .filter(|themes| themes.windows.contains(&window.window_handle().window_id()))
            .map_or_else(|| Self::of(cx), |themes| &themes.theme)
    }

    pub fn widget(cx: &App) -> &Self {
        cx.try_global::<WidgetThemes>().map_or_else(|| Self::of(cx), |themes| &themes.theme)
    }

    /// The theme of the desktop widgets, at their own scale.
    pub fn set_widget(tokens: ResolvedTheme, cx: &mut App) {
        let theme = Self::of(cx).with_tokens(tokens);
        if cx.try_global::<WidgetThemes>().is_some() {
            cx.update_global::<WidgetThemes, _>(|widgets, _| widgets.theme = theme);
        } else {
            cx.set_global(WidgetThemes { theme, windows: HashSet::new() });
        }
    }

    pub fn register_widget_window(window: &Window, cx: &mut App) {
        if cx.try_global::<WidgetThemes>().is_none() {
            Self::set_widget(Self::of(cx).tokens().clone(), cx);
        }
        let id = window.window_handle().window_id();
        cx.update_global::<WidgetThemes, _>(|widgets, _| {
            widgets.windows.insert(id);
        });
    }

    pub fn unregister_widget_window(id: WindowId, cx: &mut App) {
        if cx.try_global::<WidgetThemes>().is_some() {
            cx.update_global::<WidgetThemes, _>(|widgets, _| {
                widgets.windows.remove(&id);
            });
        }
    }

    /// Installs `tokens` and redraws every window.
    pub fn set(tokens: ResolvedTheme, cx: &mut App) {
        let theme = Self::new(tokens, &cx.text_system().all_font_names());
        cx.set_global(theme);
        cx.refresh_windows();
    }

    /// Swaps the tokens for one frame of a glide between themes; the caller redraws its window.
    pub fn set_frame(tokens: ResolvedTheme, cx: &mut App) {
        cx.set_global(Self::of(cx).with_tokens(tokens));
    }

    /// Other tokens with the font already picked: looking it up again is slow.
    pub fn with_tokens(&self, tokens: ResolvedTheme) -> Self {
        Self { tokens: Arc::new(tokens), font_family: self.font_family() }
    }

    pub fn tokens(&self) -> &ResolvedTheme {
        &self.tokens
    }

    pub fn is_dark(&self) -> bool {
        self.tokens.scheme.is_dark()
    }

    pub fn font_family(&self) -> SharedString {
        self.font_family.clone()
    }

    /// A length in logical px at the interface size (Personalization › Interface size).
    pub fn px(&self, value: f32) -> Pixels {
        px(value * self.tokens.ui_scale)
    }

    pub fn text_size(&self, size: TextSize) -> Pixels {
        let f = &self.tokens.fonts;
        self.px(match size {
            TextSize::Small => f.size_small,
            TextSize::Caption => f.size_caption,
            TextSize::Body => f.size_body,
            TextSize::Control => f.size_control,
            TextSize::Subtitle => f.size_subtitle,
        })
    }

    pub fn regular(&self) -> FontWeight {
        FontWeight(f32::from(self.tokens.fonts.weight_regular))
    }

    pub fn semibold(&self) -> FontWeight {
        FontWeight(f32::from(self.tokens.fonts.weight_semibold))
    }

    pub fn radius_window(&self) -> Pixels {
        self.px(self.tokens.radii.window)
    }

    pub fn radius_control(&self) -> Pixels {
        self.px(self.tokens.radii.control)
    }

    /// Corner radius of a widget card, unscaled px: the window radius, so Personalization ›
    /// Corners (Sharp included) reaches every card.
    pub fn card_radius(&self) -> f32 {
        self.tokens.radii.window
    }

    /// A radius designed for the default corners, following Personalization › Corners: scaled
    /// by the window radius over its default (8 px), so Sharp squares it and Rounded rounds it.
    pub fn corners(&self, designed: f32) -> f32 {
        designed * self.tokens.radii.window / DEFAULT_WINDOW_RADIUS
    }

    /// The UI font at `weight`, with tabular digits when `numeric`: what text drawn with
    /// [`crate::style::Numeric`] is measured with.
    pub fn numeric_font(&self, weight: FontWeight, numeric: bool) -> Font {
        let mut f = font(self.font_family());
        f.weight = weight;
        if numeric {
            f.features = crate::style::tabular();
        }
        f
    }

    pub fn gradient(&self, gradient: &Gradient) -> Background {
        gradient_background(gradient)
    }

    /// Shadow layers at the interface size.
    pub fn shadows(&self, shadows: &Shadows) -> Vec<BoxShadow> {
        shadows.layers().iter().map(|s| box_shadow(s, self.tokens.ui_scale)).collect()
    }

    pub fn shadow(&self, shadow: &Shadow) -> BoxShadow {
        box_shadow(shadow, self.tokens.ui_scale)
    }

    /// The drop shadow of an [`Elevation`] in `color`.
    pub fn elevation(&self, elevation: Elevation, color: Rgba) -> BoxShadow {
        self.shadow(&elevation.shadow(color))
    }

    /// `inset 0 0 0 1px color`: a hairline ring that takes no layout room.
    pub fn ring(&self, color: Rgba) -> BoxShadow {
        box_shadow(&Shadow { spread: 1.0, ..Shadow::inset(0.0, 0.0, 0.0, color) }, self.tokens.ui_scale)
    }

    /// The popup chrome shared by menus, dropdown lists, popovers and dialogs: window stroke ring,
    /// top highlight and a soft drop shadow (`y`/`blur` px of `shadowPopup` or `shadowMenu`).
    pub fn popup_shadows(&self, y: f32, blur: f32, color: Rgba) -> Vec<BoxShadow> {
        let c = &self.tokens.colors;
        vec![
            self.ring(c.window_stroke),
            self.shadow(&Shadow::inset(0.0, 1.0, 0.0, c.highlight)),
            self.shadow(&Shadow::new(0.0, y, blur, color)),
        ]
    }
}

/// The first of the theme's families that is installed, else Segoe UI Variable / Segoe UI.
pub fn pick_family(families: &[String], installed: &[String]) -> String {
    let is_installed = |name: &str| installed.iter().any(|i| i.eq_ignore_ascii_case(name));
    families
        .iter()
        .map(String::as_str)
        .filter(|f| !GENERIC_FAMILIES.contains(f))
        .chain(SYSTEM_FAMILIES)
        .find(|f| is_installed(f))
        .unwrap_or(SYSTEM_FAMILIES[1])
        .to_string()
}

pub fn hsla(color: Rgba) -> Hsla {
    let [r, g, b, a] = color.to_f32();
    zuno_shell::gpui::Rgba { r, g, b, a }.into()
}

/// A CSS `box-shadow` at the interface `scale`. CSS blur is twice the gaussian's sigma, GPUI's
/// blur radius is the sigma itself: passed as is, every shadow spread twice as far as designed.
pub fn box_shadow(shadow: &Shadow, scale: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(shadow.color),
        offset: point(px(shadow.x * scale), px(shadow.y * scale)),
        blur_radius: px(shadow.blur * scale / 2.0),
        spread_radius: px(shadow.spread * scale),
        inset: shadow.inset,
    }
}

/// A vertical theme gradient. GPUI paints two stops, so a gradient that holds its first color for
/// a while (the dock sheen: clear until 40 %) starts at the last stop of that color.
pub fn gradient_background(gradient: &Gradient) -> Background {
    let stops = &gradient.stops;
    let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
        return zuno_shell::gpui::transparent_black().into();
    };
    let from = stops.iter().take_while(|s| s.color == first.color).last().unwrap_or(first);
    // CSS `linear-gradient(top, bottom)` is 180deg: it runs from the top edge down.
    linear_gradient(180., linear_color_stop(hsla(from.color), from.at), linear_color_stop(hsla(last.color), last.at))
}

#[cfg(test)]
mod tests {
    use zuno_core::{
        config::Appearance,
        theme::{CHOICES, Theme as Palette},
        tokens::Stop,
    };

    use super::*;

    fn resolved(id: &str) -> ResolvedTheme {
        ResolvedTheme::resolve(&Palette::resolve(id), &Appearance::default(), true)
    }

    #[test]
    fn colors_keep_their_channels() {
        let c = hsla(Rgba::new(255, 0, 0, 128)).to_rgb();
        assert!((c.r - 1.0).abs() < 1e-3 && c.g.abs() < 1e-3 && c.b.abs() < 1e-3);
        assert!((c.a - 128.0 / 255.0).abs() < 1e-3);
        let white = hsla(Rgba::new(255, 255, 255, 255));
        assert_eq!((white.l, white.a), (1.0, 1.0));
    }

    #[test]
    fn shadows_scale_with_the_interface_and_keep_inset() {
        let s = Shadow { spread: 1.0, ..Shadow::inset(2.0, 4.0, 6.0, Rgba::new(0, 0, 0, 255)) };
        let b = box_shadow(&s, 1.25);
        assert_eq!((b.offset.x, b.offset.y), (px(2.5), px(5.0)));
        assert_eq!((b.blur_radius, b.spread_radius), (px(3.75), px(1.25)));
        assert!(b.inset);
        assert!(!box_shadow(&Shadow::new(0.0, 1.0, 2.0, Rgba::TRANSPARENT), 1.0).inset);
    }

    #[test]
    fn every_built_in_theme_bridges() {
        let installed = vec!["Segoe UI".to_string()];
        for id in CHOICES.iter().copied().chain(["graphite"]) {
            let tokens = resolved(id);
            let theme = Theme::new(tokens.clone(), &installed);
            assert_eq!(theme.font_family(), "Segoe UI");
            assert_eq!(theme.px(10.0), px(10.0));
            assert_eq!(theme.shadows(&tokens.shadows.card).len(), tokens.shadows.card.layers().len());
            assert_eq!(theme.is_dark(), tokens.scheme.is_dark());
        }
    }

    #[test]
    fn interface_scale_reaches_lengths_and_text() {
        let prefs = Appearance { ui_scale: 125, ..Appearance::default() };
        let tokens = ResolvedTheme::resolve(&Palette::resolve("frost"), &prefs, true);
        let body = tokens.fonts.size_body;
        let theme = Theme::new(tokens, &[]);
        assert_eq!(theme.px(8.0), px(10.0));
        assert_eq!(theme.text_size(TextSize::Body), px(body * 1.25));
    }

    #[test]
    fn family_prefers_the_theme_then_segoe() {
        let theme = ["Segoe UI Variable Text".to_string(), "Segoe UI".to_string(), "system-ui".to_string()];
        let all = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(pick_family(&theme, &all(&["Arial", "segoe ui variable text"])), "Segoe UI Variable Text");
        assert_eq!(pick_family(&theme, &all(&["Segoe UI"])), "Segoe UI");
        assert_eq!(pick_family(&["Comic".into()], &all(&["Segoe UI Variable Text"])), "Segoe UI Variable Text");
        assert_eq!(pick_family(&theme, &[]), "Segoe UI");
    }

    #[test]
    fn held_first_color_moves_the_start_stop() {
        let clear = Rgba::TRANSPARENT;
        let sheen = Rgba::new(255, 255, 255, 40);
        let g = Gradient {
            stops: vec![Stop { at: 0.0, color: clear }, Stop { at: 0.4, color: clear }, Stop { at: 1.0, color: sheen }],
        };
        let from = g.stops.iter().take_while(|s| s.color == clear).last().unwrap();
        assert_eq!(from.at, 0.4);
        // Two-stop gradients bridge without panicking, empty ones are transparent.
        let _ = gradient_background(&Gradient::vertical(clear, sheen));
        let _ = gradient_background(&Gradient { stops: vec![] });
    }
}
