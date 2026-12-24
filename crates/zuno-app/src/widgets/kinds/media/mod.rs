//! Music (config kind `media`): the followed Windows media session with its artwork, drawn as the
//! panel card, the rail icon and the desktop card. The dock's well and preview are
//! `dock/media.rs`, the settings page `hub/settings/media.rs`. The session source runs only while
//! the widget is added.

mod art;
mod desktop;
pub mod parts;

use std::time::Duration;
use zuno_core::tokens::sizes::RAIL_TILE;
use zuno_ui::style::Feedback as _;

use zuno_core::{
    catalog::lookup::Lookup,
    config::{Config, Item, Target},
    dock::media::{self, MediaCommand, MediaInfo},
    tokens::{DurationToken, EasingToken, Rgba},
    widgets::{
        MediaSettings, Widget, WidgetKind,
        media::{ArtworkLook, Player, Timeline, classify, clock},
    },
    window::{
        desktop as native_window,
        identity::{AppIdentity, app_for_source},
        tracker::Tracker,
    },
};
use zuno_shell::gpui::{
    AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::t,
    motion::{Transition, animate, child_id},
    theme::{TextSize, hsla},
};

pub use self::art::{Artwork, Blob, Cover, glow_pixels, stamp as image_stamp};
use self::parts::Kit;
use super::super::{Host, Spec};
use crate::{
    app::{Input, Inputs},
    hub::ui::{self, handler, interactive},
    state::Store,
};

pub const SPEC: Spec = Spec { key: "media", label: "widgets.kind.media", glyph: "music" };

/// Spinning covers are redrawn this often.
pub const SPIN_FRAME: Duration = Duration::from_millis(50);
/// Progress and times advance this often.
pub const SECOND: Duration = Duration::from_secs(1);

/// The widget's settings; `None` when it is not added.
pub fn added(config: &Config) -> Option<&MediaSettings> {
    config.widgets.iter().find_map(|w| match w {
        Widget::Media(settings) => Some(settings),
        _ => None,
    })
}

pub fn settings(cx: &App) -> MediaSettings {
    added(&Store::of(cx).config).cloned().unwrap_or_default()
}

/// Watches the media sessions while the widget is active on any surface, with its player
/// choices; stops otherwise. Called at start and after every config change.
pub fn sync_source(cx: &App) {
    let inputs = cx.global::<Inputs>().clone();
    let config = &Store::of(cx).config;
    match config.widget_active(WidgetKind::Media).then(|| added(config)).flatten() {
        Some(settings) => media::start(settings.clone(), move |info| inputs.send(Input::Media(info))),
        None if media::is_watching() => {
            media::stop();
            inputs.send(Input::Media(None));
        }
        None => {}
    }
}

pub fn command(command: MediaCommand) {
    media::command(command);
}

pub fn player_name(player: Player, cx: &App) -> SharedString {
    match player {
        Player::Spotify => "Spotify".into(),
        Player::YoutubeMusic => "YouTube Music".into(),
        Player::AppleMusic => "Apple Music".into(),
        Player::Browser => t(cx, "widgets.media.player.browser"),
        Player::Other => t(cx, "widgets.media.player.other"),
    }
}

/// Brings the playing app to the front, or starts it.
pub fn open_player(source: &str, cx: &App) {
    let store = Store::of(cx);
    let app = app_for_source(&store.apps, source);
    let item = app.map(|app| Item {
        id: app.id.clone(),
        name: app.name.clone(),
        target: match &app.target.aumid {
            Some(aumid) if app.id.starts_with("store:") => Target::StoreApp { aumid: aumid.clone() },
            _ => Target::Win32App { path: app.parsing_name().to_string(), args: None },
        },
    });
    let identity = match &item {
        Some(item) => AppIdentity::of(item, &Lookup::new(&store.apps)),
        None => {
            let mut identity = AppIdentity::default();
            identity.add_aumid(source);
            Some(identity)
        }
    };
    let mut tracker = Tracker::default();
    tracker.rescan();
    match identity.and_then(|identity| tracker.window_of(&identity)) {
        Some(window) => native_window::activate(window),
        None => {
            let Some(item) = item else { return };
            // ShellExecute can block on slow shell extensions: keep the UI thread free.
            std::thread::spawn(move || {
                if let Err(e) = zuno_core::launch::launch(&item) {
                    eprintln!("cannot open the player {}: {e}", item.name);
                }
            });
        }
    }
}

/// The followed session with everything a surface needs to draw it.
pub struct Now {
    pub info: MediaInfo,
    pub settings: MediaSettings,
    pub player: Player,
    /// Never [`ArtworkLook::Match`].
    pub look: ArtworkLook,
    pub accent: Rgba,
    /// The accent it settles on ([`Now::glide_accent`]): what stands in for a missing cover.
    pub art_accent: Rgba,
    pub on_accent: Rgba,
    pub cover: Option<Cover>,
    /// The playing app's catalog icon and name.
    pub icon: Option<SharedString>,
    pub app_name: Option<SharedString>,
}

impl Now {
    pub fn of(info: &MediaInfo, theme: &Theme, cx: &mut App) -> Now {
        let settings = settings(cx);
        let player = classify(&info.source);
        let cover = art::cover(info.art, cx);
        let accent = settings
            .accent_color(player, cover.as_ref().and_then(|c| c.dominant))
            .map_or(theme.tokens().colors.accent, |[r, g, b]| Rgba { r, g, b, a: 255 });
        let app = app_for_source(&Store::of(cx).apps, &info.source);
        Now {
            look: settings.look.of(player),
            on_accent: on(accent),
            icon: app.and_then(|a| a.icon.clone()).map(Into::into),
            app_name: app.map(|a| a.name.clone().into()),
            info: info.clone(),
            player,
            accent,
            art_accent: accent,
            cover,
            settings,
        }
    }

    /// Moves the accent of the surface `id` from the last track's to this one's, along with the
    /// cover.
    pub fn glide_accent(mut self, id: &'static str, window: &mut Window, cx: &mut App) -> Now {
        let transition = Transition::token(cx, DurationToken::Normal, EasingToken::Standard);
        let t = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        let [r, g, b] = [("r", self.accent.r), ("g", self.accent.g), ("b", self.accent.b)].map(|(channel, v)| {
            t(animate(child_id(&id.into(), channel), f32::from(v) / 255.0, transition, window, cx))
        });
        self.accent = Rgba { r, g, b, a: self.accent.a };
        self
    }

    pub fn artist(&self, cx: &App) -> SharedString {
        if self.info.artist.is_empty() { t(cx, "widgets.media.unknownArtist") } else { self.info.artist.clone().into() }
    }

    pub fn timeline(&self) -> Option<Timeline> {
        self.info.timeline
    }

    /// Played share of the track; `None` without a timeline or with the progress bar off.
    pub fn progress(&self) -> Option<f32> {
        let timeline = self.timeline().filter(|_| self.settings.progress)?;
        Some(timeline.progress_at(media::now_ms(), self.info.playing))
    }

    /// Elapsed and total time; `None` without a timeline or with times off.
    pub fn times(&self) -> Option<(SharedString, SharedString)> {
        let timeline = self.timeline().filter(|_| self.settings.times)?;
        let position = timeline.position_at(media::now_ms(), self.info.playing);
        Some((clock(position).into(), clock(timeline.duration_ms).into()))
    }

    fn spins(&self, theme: &Theme) -> bool {
        self.info.playing
            && self.settings.spin
            && matches!(self.look, ArtworkLook::Round | ArtworkLook::Vinyl)
            && theme.tokens().motion.enabled
    }

    /// The rotation step of a surface in window `hwnd`, which is redrawn while the track plays:
    /// every frame of a spin, else once a second when progress shows. `seen`: the surface is not
    /// covered (a covered one only follows the time).
    pub fn animate(&self, id: &'static str, hwnd: isize, seen: bool, window: &mut Window, cx: &mut App) -> u16 {
        let theme = Theme::of(cx);
        let spins = self.spins(theme) && seen;
        let step = art::spin_step(self.spins(theme), cx);
        if spins {
            parts::tick(id, SPIN_FRAME, hwnd, window, cx);
        } else if self.info.playing && self.timeline().is_some() && (self.settings.progress || self.settings.times) {
            parts::tick(id, SECOND, hwnd, window, cx);
        }
        if self.settings.spin { step } else { 0 }
    }
}

/// White on the accent, or dark ink on a light one.
fn on(accent: Rgba) -> Rgba {
    let luma = 0.299 * f32::from(accent.r) + 0.587 * f32::from(accent.g) + 0.114 * f32::from(accent.b);
    if luma > 175.0 { Rgba { r: 0x14, g: 0x19, b: 0x22, a: 255 } } else { Rgba { r: 255, g: 255, b: 255, a: 255 } }
}

pub fn is_shown(hwnd: isize) -> bool {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::IsWindowVisible};
    unsafe { IsWindowVisible(HWND(hwnd as *mut _)).as_bool() }
}

/// Radius of the card: the Music card draws its own padding, background and no menu button.
pub fn card_radius(host: Host, info: Option<&MediaInfo>, cx: &App) -> f32 {
    match (host, info) {
        (Host::Desktop(_), Some(info)) => desktop::radius(settings(cx).look.of(classify(&info.source))),
        (Host::Desktop(_), None) => 14.0,
        _ => 8.0,
    }
}

fn idle(theme: &Theme, cx: &App) -> AnyElement {
    let c = &theme.tokens().colors;
    div()
        .flex()
        .items_center()
        .gap(theme.px(10.0))
        .p(theme.px(12.0))
        .child(idle_ring(28.0, 2.0, 14.0, theme))
        .child(
            ui::ellipsis(t(cx, "widgets.media.idle"))
                .text_size(theme.text_size(TextSize::Small))
                .text_color(hsla(c.text_secondary)),
        )
        .into_any_element()
}

/// The inside of the card in the panel or on the desktop.
pub fn body(
    media: Option<&MediaInfo>,
    host: Host,
    width: f32,
    art: &mut Artwork,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let theme = Theme::for_window(window, cx).clone();
    // Music starting or ending: one state fades out before the other fades in, so the last
    // session is kept while it leaves.
    let last = window.use_keyed_state("music-last", cx, |_, _| None::<MediaInfo>);
    let transition = Transition::token(cx, DurationToken::Normal, EasingToken::Standard);
    let on = animate("music-stage", f32::from(u8::from(media.is_some())), transition, window, cx);
    let info = match media {
        Some(info) => {
            last.update(cx, |last, _| {
                if last.as_ref() != Some(info) {
                    *last = Some(info.clone());
                }
            });
            Some(info.clone())
        }
        None if on > 0.5 => last.read(cx).clone(),
        None => None,
    };
    let (content, opacity) = match info.filter(|_| on > 0.5) {
        Some(info) => {
            let now = Now::of(&info, &theme, cx).glide_accent("music-accent", window, cx);
            let content = match host {
                Host::Panel(hwnd) => panel(&now, hwnd, art, theme, window, cx),
                Host::Desktop(hwnd) => desktop::card(&now, hwnd, width, art, theme, window, cx),
            };
            (content, on * 2.0 - 1.0)
        }
        None => {
            let content = match host {
                Host::Panel(_) => idle(&theme, cx),
                Host::Desktop(_) => desktop::idle(width, theme, cx),
            };
            (content, 1.0 - on * 2.0)
        }
    };
    let fill = matches!(host, Host::Desktop(_));
    vec![
        div()
            .w_full()
            .when(fill, |el| el.h_full())
            .when(opacity < 1.0, |el| el.opacity(opacity.max(0.0)))
            .child(content)
            .into_any_element(),
    ]
}

/// Opens the player on a click, when the setting allows it.
fn opens_player(
    id: &'static str,
    now: &Now,
    child: zuno_shell::gpui::Div,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    if !now.settings.click_opens {
        return child.into_any_element();
    }
    let source = now.info.source.clone();
    let label = t(cx, "widgets.media.openPlayer");
    let (el, _) = interactive(id, label, Some(handler(move |_, cx| open_player(&source, cx))), window, cx);
    el.flex_none().dimming().child(child).into_any_element()
}

fn panel(now: &Now, hwnd: isize, art: &mut Artwork, theme: Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let step = now.animate("music-panel", hwnd, true, window, cx);
    let kit = Kit::new(theme, 1.0);
    let c = &kit.theme.tokens().colors;
    let cover = parts::cover(&kit, now, art, ("panel-record", "panel-art"), 42.0, 6.0, true, step, window);
    let cover = opens_player("music-open", now, cover, window, cx);
    let row = div()
        .flex()
        .items_center()
        .gap(kit.px(10.0))
        .child(cover)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(kit.px(1.0))
                .opacity(parts::track_arrival("music-title", now, window, cx))
                .child(ui::ellipsis(now.info.title.clone()).text_size(kit.px(12.0)).font_weight(kit.theme.semibold()))
                .child(ui::ellipsis(now.artist(cx)).text_size(kit.px(11.0)).text_color(hsla(c.text_secondary))),
        )
        .child(parts::play_button(&kit, now, "music-play", (30.0, 13.0), window, cx));
    let time =
        |text: SharedString| div().flex_none().text_size(kit.px(9.0)).text_color(hsla(c.text_tertiary)).child(text);
    let played = parts::played("music-played", now, window, cx);
    let times = played.times.clone();
    let progress = played.share.map(|_| {
        div()
            .flex()
            .items_center()
            .gap(kit.px(8.0))
            .children(times.clone().map(|(elapsed, _)| time(elapsed)))
            .child(parts::seek_bar(&kit, "music-seek", now, 3.0, &played, window, cx).flex_1())
            .children(times.map(|(_, total)| time(total)))
    });
    div()
        .flex()
        .flex_col()
        .gap(kit.px(8.0))
        .p(kit.px(10.0))
        .rounded(kit.px(8.0))
        .bg(parts::tint(now.accent, 0.10, 1.0))
        .child(row)
        .children(progress)
        .into_any_element()
}

/// An empty track ring with the music glyph inside: what Music shows with nothing playing (the rail
/// icon and the panel card's mark), like the designed ring without its progress or cover.
fn idle_ring(side: f32, thickness: f32, glyph: f32, theme: &Theme) -> zuno_shell::gpui::Div {
    let color = hsla(theme.tokens().colors.glyph);
    div()
        .relative()
        .flex_none()
        .size(theme.px(side))
        .flex()
        .items_center()
        .justify_center()
        .child(parts::ring(theme.px(side), theme.px(thickness), 0.0, color))
        .child(Glyph::new("music").size(glyph).color(color))
}

/// The live rail icon: a circular cover or vinyl disc inside its 48 px progress ring; with no
/// session, an empty track ring with the music glyph. Never a card: the rail draws no shadow for it.
pub fn rail(
    media: Option<&MediaInfo>,
    hwnd: isize,
    art: &mut Artwork,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(info) = media else { return idle_ring(RAIL_TILE, 3.0, 18.0, Theme::of(cx)).into_any_element() };
    let theme = Theme::of(cx).clone();
    let now = Now::of(info, &theme, cx);
    if now.info.playing && now.progress().is_some() {
        parts::tick("music-rail", SECOND, hwnd, window, cx);
    }
    let kit = Kit::new(theme, 1.0);
    let cover = if now.look == ArtworkLook::Vinyl {
        parts::vinyl(&kit, &now, art, ("rail-record", "rail-art"), 36.0, 0, window)
    } else {
        parts::disc(&kit, &now, art, "rail-art", 36.0, 0, window)
    };
    div()
        .relative()
        .size(kit.px(RAIL_TILE))
        .child(parts::ring(kit.px(RAIL_TILE), kit.px(3.0), now.progress().unwrap_or(0.0), hsla(now.accent)))
        .child(cover.absolute().left(kit.px(6.0)).top(kit.px(6.0)))
        .when(!now.info.playing, |el| el.opacity(0.8))
        .into_any_element()
}
