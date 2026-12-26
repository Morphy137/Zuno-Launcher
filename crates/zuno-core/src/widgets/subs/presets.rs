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

#[allow(clippy::too_many_arguments)]
const fn yearly(
    id: &'static str,
    name: &'static str,
    short: &'static str,
    mark: Mark,
    tile: u32,
    plan: &'static str,
    price: f64,
    category: Category,
) -> Preset {
    Preset { repeat: Repeat::Yearly, ..p(id, name, short, mark, tile, plan, price, category) }
}

use Category::{Ai, Cloud, Entertainment, Gaming, Music, Productivity, Shopping, Utilities};

/// In the order the catalog lists them: the designed twelve first.
pub const ALL: [Preset; 117] = [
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
    p("youtubemusic", "YouTube Music", "YT Music", Mark::Svg("youtubemusic"), WHITE, "Individual", 10.99, Music),
    p("tidal", "TIDAL", "TIDAL", Mark::Svg("tidal"), WHITE, "Individual", 10.99, Music),
    p("deezer", "Deezer", "Deezer", Mark::Svg("deezer"), WHITE, "Premium", 11.99, Music),
    p(
        "amazonmusic",
        "Amazon Music Unlimited",
        "Amazon Music",
        Mark::Text("music"),
        0x0C6C79,
        "Individual",
        11.99,
        Music,
    ),
    p("soundcloud", "SoundCloud Go+", "SoundCloud", Mark::Svg("soundcloud"), WHITE, "Go+", 10.99, Music),
    p("pandora", "Pandora", "Pandora", Mark::Svg("pandora"), WHITE, "Premium", 10.99, Music),
    p("audible", "Audible", "Audible", Mark::Svg("audible"), 0xF8991C, "Premium Plus", 14.95, Entertainment),
    p("paramountplus", "Paramount+", "Paramount+", Mark::Svg("paramountplus"), WHITE, "Essential", 7.99, Entertainment),
    p("hulu", "Hulu", "Hulu", Mark::Text("hulu"), 0x0B2A1C, "With Ads", 9.99, Entertainment),
    p("peacock", "Peacock", "Peacock", Mark::Text("P"), 0x000000, "Premium", 10.99, Entertainment),
    p("espn", "ESPN", "ESPN", Mark::Text("ESPN"), 0xCC0000, "Unlimited", 29.99, Entertainment),
    p("starz", "STARZ", "STARZ", Mark::Svg("starz"), WHITE, "", 10.99, Entertainment),
    p("mubi", "MUBI", "MUBI", Mark::Svg("mubi"), WHITE, "", 14.99, Entertainment),
    p("nebula", "Nebula", "Nebula", Mark::Svg("nebula"), WHITE, "", 6.0, Entertainment),
    p("plex", "Plex Pass", "Plex", Mark::Svg("plex"), 0xEBAF00, "", 6.99, Entertainment),
    p("dazn", "DAZN", "DAZN", Mark::Svg("dazn"), 0x000000, "Standard", 19.99, Entertainment),
    p("f1tv", "F1 TV", "F1 TV", Mark::Svg("f1tv"), WHITE, "Pro", 9.99, Entertainment),
    p("nba", "NBA League Pass", "NBA", Mark::Svg("nba"), WHITE, "Standard", 14.99, Entertainment),
    p("vix", "ViX", "ViX", Mark::Text("ViX"), 0xFF5900, "Premium", 8.99, Entertainment),
    p("globoplay", "Globoplay", "Globoplay", Mark::Text("GP"), 0xFB0234, "", 4.99, Entertainment),
    p("viki", "Rakuten Viki", "Viki", Mark::Text("viki"), 0x0C9BFF, "Standard", 5.99, Entertainment),
    p("letterboxd", "Letterboxd", "Letterboxd", Mark::Svg("letterboxd"), WHITE, "Pro", 1.99, Entertainment),
    p("kick", "Kick", "Kick", Mark::Svg("kick"), 0x53FC19, "Subscription", 4.99, Entertainment),
    p("patreon", "Patreon", "Patreon", Mark::Svg("patreon"), WHITE, "", 5.0, Entertainment),
    p("scribd", "Everand (Scribd)", "Everand", Mark::Text("E"), 0x1E7B85, "", 11.99, Entertainment),
    p("nytimes", "The New York Times", "NYT", Mark::Svg("nytimes"), WHITE, "All Access", 25.0, Entertainment),
    p("medium", "Medium", "Medium", Mark::Svg("medium"), WHITE, "Member", 5.0, Entertainment),
    p("substack", "Substack", "Substack", Mark::Svg("substack"), WHITE, "", 5.0, Entertainment),
    p("eaplay", "EA Play", "EA Play", Mark::Svg("eaplay"), WHITE, "", 5.99, Gaming),
    p("ubisoft", "Ubisoft+", "Ubisoft+", Mark::Svg("ubisoft"), WHITE, "Premium", 17.99, Gaming),
    p("geforcenow", "GeForce NOW", "GeForce NOW", Mark::Svg("geforcenow"), WHITE, "Performance", 9.99, Gaming),
    p("humble", "Humble Choice", "Humble", Mark::Svg("humble"), WHITE, "", 14.99, Gaming),
    p("applearcade", "Apple Arcade", "Apple Arcade", Mark::Svg("applearcade"), WHITE, "", 6.99, Gaming),
    p("wow", "World of Warcraft", "WoW", Mark::Svg("wow"), WHITE, "", 14.99, Gaming),
    p("ffxiv", "FINAL FANTASY XIV", "FFXIV", Mark::Svg("ffxiv"), WHITE, "Entry", 12.99, Gaming),
    p("roblox", "Roblox Premium", "Roblox", Mark::Svg("roblox"), WHITE, "Premium", 4.99, Gaming),
    p("fortnitecrew", "Fortnite Crew", "Fortnite Crew", Mark::Svg("fortnitecrew"), WHITE, "", 11.99, Gaming),
    p("notion", "Notion", "Notion", Mark::Svg("notion"), WHITE, "Plus", 12.0, Productivity),
    p("figma", "Figma", "Figma", Mark::Svg("figma"), WHITE, "Professional", 20.0, Productivity),
    p("canva", "Canva", "Canva", Mark::Text("Canva"), 0x7D2AE8, "Pro", 15.0, Productivity),
    p("slack", "Slack", "Slack", Mark::Text("slack"), 0x4A154B, "Pro", 8.75, Productivity),
    p("zoom", "Zoom", "Zoom", Mark::Svg("zoom"), WHITE, "Pro", 16.99, Productivity),
    p("todoist", "Todoist", "Todoist", Mark::Svg("todoist"), WHITE, "Pro", 5.0, Productivity),
    p("evernote", "Evernote", "Evernote", Mark::Svg("evernote"), WHITE, "Personal", 14.99, Productivity),
    p("grammarly", "Grammarly", "Grammarly", Mark::Svg("grammarly"), WHITE, "Pro", 30.0, Productivity),
    p("linkedin", "LinkedIn Premium", "LinkedIn", Mark::Text("in"), 0x0A66C2, "Career", 29.99, Productivity),
    p(
        "jetbrains",
        "JetBrains All Products",
        "JetBrains",
        Mark::Svg("jetbrains"),
        WHITE,
        "All Products",
        29.9,
        Productivity,
    ),
    p("obsidian", "Obsidian Sync", "Obsidian", Mark::Svg("obsidian"), WHITE, "Sync", 5.0, Productivity),
    p("linear", "Linear", "Linear", Mark::Svg("linear"), WHITE, "Basic", 12.0, Productivity),
    p("miro", "Miro", "Miro", Mark::Svg("miro"), WHITE, "Starter", 10.0, Productivity),
    p("setapp", "Setapp", "Setapp", Mark::Svg("setapp"), 0xE6C3A5, "Mac", 9.99, Productivity),
    p("duolingo", "Duolingo", "Duolingo", Mark::Svg("duolingo"), 0x58CC02, "Super", 12.99, Productivity),
    p("coursera", "Coursera Plus", "Coursera", Mark::Svg("coursera"), WHITE, "Plus", 59.0, Productivity),
    p("skillshare", "Skillshare", "Skillshare", Mark::Svg("skillshare"), 0x00FF84, "Premium", 29.0, Productivity),
    p("udemy", "Udemy", "Udemy", Mark::Svg("udemy"), WHITE, "Personal", 35.0, Productivity),
    p("dropbox", "Dropbox", "Dropbox", Mark::Svg("dropbox"), WHITE, "Plus", 11.99, Cloud),
    p("onedrive", "Microsoft OneDrive", "OneDrive", Mark::Text("1D"), 0x0078D4, "100 GB", 1.99, Cloud),
    p("mega", "MEGA", "MEGA", Mark::Svg("mega"), WHITE, "Pro I", 10.93, Cloud),
    p("backblaze", "Backblaze", "Backblaze", Mark::Svg("backblaze"), WHITE, "Personal", 9.0, Cloud),
    p("cloudflare", "Cloudflare", "Cloudflare", Mark::Svg("cloudflare"), WHITE, "Pro", 25.0, Cloud),
    p("vercel", "Vercel", "Vercel", Mark::Svg("vercel"), WHITE, "Pro", 20.0, Cloud),
    p("netlify", "Netlify", "Netlify", Mark::Svg("netlify"), WHITE, "Pro", 20.0, Cloud),
    p("digitalocean", "DigitalOcean", "DigitalOcean", Mark::Svg("digitalocean"), WHITE, "Droplet", 6.0, Cloud),
    p("hetzner", "Hetzner", "Hetzner", Mark::Svg("hetzner"), WHITE, "Cloud", 5.0, Cloud),
    p("hostinger", "Hostinger", "Hostinger", Mark::Svg("hostinger"), WHITE, "Premium", 11.99, Cloud),
    p("supabase", "Supabase", "Supabase", Mark::Svg("supabase"), 0x3FCF8E, "Pro", 25.0, Cloud),
    p("gemini", "Google AI Pro", "Gemini", Mark::Svg("gemini"), WHITE, "Pro", 19.99, Ai),
    p("perplexity", "Perplexity", "Perplexity", Mark::Svg("perplexity"), WHITE, "Pro", 20.0, Ai),
    p("cursor", "Cursor", "Cursor", Mark::Svg("cursor"), WHITE, "Pro", 20.0, Ai),
    p("windsurf", "Windsurf", "Windsurf", Mark::Svg("windsurf"), WHITE, "Pro", 15.0, Ai),
    p("midjourney", "Midjourney", "Midjourney", Mark::Text("MJ"), 0x1F2937, "Basic", 10.0, Ai),
    p("grok", "SuperGrok", "Grok", Mark::Text("Grok"), 0x000000, "SuperGrok", 30.0, Ai),
    p("elevenlabs", "ElevenLabs", "ElevenLabs", Mark::Svg("elevenlabs"), WHITE, "Starter", 5.0, Ai),
    p("suno", "Suno", "Suno", Mark::Svg("suno"), WHITE, "Pro", 10.0, Ai),
    p("poe", "Poe", "Poe", Mark::Svg("poe"), WHITE, "", 19.99, Ai),
    p("mistral", "Mistral Le Chat", "Mistral", Mark::Svg("mistral"), WHITE, "Pro", 14.99, Ai),
    p("replit", "Replit", "Replit", Mark::Svg("replit"), WHITE, "Core", 25.0, Ai),
    p("amazonprime", "Amazon Prime", "Amazon Prime", Mark::Text("prime"), 0x1399FF, "", 14.99, Shopping),
    p("uberone", "Uber One", "Uber One", Mark::Svg("uberone"), WHITE, "", 9.99, Shopping),
    p("dashpass", "DoorDash DashPass", "DashPass", Mark::Svg("dashpass"), WHITE, "", 9.99, Shopping),
    p("meliplus", "Meli+", "Meli+", Mark::Text("meli+"), 0x2D3277, "", 4.99, Shopping),
    p("rappi", "Rappi Pro", "Rappi", Mark::Text("rappi"), 0xFF441F, "", 4.99, Shopping),
    p("1password", "1Password", "1Password", Mark::Svg("1password"), WHITE, "Individual", 3.99, Utilities),
    yearly("bitwarden", "Bitwarden", "Bitwarden", Mark::Svg("bitwarden"), WHITE, "Premium", 10.0, Utilities),
    p("dashlane", "Dashlane", "Dashlane", Mark::Svg("dashlane"), WHITE, "Premium", 4.99, Utilities),
    p("proton", "Proton", "Proton", Mark::Svg("proton"), WHITE, "Unlimited", 12.99, Utilities),
    p("nordvpn", "NordVPN", "NordVPN", Mark::Svg("nordvpn"), WHITE, "Basic", 12.99, Utilities),
    p("expressvpn", "ExpressVPN", "ExpressVPN", Mark::Svg("expressvpn"), WHITE, "", 12.99, Utilities),
    p("surfshark", "Surfshark", "Surfshark", Mark::Svg("surfshark"), WHITE, "Starter", 15.45, Utilities),
    p("mullvad", "Mullvad VPN", "Mullvad", Mark::Svg("mullvad"), WHITE, "", 5.5, Utilities),
    p("telegram", "Telegram Premium", "Telegram", Mark::Svg("telegram"), WHITE, "Premium", 4.99, Utilities),
    p("x", "X Premium", "X Premium", Mark::Svg("x"), WHITE, "Premium", 8.0, Utilities),
    p("strava", "Strava", "Strava", Mark::Svg("strava"), WHITE, "", 11.99, Utilities),
    p("headspace", "Headspace", "Headspace", Mark::Svg("headspace"), WHITE, "", 12.99, Utilities),
    p("tinder", "Tinder", "Tinder", Mark::Svg("tinder"), WHITE, "Plus", 24.99, Utilities),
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
    ("youtubemusic", include_bytes!("../../../../../resources/subscription-presets/youtubemusic.svg")),
    ("tidal", include_bytes!("../../../../../resources/subscription-presets/tidal.svg")),
    ("deezer", include_bytes!("../../../../../resources/subscription-presets/deezer.svg")),
    ("soundcloud", include_bytes!("../../../../../resources/subscription-presets/soundcloud.svg")),
    ("pandora", include_bytes!("../../../../../resources/subscription-presets/pandora.svg")),
    ("audible", include_bytes!("../../../../../resources/subscription-presets/audible.svg")),
    ("paramountplus", include_bytes!("../../../../../resources/subscription-presets/paramountplus.svg")),
    ("starz", include_bytes!("../../../../../resources/subscription-presets/starz.svg")),
    ("mubi", include_bytes!("../../../../../resources/subscription-presets/mubi.svg")),
    ("nebula", include_bytes!("../../../../../resources/subscription-presets/nebula.svg")),
    ("plex", include_bytes!("../../../../../resources/subscription-presets/plex.svg")),
    ("dazn", include_bytes!("../../../../../resources/subscription-presets/dazn.svg")),
    ("f1tv", include_bytes!("../../../../../resources/subscription-presets/f1tv.svg")),
    ("nba", include_bytes!("../../../../../resources/subscription-presets/nba.svg")),
    ("letterboxd", include_bytes!("../../../../../resources/subscription-presets/letterboxd.svg")),
    ("kick", include_bytes!("../../../../../resources/subscription-presets/kick.svg")),
    ("patreon", include_bytes!("../../../../../resources/subscription-presets/patreon.svg")),
    ("nytimes", include_bytes!("../../../../../resources/subscription-presets/nytimes.svg")),
    ("medium", include_bytes!("../../../../../resources/subscription-presets/medium.svg")),
    ("substack", include_bytes!("../../../../../resources/subscription-presets/substack.svg")),
    ("eaplay", include_bytes!("../../../../../resources/subscription-presets/eaplay.svg")),
    ("ubisoft", include_bytes!("../../../../../resources/subscription-presets/ubisoft.svg")),
    ("geforcenow", include_bytes!("../../../../../resources/subscription-presets/geforcenow.svg")),
    ("humble", include_bytes!("../../../../../resources/subscription-presets/humble.svg")),
    ("applearcade", include_bytes!("../../../../../resources/subscription-presets/applearcade.svg")),
    ("wow", include_bytes!("../../../../../resources/subscription-presets/wow.svg")),
    ("ffxiv", include_bytes!("../../../../../resources/subscription-presets/ffxiv.svg")),
    ("roblox", include_bytes!("../../../../../resources/subscription-presets/roblox.svg")),
    ("fortnitecrew", include_bytes!("../../../../../resources/subscription-presets/fortnitecrew.svg")),
    ("notion", include_bytes!("../../../../../resources/subscription-presets/notion.svg")),
    ("figma", include_bytes!("../../../../../resources/subscription-presets/figma.svg")),
    ("zoom", include_bytes!("../../../../../resources/subscription-presets/zoom.svg")),
    ("todoist", include_bytes!("../../../../../resources/subscription-presets/todoist.svg")),
    ("evernote", include_bytes!("../../../../../resources/subscription-presets/evernote.svg")),
    ("grammarly", include_bytes!("../../../../../resources/subscription-presets/grammarly.svg")),
    ("jetbrains", include_bytes!("../../../../../resources/subscription-presets/jetbrains.svg")),
    ("obsidian", include_bytes!("../../../../../resources/subscription-presets/obsidian.svg")),
    ("linear", include_bytes!("../../../../../resources/subscription-presets/linear.svg")),
    ("miro", include_bytes!("../../../../../resources/subscription-presets/miro.svg")),
    ("setapp", include_bytes!("../../../../../resources/subscription-presets/setapp.svg")),
    ("duolingo", include_bytes!("../../../../../resources/subscription-presets/duolingo.svg")),
    ("coursera", include_bytes!("../../../../../resources/subscription-presets/coursera.svg")),
    ("skillshare", include_bytes!("../../../../../resources/subscription-presets/skillshare.svg")),
    ("udemy", include_bytes!("../../../../../resources/subscription-presets/udemy.svg")),
    ("dropbox", include_bytes!("../../../../../resources/subscription-presets/dropbox.svg")),
    ("mega", include_bytes!("../../../../../resources/subscription-presets/mega.svg")),
    ("backblaze", include_bytes!("../../../../../resources/subscription-presets/backblaze.svg")),
    ("cloudflare", include_bytes!("../../../../../resources/subscription-presets/cloudflare.svg")),
    ("vercel", include_bytes!("../../../../../resources/subscription-presets/vercel.svg")),
    ("netlify", include_bytes!("../../../../../resources/subscription-presets/netlify.svg")),
    ("digitalocean", include_bytes!("../../../../../resources/subscription-presets/digitalocean.svg")),
    ("hetzner", include_bytes!("../../../../../resources/subscription-presets/hetzner.svg")),
    ("hostinger", include_bytes!("../../../../../resources/subscription-presets/hostinger.svg")),
    ("supabase", include_bytes!("../../../../../resources/subscription-presets/supabase.svg")),
    ("gemini", include_bytes!("../../../../../resources/subscription-presets/gemini.svg")),
    ("perplexity", include_bytes!("../../../../../resources/subscription-presets/perplexity.svg")),
    ("cursor", include_bytes!("../../../../../resources/subscription-presets/cursor.svg")),
    ("windsurf", include_bytes!("../../../../../resources/subscription-presets/windsurf.svg")),
    ("elevenlabs", include_bytes!("../../../../../resources/subscription-presets/elevenlabs.svg")),
    ("suno", include_bytes!("../../../../../resources/subscription-presets/suno.svg")),
    ("poe", include_bytes!("../../../../../resources/subscription-presets/poe.svg")),
    ("mistral", include_bytes!("../../../../../resources/subscription-presets/mistral.svg")),
    ("replit", include_bytes!("../../../../../resources/subscription-presets/replit.svg")),
    ("uberone", include_bytes!("../../../../../resources/subscription-presets/uberone.svg")),
    ("dashpass", include_bytes!("../../../../../resources/subscription-presets/dashpass.svg")),
    ("1password", include_bytes!("../../../../../resources/subscription-presets/1password.svg")),
    ("bitwarden", include_bytes!("../../../../../resources/subscription-presets/bitwarden.svg")),
    ("dashlane", include_bytes!("../../../../../resources/subscription-presets/dashlane.svg")),
    ("proton", include_bytes!("../../../../../resources/subscription-presets/proton.svg")),
    ("nordvpn", include_bytes!("../../../../../resources/subscription-presets/nordvpn.svg")),
    ("expressvpn", include_bytes!("../../../../../resources/subscription-presets/expressvpn.svg")),
    ("surfshark", include_bytes!("../../../../../resources/subscription-presets/surfshark.svg")),
    ("mullvad", include_bytes!("../../../../../resources/subscription-presets/mullvad.svg")),
    ("telegram", include_bytes!("../../../../../resources/subscription-presets/telegram.svg")),
    ("x", include_bytes!("../../../../../resources/subscription-presets/x.svg")),
    ("strava", include_bytes!("../../../../../resources/subscription-presets/strava.svg")),
    ("headspace", include_bytes!("../../../../../resources/subscription-presets/headspace.svg")),
    ("tinder", include_bytes!("../../../../../resources/subscription-presets/tinder.svg")),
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
        assert_eq!(search("game pass").iter().map(|p| p.id).collect::<Vec<_>>(), ["xbox"]);
        assert_eq!(search("").len(), ALL.len());
    }
}
