//! The original icon of an app or service shown inside a widget (a provider, the agent, the
//! service whose status it shows): the installed app's own icon from the catalog when there is
//! one, else a bundled full-colour icon (`resources/icons/brands`, see its `NOTICE.md`). Either is
//! cut to the shape of its slot with an antialiased edge over a white plate, through
//! [`crate::picture`].
//!
//! The app is found when the icon is drawn (the image loader has the [`App`]), so surfaces built
//! without a context (the dock's) still follow the catalog as apps come and go.

use std::{path::PathBuf, sync::Arc};

use zuno_core::catalog::{CatalogApp, cache::IconScheme};
use zuno_shell::gpui::{AnyElement, ImageSource, IntoElement as _, Pixels, SharedString, Styled as _, img, size};

use crate::{
    picture::{self, Bytes, Dress, Fit, Shape},
    state::Store,
};

/// Under the transparent parts of an icon (an unplated glyph such as ChatGPT's), as in the design.
const PLATE: u32 = 0xFFFFFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
// Each variant is drawn by some of the widgets' features.
#[cfg_attr(not(all(feature = "agents", feature = "discord", feature = "service-status")), allow(dead_code))]
pub enum Brand {
    /// Claude desktop (Claude Code has no app of its own).
    Claude,
    /// ChatGPT or Codex.
    OpenAi,
    Gemini,
    Discord,
    /// The service's mark: GitHub Desktop is not the service.
    GitHub,
    Cloudflare,
}

impl Brand {
    fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenAi => "openai",
            Self::Gemini => "gemini",
            Self::Discord => "discord",
            Self::GitHub => "github",
            Self::Cloudflare => "cloudflare",
        }
    }

    fn bundled(self) -> &'static [u8] {
        match self {
            Self::Claude => include_bytes!("../../../resources/icons/brands/claude.svg"),
            Self::OpenAi => include_bytes!("../../../resources/icons/brands/openai.svg"),
            Self::Gemini => include_bytes!("../../../resources/icons/brands/gemini.svg"),
            Self::Discord => include_bytes!("../../../resources/icons/brands/discord.svg"),
            Self::GitHub => include_bytes!("../../../resources/icons/brands/github.svg"),
            Self::Cloudflare => include_bytes!("../../../resources/icons/brands/cloudflare.svg"),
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
            Self::Gemini => {
                &[|a| a.name.eq_ignore_ascii_case("Gemini"), |a| a.name.eq_ignore_ascii_case("Google Gemini")]
            }
            Self::Discord => &[|a| a.id.ends_with("\\discord.exe"), |a| a.name.eq_ignore_ascii_case("Discord")],
            Self::GitHub | Self::Cloudflare => &[],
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

/// `brand`'s icon in a `side` box, cut to `shape`.
pub fn icon(brand: Brand, side: Pixels, shape: Shape) -> AnyElement {
    img(source(brand, side, shape)).flex_none().size(side).into_any_element()
}

fn source(brand: Brand, side: Pixels, shape: Shape) -> ImageSource {
    let dress = Dress { shape, plate: Some(PLATE) };
    ImageSource::Custom(Arc::new(move |window, cx| {
        let store = Store::of(cx);
        let (id, bytes): (SharedString, Bytes) = match brand.installed(&store.apps) {
            Some(stem) => {
                // On the white plate the icon made for light backgrounds, when the app has one.
                let path = |scheme| store.cache().icon_path(stem, 64, scheme);
                let files: Arc<[PathBuf]> = Arc::new([path(IconScheme::Light), path(IconScheme::Dark)]);
                (format!("brand:{stem}").into(), Bytes::Files(files))
            }
            None => (format!("brand:{}", brand.name()).into(), Bytes::Embedded(brand.bundled())),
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
            app("GitHub Desktop", AppKind::Win32, exe("C:\\GitHubDesktop.exe"), Some("ghd")),
        ];
        assert_eq!(Brand::Claude.installed(&apps), Some("cla"));
        assert_eq!(Brand::OpenAi.installed(&apps), Some("gpt"));
        assert_eq!(Brand::Discord.installed(&apps), Some("dis"));
        assert_eq!(Brand::Gemini.installed(&apps), None);
        assert_eq!(Brand::GitHub.installed(&apps), None, "GitHub Desktop is not the service");
    }

    #[test]
    fn an_app_without_an_icon_falls_back_to_the_bundled_one() {
        let apps = vec![app("Claude", AppKind::Win32, exe("C:\\AnthropicClaude\\claude.exe"), None)];
        assert_eq!(Brand::Claude.installed(&apps), None);
    }

    #[test]
    fn bundled_icons_are_full_bleed_svgs() {
        for brand in [Brand::Claude, Brand::OpenAi, Brand::Gemini, Brand::Discord, Brand::GitHub, Brand::Cloudflare] {
            let svg = std::str::from_utf8(brand.bundled()).unwrap();
            assert!(svg.contains(r#"<rect width="24" height="24""#), "{brand:?}");
        }
    }
}
