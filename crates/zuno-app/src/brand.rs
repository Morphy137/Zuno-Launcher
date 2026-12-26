//! The original icon of an app or service shown inside a widget (a provider, the agent, the
//! service whose status it shows): the installed app's own icon from the catalog when there is
//! one, else a bundled full-colour icon (`resources/icons/brands`, see its `NOTICE.md`). Either is
//! cut to the shape of its slot with an antialiased edge through [`crate::picture`]: an icon with
//! its own background or shape keeps it (and its transparent corners); a bare glyph (ChatGPT's,
//! GitHub's) is drawn in the theme's light or dark version on the theme's solid card colour.
//!
//! The app is found when the icon is drawn (the image loader has the [`App`]), so surfaces built
//! without a context (the dock's) still follow the catalog as apps come and go.

use std::{path::PathBuf, sync::Arc};

use zuno_core::catalog::{CatalogApp, cache::IconScheme};
use zuno_shell::gpui::{AnyElement, ImageSource, IntoElement as _, Pixels, SharedString, Styled as _, img, size};
use zuno_ui::Theme;

use crate::{
    picture::{self, Bytes, Dress, Fit, Shape},
    state::Store,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
// Each variant is drawn by some of the widgets' features.
#[cfg_attr(not(all(feature = "agents", feature = "agent-usage", feature = "discord")), allow(dead_code))]
pub enum Brand {
    /// Claude desktop (Claude Code has no app of its own).
    Claude,
    /// ChatGPT or Codex.
    OpenAi,
    Gemini,
    Antigravity,
    OpenCode,
    Discord,
    Copilot,
    Qwen,
    Kimi,
    Cline,
    DeepSeek,
    ZCode,
    Pi,
}

impl Brand {
    /// The bundled icon; black glyphs have a white version for dark themes.
    fn bundled(self, dark: bool) -> (&'static str, &'static [u8]) {
        match (self, dark) {
            (Self::Claude, _) => ("claude", include_bytes!("../../../resources/icons/brands/claude.svg")),
            (Self::OpenAi, false) => ("openai", include_bytes!("../../../resources/icons/brands/openai.svg")),
            (Self::OpenAi, true) => ("openai-dark", include_bytes!("../../../resources/icons/brands/openai-dark.svg")),
            (Self::Antigravity, _) => {
                const CONSOLE: &str = include_str!("../../../resources/icons/agents/console.svg");
                static LIGHT_INK: std::sync::LazyLock<String> =
                    std::sync::LazyLock::new(|| CONSOLE.replace("currentColor", "white"));
                if dark { ("console-dark", LIGHT_INK.as_bytes()) } else { ("console", CONSOLE.as_bytes()) }
            }
            (Self::Gemini, _) => ("gemini", include_bytes!("../../../resources/icons/brands/gemini.svg")),
            (Self::OpenCode, false) => ("opencode", include_bytes!("../../../resources/icons/brands/opencode.svg")),
            (Self::OpenCode, true) => {
                ("opencode-dark", include_bytes!("../../../resources/icons/brands/opencode-dark.svg"))
            }
            (Self::Discord, _) => ("discord", include_bytes!("../../../resources/icons/brands/discord.svg")),
            (Self::Copilot, _) => ("copilot", include_bytes!("../../../resources/icons/brands/copilot.svg")),
            (Self::Qwen, _) => ("qwen", include_bytes!("../../../resources/icons/brands/qwen.svg")),
            (Self::Kimi, _) => ("kimi", include_bytes!("../../../resources/icons/brands/kimi.svg")),
            (Self::Cline, _) => ("cline", include_bytes!("../../../resources/icons/brands/cline.svg")),
            (Self::DeepSeek, _) => ("deepseek", include_bytes!("../../../resources/icons/brands/deepseek.svg")),
            (Self::Pi, _) => ("pi", include_bytes!("../../../resources/icons/brands/pi.svg")),
            (Self::ZCode, _) => ("zai", include_bytes!("../../../resources/icons/brands/zai.svg")),
        }
    }

    /// Whether `app` is this brand's app; checks in order of preference. Ids are lower-case.
    fn rules(self) -> &'static [fn(&CatalogApp) -> bool] {
        match self {
            Self::Claude => &[
                |a| a.id.starts_with("store:claude_"),
                |a| a.id.ends_with("\\claude.exe"),
                |a| a.name.eq_ignore_ascii_case("Claude"),
            ],
            Self::OpenAi => &[
                |a| a.id.starts_with("store:openai."),
                |a| a.name.eq_ignore_ascii_case("ChatGPT"),
                |a| a.name.eq_ignore_ascii_case("Codex"),
            ],
            Self::Antigravity => {
                &[|a| a.name.eq_ignore_ascii_case("Antigravity"), |a| a.name.eq_ignore_ascii_case("Google Antigravity")]
            }
            Self::Gemini => {
                &[|a| a.name.eq_ignore_ascii_case("Gemini"), |a| a.name.eq_ignore_ascii_case("Google Gemini")]
            }
            Self::OpenCode => &[|a| a.name.eq_ignore_ascii_case("OpenCode")],
            Self::Discord => &[|a| a.id.ends_with("\\discord.exe"), |a| a.name.eq_ignore_ascii_case("Discord")],
            Self::Copilot => &[|a| a.name.eq_ignore_ascii_case("GitHub Copilot")],
            Self::Qwen => &[|a| a.name.eq_ignore_ascii_case("Qwen")],
            Self::Kimi => &[|a| a.name.eq_ignore_ascii_case("Kimi")],
            Self::Cline => &[|a| a.name.eq_ignore_ascii_case("Cline")],
            Self::DeepSeek => &[|a| a.name.eq_ignore_ascii_case("DeepSeek")],
            Self::Pi => &[],
            Self::ZCode => &[|a| a.name.eq_ignore_ascii_case("ZCode")],
        }
    }

    /// The installed app's icon stem, if it is in the catalog with one.
    fn installed(self, apps: &[CatalogApp]) -> Option<&str> {
        self.rules()
            .iter()
            .find_map(|rule| apps.iter().find(|a| a.icon.is_some() && rule(a)))
            .and_then(|a| a.icon.as_deref())
    }
}

/// `brand`'s icon in a `side` box, cut to `shape`, for a surface of `theme`.
pub fn icon(brand: Brand, side: Pixels, shape: Shape, theme: &Theme) -> AnyElement {
    img(source(brand, side, shape, theme)).flex_none().size(side).into_any_element()
}

fn source(brand: Brand, side: Pixels, shape: Shape, theme: &Theme) -> ImageSource {
    let dark = theme.is_dark();
    let c = theme.tokens().colors.card_solid;
    let plate = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
    let dress = Dress { shape, plate: Some(plate) };
    ImageSource::Custom(Arc::new(move |window, cx| {
        let store = Store::of(cx);
        let (id, bytes): (SharedString, Bytes) = match brand.installed(&store.apps) {
            Some(stem) => {
                // A packaged app's glyph for this theme's background (the `-light` file on light
                // themes), else its one icon.
                let path = |scheme| store.cache().icon_path(stem, 64, scheme);
                let order =
                    if dark { [IconScheme::Dark, IconScheme::Light] } else { [IconScheme::Light, IconScheme::Dark] };
                let files: Arc<[PathBuf]> = Arc::new(order.map(path));
                (format!("brand:{stem}:{dark}").into(), Bytes::Files(files))
            }
            None => {
                let (name, bytes) = brand.bundled(dark);
                (format!("brand:{name}").into(), Bytes::Embedded(bytes))
            }
        };
        picture::load(&id, &bytes, size(side, side), Fit::Cover, dress, window, cx)
    }))
}

#[cfg(test)]
mod tests {
    use zuno_core::catalog::{AppKind, LinkTarget};

    use super::*;

    fn app(name: &str, kind: AppKind, target: LinkTarget, icon: Option<&str>) -> CatalogApp {
        let mut app = CatalogApp::new(name.into(), kind, target, String::new());
        app.icon = icon.map(Into::into);
        app
    }

    fn store(aumid: &str) -> LinkTarget {
        LinkTarget { aumid: Some(aumid.into()), ..LinkTarget::default() }
    }

    fn exe(path: &str) -> LinkTarget {
        LinkTarget { exe: Some(path.into()), ..LinkTarget::default() }
    }

    #[test]
    fn providers_map_to_their_installed_apps() {
        let apps = vec![
            app("Discord", AppKind::Win32, exe("C:\\Users\\a\\AppData\\Local\\Discord\\Discord.exe"), Some("dis")),
            app("ChatGPT", AppKind::Store, store("OpenAI.Codex_2p2nqsd0c76g0!App"), Some("gpt")),
            app("Claude", AppKind::Store, store("Claude_pzs8sxrjxfjjc!Claude"), Some("cla")),
            app("Google Antigravity", AppKind::Win32, exe("C:\\Antigravity.exe"), Some("antigravity")),
        ];
        assert_eq!(Brand::Claude.installed(&apps), Some("cla"));
        assert_eq!(Brand::OpenAi.installed(&apps), Some("gpt"));
        assert_eq!(Brand::Discord.installed(&apps), Some("dis"));
        assert_eq!(Brand::Gemini.installed(&apps), None);
        assert_eq!(Brand::Antigravity.installed(&apps), Some("antigravity"));
    }

    #[test]
    fn an_app_without_an_icon_falls_back_to_the_bundled_one() {
        let apps = vec![app("Claude", AppKind::Win32, exe("C:\\AnthropicClaude\\claude.exe"), None)];
        assert_eq!(Brand::Claude.installed(&apps), None);
    }

    #[test]
    fn bundled_icons_parse_in_both_schemes() {
        let all = [
            Brand::Claude,
            Brand::OpenAi,
            Brand::Gemini,
            Brand::Antigravity,
            Brand::OpenCode,
            Brand::Discord,
            Brand::Copilot,
            Brand::Qwen,
            Brand::Kimi,
            Brand::Cline,
            Brand::DeepSeek,
            Brand::ZCode,
            Brand::Pi,
        ];
        for brand in all {
            for dark in [false, true] {
                let (name, bytes) = brand.bundled(dark);
                let svg = std::str::from_utf8(bytes).unwrap();
                assert!(svg.starts_with("<svg") && svg.contains(" d=\""), "{name}");
            }
        }
        // No white tile behind the glyphs: only Claude and Discord draw their own background.
        for brand in [Brand::OpenAi, Brand::Gemini, Brand::OpenCode] {
            assert!(!std::str::from_utf8(brand.bundled(true).1).unwrap().contains("<rect"), "{brand:?}");
        }
    }
}
