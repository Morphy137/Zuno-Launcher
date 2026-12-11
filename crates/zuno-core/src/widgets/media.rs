//! The Music widget (config kind `media`): its settings, which player a media session belongs
//! to, which session to follow, the accent taken from the artwork and playback time. Pure.

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

/// A player the settings can include, prioritise or follow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Player {
    Spotify,
    YoutubeMusic,
    Browser,
    AppleMusic,
    /// Any other app with a media session.
    Other,
}

impl Player {
    /// The default priority order.
    pub const ALL: [Player; 5] =
        [Player::Spotify, Player::YoutubeMusic, Player::Browser, Player::AppleMusic, Player::Other];

    /// The brand colour used when the artwork gives none; `None`: the app accent.
    pub fn color(self) -> Option<[u8; 3]> {
        match self {
            Player::Spotify => Some([0x1D, 0xB9, 0x54]),
            Player::YoutubeMusic => Some([0xFF, 0x00, 0x33]),
            Player::AppleMusic => Some([0xFA, 0x24, 0x3C]),
            Player::Browser | Player::Other => None,
        }
    }

    /// The artwork shape of "Match player".
    pub fn look(self) -> ArtworkLook {
        match self {
            Player::Spotify => ArtworkLook::Round,
            Player::YoutubeMusic | Player::AppleMusic => ArtworkLook::Square,
            Player::Browser | Player::Other => ArtworkLook::Vinyl,
        }
    }
}

/// Browsers as they appear in a session's source id (lower-cased prefix, executable).
/// Firefox reports an opaque AUMID.
const BROWSERS: [(&str, &str); 7] = [
    ("chrome", "chrome.exe"),
    ("msedge", "msedge.exe"),
    ("firefox", "firefox.exe"),
    ("308046b0af4a39cb", "firefox.exe"),
    ("brave", "brave.exe"),
    ("opera", "opera.exe"),
    ("vivaldi", "vivaldi.exe"),
];

/// The player behind a media session's source id (an AUMID or an executable name).
pub fn classify(source: &str) -> Player {
    let s = source.to_lowercase();
    // The YouTube Music web app: Chrome's app id, or Edge's package name.
    let youtube = s.contains("cinhimbnkkaeohfgghhklpknlkffjgod") || (s.contains("youtube") && s.contains("music"));
    if youtube {
        Player::YoutubeMusic
    } else if s.contains("spotify") {
        Player::Spotify
    } else if s.contains("applemusic") || s == "applemusic.exe" {
        Player::AppleMusic
    } else if BROWSERS.iter().any(|(prefix, _)| s.starts_with(prefix)) {
        Player::Browser
    } else {
        Player::Other
    }
}

/// Executable names that may play the audio of `source`, lower-cased.
pub fn audio_executables(source: &str) -> Vec<String> {
    let s = source.to_lowercase();
    if s.ends_with(".exe") {
        return vec![s.rsplit('\\').next().unwrap_or_default().to_string()];
    }
    BROWSERS.iter().filter(|(prefix, _)| s.starts_with(prefix)).map(|(_, exe)| (*exe).to_string()).collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WellShows {
    #[default]
    ArtworkControls,
    ArtworkTitle,
    Artwork,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ArtworkLook {
    #[default]
    Match,
    Round,
    Square,
    Vinyl,
}

impl ArtworkLook {
    /// The shape drawn for a session of `player` (never [`ArtworkLook::Match`]).
    pub fn of(self, player: Player) -> ArtworkLook {
        match self {
            ArtworkLook::Match => player.look(),
            look => look,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccentSource {
    #[default]
    Artwork,
    Player,
    Custom,
}

/// The swatches of the custom accent.
pub const CUSTOM_ACCENTS: [[u8; 3]; 5] =
    [[0x1D, 0xB9, 0x54], [0xFF, 0x00, 0x00], [0x2F, 0x6B, 0xEB], [0xD9, 0x77, 0x06], [0x7C, 0x3A, 0xED]];

/// Which buttons the dock well shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DockButtons {
    pub previous: bool,
    pub play_pause: bool,
    pub next: bool,
    pub shuffle: bool,
    pub repeat: bool,
}

impl Default for DockButtons {
    fn default() -> Self {
        Self { previous: true, play_pause: true, next: true, shuffle: false, repeat: false }
    }
}

/// The widget's settings, stored in its `widgets` entry. Only values that differ from the
/// defaults are written, so an untouched widget stays `{ "kind": "media" }`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaSettings {
    /// Follow only this player; `None`: any player.
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Option::is_none")]
    pub follow: Option<Player>,
    /// The user's priority order; players it does not name follow in the default order.
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Vec::is_empty")]
    pub priority: Vec<Player>,
    #[serde(deserialize_with = "or_default", skip_serializing_if = "Vec::is_empty")]
    pub excluded: Vec<Player>,
    #[serde(skip_serializing_if = "is_true")]
    pub switch_to_last: bool,
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub dock_shows: WellShows,
    #[serde(skip_serializing_if = "is_true")]
    pub hide_when_idle: bool,
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub look: ArtworkLook,
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub accent: AccentSource,
    /// Index into [`CUSTOM_ACCENTS`].
    #[serde(skip_serializing_if = "is_default")]
    pub custom_accent: u8,
    #[serde(skip_serializing_if = "is_true")]
    pub spin: bool,
    #[serde(skip_serializing_if = "is_true")]
    pub progress: bool,
    #[serde(skip_serializing_if = "is_true")]
    pub times: bool,
    #[serde(deserialize_with = "or_default", skip_serializing_if = "is_default")]
    pub buttons: DockButtons,
    #[serde(skip_serializing_if = "is_true")]
    pub scroll_volume: bool,
    #[serde(skip_serializing_if = "is_true")]
    pub click_opens: bool,
}

impl Default for MediaSettings {
    fn default() -> Self {
        Self {
            follow: None,
            priority: Vec::new(),
            excluded: Vec::new(),
            switch_to_last: true,
            dock_shows: WellShows::default(),
            hide_when_idle: true,
            look: ArtworkLook::default(),
            accent: AccentSource::default(),
            custom_accent: 0,
            spin: true,
            progress: true,
            times: true,
            buttons: DockButtons::default(),
            scroll_volume: true,
            click_opens: true,
        }
    }
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// An unusable value (a hand edit, a newer Zuno) falls back to the default instead of dropping
/// the widget.
fn or_default<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(d: D) -> Result<T, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

impl MediaSettings {
    /// Every player once, in the user's priority order.
    pub fn order(&self) -> Vec<Player> {
        let mut order: Vec<Player> = Vec::with_capacity(Player::ALL.len());
        for &player in self.priority.iter().chain(&Player::ALL) {
            if !order.contains(&player) {
                order.push(player);
            }
        }
        order
    }

    /// Moves `player` to `index` of the priority order. Returns false when nothing changed.
    pub fn move_player(&mut self, player: Player, index: usize) -> bool {
        let before = self.order();
        let mut order = before.clone();
        order.retain(|p| *p != player);
        order.insert(index.min(order.len()), player);
        if order == before {
            return false;
        }
        self.priority = order;
        true
    }

    pub fn includes(&self, player: Player) -> bool {
        !self.excluded.contains(&player)
    }

    pub fn set_included(&mut self, player: Player, included: bool) {
        self.excluded.retain(|p| *p != player);
        if !included {
            self.excluded.push(player);
        }
    }

    pub fn custom_color(&self) -> [u8; 3] {
        CUSTOM_ACCENTS[usize::from(self.custom_accent).min(CUSTOM_ACCENTS.len() - 1)]
    }

    /// The accent of a session of `player` whose artwork gave `artwork`; `None`: the app accent.
    pub fn accent_color(&self, player: Player, artwork: Option<[u8; 3]>) -> Option<[u8; 3]> {
        match self.accent {
            AccentSource::Artwork => artwork.or_else(|| player.color()),
            AccentSource::Player => player.color(),
            AccentSource::Custom => Some(self.custom_color()),
        }
    }
}

/// A media session as far as choosing one goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub player: Player,
    pub playing: bool,
    /// When it last started playing (a rising counter; 0: never seen playing).
    pub started: u64,
}

/// The session to follow. A playing one wins: the last started, or the highest priority when
/// "switch to the player that starts last" is off. With nothing playing the followed session
/// stays, so a pause never jumps to another player.
pub fn select(candidates: &[Candidate], settings: &MediaSettings, current: Option<usize>) -> Option<usize> {
    let order = settings.order();
    let rank = |player: Player| order.iter().position(|p| *p == player).unwrap_or(order.len());
    let allowed = |c: &Candidate| match settings.follow {
        Some(only) => c.player == only,
        None => settings.includes(c.player),
    };
    let best = |playing_only: bool| {
        candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| allowed(c) && (c.playing || !playing_only))
            .min_by_key(|(_, c)| {
                if settings.switch_to_last {
                    (u64::MAX - c.started, rank(c.player) as u64)
                } else {
                    (rank(c.player) as u64, u64::MAX - c.started)
                }
            })
            .map(|(i, _)| i)
    };
    best(true).or_else(|| current.filter(|&i| candidates.get(i).is_some_and(allowed))).or_else(|| best(false))
}

/// Playback position of a session: where it was at `updated_ms` (Unix ms).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub updated_ms: u64,
}

impl Timeline {
    /// The position at `now_ms`, running on from the last report while `playing`.
    pub fn position_at(&self, now_ms: u64, playing: bool) -> u64 {
        let run = if playing { now_ms.saturating_sub(self.updated_ms) } else { 0 };
        self.position_ms.saturating_add(run).min(self.duration_ms)
    }

    pub fn progress_at(&self, now_ms: u64, playing: bool) -> f32 {
        if self.duration_ms == 0 {
            return 0.0;
        }
        self.position_at(now_ms, playing) as f32 / self.duration_ms as f32
    }
}

/// `m:ss`, or `h:mm:ss` from an hour on.
pub fn clock(ms: u64) -> String {
    let secs = ms / 1000;
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn hue_saturation_value([r, g, b]: [u8; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0);
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (hue * 60.0, if max == 0.0 { 0.0 } else { delta / max }, max)
}

fn luminance([r, g, b]: [u8; 3]) -> f32 {
    let channel = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/// The dominant colour of RGBA pixels, darkened until white reads on it (3:1). `None` for a grey,
/// black or white cover.
pub fn dominant_color(rgba: &[u8]) -> Option<[u8; 3]> {
    const BINS: usize = 24;
    /// Share of the pixels that must be colourful.
    const MIN_COLORED: usize = 12;
    let mut bins = [(0.0f32, [0.0f32; 3]); BINS];
    let (mut total, mut colored) = (0usize, 0usize);
    // A few thousand pixels are plenty.
    let (pixels, _) = rgba.as_chunks::<4>();
    let step = (pixels.len() / 4096).max(1);
    for p in pixels.iter().step_by(step).filter(|p| p[3] > 127) {
        total += 1;
        let (hue, saturation, value) = hue_saturation_value([p[0], p[1], p[2]]);
        if saturation < 0.25 || value < 0.2 {
            continue;
        }
        colored += 1;
        let weight = saturation * value;
        let bin = &mut bins[(hue / 360.0 * BINS as f32) as usize % BINS];
        bin.0 += weight;
        for k in 0..3 {
            bin.1[k] += f32::from(p[k]) * weight;
        }
    }
    if total == 0 || colored * 100 < total * MIN_COLORED {
        return None;
    }
    let (weight, sum) = bins.into_iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    let mut color = sum.map(|v| (v / weight).round().clamp(0.0, 255.0) as u8);
    while 1.05 / (luminance(color) + 0.05) < 3.0 {
        color = color.map(|v| (f32::from(v) * 0.94) as u8);
    }
    Some(color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(player: Player, playing: bool, started: u64) -> Candidate {
        Candidate { player, playing, started }
    }

    #[test]
    fn sources_map_to_players() {
        assert_eq!(classify("Spotify.exe"), Player::Spotify);
        assert_eq!(classify("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), Player::Spotify);
        assert_eq!(classify("Chrome._crx_cinhimbnkkaeohfgghhklpknlkffjgod"), Player::YoutubeMusic);
        assert_eq!(classify("music.youtube.com-5E5AF2F8_abc!App"), Player::YoutubeMusic);
        assert_eq!(classify("com.github.th-ch.youtube-music"), Player::YoutubeMusic);
        assert_eq!(classify("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), Player::AppleMusic);
        assert_eq!(classify("MSEdge"), Player::Browser);
        assert_eq!(classify("308046B0AF4A39CB"), Player::Browser);
        assert_eq!(classify("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"), Player::Other);
        assert_eq!(audio_executables("MSEdge"), ["msedge.exe"]);
        assert_eq!(audio_executables("Spotify.exe"), ["spotify.exe"]);
        assert!(audio_executables("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify").is_empty());
    }

    #[test]
    fn the_last_started_player_wins_unless_priority_does() {
        let sessions = [candidate(Player::Spotify, true, 1), candidate(Player::Browser, true, 2)];
        let mut settings = MediaSettings::default();
        assert_eq!(select(&sessions, &settings, Some(0)), Some(1));
        settings.switch_to_last = false;
        assert_eq!(select(&sessions, &settings, Some(1)), Some(0));
        assert!(settings.move_player(Player::Browser, 0));
        assert_eq!(select(&sessions, &settings, Some(0)), Some(1));
    }

    #[test]
    fn a_pause_keeps_the_followed_player() {
        let sessions = [candidate(Player::Spotify, false, 1), candidate(Player::Browser, false, 2)];
        let settings = MediaSettings::default();
        assert_eq!(select(&sessions, &settings, Some(0)), Some(0));
        assert_eq!(select(&sessions, &settings, None), Some(1));
        assert_eq!(select(&[], &settings, Some(0)), None);
    }

    #[test]
    fn excluded_players_and_follow_filter_sessions() {
        let sessions = [candidate(Player::Spotify, true, 1), candidate(Player::Browser, true, 2)];
        let mut settings = MediaSettings::default();
        settings.set_included(Player::Browser, false);
        assert_eq!(select(&sessions, &settings, Some(1)), Some(0));
        // Following one player ignores the include toggles.
        settings.follow = Some(Player::Browser);
        assert_eq!(select(&sessions, &settings, None), Some(1));
        settings.follow = Some(Player::AppleMusic);
        assert_eq!(select(&sessions, &settings, None), None);
    }

    #[test]
    fn settings_write_only_what_differs_and_survive_bad_values() {
        let defaults = serde_json::to_value(MediaSettings::default()).unwrap();
        assert_eq!(defaults, serde_json::json!({}));
        let settings: MediaSettings = serde_json::from_value(serde_json::json!({
            "look": "hologram", "spin": false, "follow": "spotify", "priority": "nope"
        }))
        .unwrap();
        assert_eq!(settings.look, ArtworkLook::Match);
        assert_eq!(settings.follow, Some(Player::Spotify));
        assert!(!settings.spin);
        assert_eq!(settings.order(), Player::ALL);
    }

    #[test]
    fn dominant_colour_ignores_greys_and_keeps_white_readable() {
        let pixels = |color: [u8; 3], n: usize| [color[0], color[1], color[2], 255].repeat(n);
        assert_eq!(dominant_color(&pixels([128, 128, 128], 64)), None);
        let mut mostly_red = pixels([200, 30, 70], 48);
        mostly_red.extend(pixels([240, 240, 240], 40));
        mostly_red.extend(pixels([30, 40, 200], 8));
        assert_eq!(dominant_color(&mostly_red), Some([200, 30, 70]));
        let light = dominant_color(&pixels([250, 220, 40], 16)).unwrap();
        assert!(1.05 / (luminance(light) + 0.05) >= 3.0);
    }

    #[test]
    fn time_runs_only_while_playing() {
        let t = Timeline { position_ms: 100_000, duration_ms: 200_000, updated_ms: 1_000 };
        assert_eq!(t.position_at(11_000, true), 110_000);
        assert_eq!(t.position_at(11_000, false), 100_000);
        assert_eq!(t.position_at(999_000, true), 200_000);
        assert_eq!(t.progress_at(1_000, true), 0.5);
        assert_eq!(clock(102_000), "1:42");
        assert_eq!(clock(3_723_000), "1:02:03");
    }
}
