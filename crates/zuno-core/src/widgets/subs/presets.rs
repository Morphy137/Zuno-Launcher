//! The catalog of common services: a name, a logo and the typical plan, price and cycle, all of
//! which the person edits. Logos are small SVGs under `resources/subscription-presets/` (see its
//! `NOTICE.md`); they are drawn on a tile in the service's own colours.

use super::{Category, Repeat};

/// What a preset's tile shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// `resources/subscription-presets/<file>.svg`, drawn on the tile.
    Svg(&'static str),
    /// Short text on the tile (a brand whose logo is not shipped).
    Text(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    /// The catalog tile's short label.
    pub short: &'static str,
    pub mark: Mark,
    /// Tile colour, `0xRRGGBB`.
    pub tile: u32,
    /// Text colour of a [`Mark::Text`], `0xRRGGBB`.
    pub ink: u32,
    pub plan: &'static str,
    pub price: f64,
    pub repeat: Repeat,
    pub category: Category,
}

impl Preset {
    /// The service's own colour, `0xRRGGBB`: its tile's, or its mark's when the tile is black or
    /// white. `None` for marks without one.
    pub fn brand(&self) -> Option<u32> {
        if self.tile != 0 && self.tile != WHITE {
            return Some(self.tile);
        }
        let Mark::Svg(file) = self.mark else { return None };
        let svg = std::str::from_utf8(asset(&asset_path(file))?).ok()?;
        let at = svg.find("fill=\"#")? + "fill=\"#".len();
        let color = u32::from_str_radix(svg.get(at..at + 6)?, 16).ok()?;
        (color != 0 && color != WHITE).then_some(color)
    }
}

const WHITE: u32 = 0xFFFFFF;

#[allow(clippy::too_many_arguments)]
const fn p(
    id: &'static str,
    name: &'static str,
    short: &'static str,
    mark: Mark,
    tile: u32,
    plan: &'static str,
    price: f64,
    category: Category,
) -> Preset {
    Preset { id, name, short, mark, tile, ink: WHITE, plan, price, repeat: Repeat::Monthly, category }
}

use Category::{Ai, Cloud, Entertainment, Gaming, Music, Productivity};

/// In the order the catalog lists them: the designed twelve first.
pub const ALL: [Preset; 22] = [
    p("netflix", "Netflix", "Netflix", Mark::Svg("netflix"), 0x000000, "Standard", 15.49, Entertainment),
    p("spotify", "Spotify", "Spotify", Mark::Svg("spotify"), WHITE, "Premium", 11.99, Music),
    p("youtube", "YouTube Premium", "YouTube", Mark::Svg("youtube"), WHITE, "Individual", 13.99, Entertainment),
    p("xbox", "Xbox Game Pass", "Game Pass", Mark::Svg("xbox"), WHITE, "Ultimate", 19.99, Gaming),
    p("playstation", "PlayStation Plus", "PS Plus", Mark::Svg("playstation"), WHITE, "Essential", 9.99, Gaming),
    p("crunchyroll", "Crunchyroll", "Crunchyroll", Mark::Svg("crunchyroll"), WHITE, "Fan", 7.99, Entertainment),
    p(
        "microsoft365",
        "Microsoft 365",
        "Microsoft 365",
        Mark::Svg("microsoft365"),
        WHITE,
        "Personal",
        9.99,
        Productivity,
    ),
    p("adobecc", "Adobe Creative Cloud", "Adobe CC", Mark::Svg("adobecc"), WHITE, "All Apps", 59.99, Productivity),
    p("icloud", "iCloud+", "iCloud+", Mark::Svg("icloud"), WHITE, "200 GB", 2.99, Cloud),
    p("chatgpt", "ChatGPT Plus", "ChatGPT", Mark::Svg("chatgpt"), WHITE, "Plus", 20.0, Ai),
    p("claude", "Claude Pro", "Claude", Mark::Svg("claude"), 0xD97757, "Pro", 20.0, Ai),
    p("copilot", "GitHub Copilot", "Copilot", Mark::Svg("githubcopilot"), WHITE, "Pro", 10.0, Ai),
    p("github", "GitHub Pro", "GitHub", Mark::Svg("github"), WHITE, "Pro", 4.0, Productivity),
    p("disneyplus", "Disney+", "Disney+", Mark::Text("D+"), 0x113CCF, "Standard", 9.99, Entertainment),
    p("primevideo", "Prime Video", "Prime Video", Mark::Text("prime"), 0x00A8E1, "Standalone", 8.99, Entertainment),
    p("max", "Max", "Max", Mark::Svg("max"), 0x002BE7, "With Ads", 9.99, Entertainment),
    p("appletv", "Apple TV+", "Apple TV+", Mark::Svg("appletv"), 0x000000, "", 9.99, Entertainment),
    p("applemusic", "Apple Music", "Apple Music", Mark::Svg("applemusic"), WHITE, "Individual", 10.99, Music),
    p("switch", "Nintendo Switch Online", "Switch Online", Mark::Svg("switch"), WHITE, "Individual", 3.99, Gaming),
    p("twitch", "Twitch", "Twitch", Mark::Svg("twitch"), WHITE, "Turbo", 11.99, Entertainment),
    p("discord", "Discord Nitro", "Nitro", Mark::Svg("discord"), WHITE, "Nitro", 9.99, Entertainment),
    p("googleone", "Google One", "Google One", Mark::Svg("googleone"), WHITE, "100 GB", 1.99, Cloud),
];

/// How a subscription names a preset's logo.
const PREFIX: &str = "preset:";

pub fn logo_ref(id: &str) -> String {
    format!("{PREFIX}{id}")
}

/// The preset a stored logo names, when it names one.
pub fn of_logo(logo: &str) -> Option<&'static Preset> {
    let id = logo.strip_prefix(PREFIX)?;
    ALL.iter().find(|p| p.id == id)
}

/// Presets whose name or label contains `query` (all of them when it is blank).
pub fn search(query: &str) -> Vec<&'static Preset> {
    let needle = query.trim().to_lowercase();
    ALL.iter()
        .filter(|p| {
            needle.is_empty() || p.name.to_lowercase().contains(&needle) || p.short.to_lowercase().contains(&needle)
        })
        .collect()
}

const LOGOS: &[(&str, &[u8])] = &[
    ("netflix", include_bytes!("../../../../../resources/subscription-presets/netflix.svg")),
    ("spotify", include_bytes!("../../../../../resources/subscription-presets/spotify.svg")),
    ("youtube", include_bytes!("../../../../../resources/subscription-presets/youtube.svg")),
    ("max", include_bytes!("../../../../../resources/subscription-presets/max.svg")),
    ("appletv", include_bytes!("../../../../../resources/subscription-presets/appletv.svg")),
    ("crunchyroll", include_bytes!("../../../../../resources/subscription-presets/crunchyroll.svg")),
    ("playstation", include_bytes!("../../../../../resources/subscription-presets/playstation.svg")),
    ("claude", include_bytes!("../../../../../resources/subscription-presets/claude.svg")),
    ("githubcopilot", include_bytes!("../../../../../resources/subscription-presets/githubcopilot.svg")),
    ("github", include_bytes!("../../../../../resources/subscription-presets/github.svg")),
    ("icloud", include_bytes!("../../../../../resources/subscription-presets/icloud.svg")),
    ("twitch", include_bytes!("../../../../../resources/subscription-presets/twitch.svg")),
    ("discord", include_bytes!("../../../../../resources/subscription-presets/discord.svg")),
    ("applemusic", include_bytes!("../../../../../resources/subscription-presets/applemusic.svg")),
    ("chatgpt", include_bytes!("../../../../../resources/subscription-presets/chatgpt.svg")),
    ("googleone", include_bytes!("../../../../../resources/subscription-presets/googleone.svg")),
    ("microsoft365", include_bytes!("../../../../../resources/subscription-presets/microsoft365.svg")),
    ("xbox", include_bytes!("../../../../../resources/subscription-presets/xbox.svg")),
    ("switch", include_bytes!("../../../../../resources/subscription-presets/switch.svg")),
    ("adobecc", include_bytes!("../../../../../resources/subscription-presets/adobecc.svg")),
];

/// The bytes behind a logo asset path such as `subscription-presets/netflix.svg`.
pub fn asset(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix("subscription-presets/")?.strip_suffix(".svg")?;
    LOGOS.iter().find(|(n, _)| *n == name).map(|&(_, svg)| svg)
}

/// The asset path of a [`Mark::Svg`].
pub fn asset_path(file: &str) -> String {
    format!("subscription-presets/{file}.svg")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_brand_colour_comes_from_the_tile_or_the_mark() {
        let brand = |id: &str| ALL.iter().find(|p| p.id == id).and_then(Preset::brand);
        assert_eq!(brand("claude"), Some(0xD97757));
        assert_eq!(brand("netflix"), Some(0xE50914));
        assert_eq!(brand("spotify"), Some(0x1ED760));
        // Black marks and white marks on black have none.
        assert_eq!(brand("chatgpt"), None);
        assert_eq!(brand("appletv"), None);
    }

    #[test]
    fn every_svg_mark_ships_its_logo_and_ids_are_unique() {
        for preset in &ALL {
            if let Mark::Svg(file) = preset.mark {
                let svg = asset(&asset_path(file)).unwrap_or_else(|| panic!("{} has no logo", preset.id));
                assert!(std::str::from_utf8(svg).unwrap().starts_with("<svg"), "{}", preset.id);
            }
            assert_eq!(ALL.iter().filter(|q| q.id == preset.id).count(), 1, "{}", preset.id);
        }
        assert!(asset("subscription-presets/nope.svg").is_none());
    }

    #[test]
    fn presets_are_found_by_logo_reference_and_by_search() {
        assert_eq!(of_logo(&logo_ref("claude")).map(|p| p.name), Some("Claude Pro"));
        assert!(of_logo("C:\\logo.png").is_none());
        assert_eq!(search("pass").iter().map(|p| p.id).collect::<Vec<_>>(), ["xbox"]);
        assert_eq!(search("").len(), ALL.len());
    }
}
