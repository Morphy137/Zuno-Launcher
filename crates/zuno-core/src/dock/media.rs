//! The Windows media session (SMTC): title, artist and source app of the current session, pushed
//! on change events only (session, media properties, playback state). Timeline events are not
//! subscribed, so a playing track costs nothing between changes. Artwork is read once per media
//! properties change and kept in memory; the info only carries its generation number.

use std::sync::{Arc, Mutex, OnceLock};

use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    Storage::Streams::{DataReader, IInputStream},
    core::{Interface, Result},
};

/// Thumbnails larger than this are ignored (a cover is usually well under 200 KB).
const MAX_ARTWORK_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    /// AUMID (or executable name for classic apps) of the app that owns the session.
    pub source: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
    /// Generation of the current artwork ([`artwork`]); 0 when the session has none.
    pub art: u32,
}

/// The cover image of the current session, as the app provided it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Artwork {
    pub mime: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaCommand {
    Previous,
    TogglePlayPause,
    Next,
}

type Listener = Arc<dyn Fn(Option<MediaInfo>) + Send + Sync>;

struct Watch {
    manager: Manager,
    listener: Listener,
    /// The session whose events we are subscribed to, with its event tokens.
    session: Mutex<Option<(Session, i64, i64)>>,
    /// Current artwork and its generation.
    art: Mutex<(u32, Option<Artwork>)>,
}

static WATCH: OnceLock<Watch> = OnceLock::new();

/// Starts watching on a background thread; `listener` gets every change (`None`: no session).
/// Safe to call once; later calls are ignored.
pub fn start(listener: impl Fn(Option<MediaInfo>) + Send + Sync + 'static) {
    let listener: Listener = Arc::new(listener);
    let spawned = std::thread::Builder::new().name("zuno-media".into()).spawn(move || {
        if let Err(e) = init(listener) {
            eprintln!("media session unavailable: {e:?}");
        }
    });
    if let Err(e) = spawned {
        eprintln!("cannot start media watcher: {e}");
    }
}

fn init(listener: Listener) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let watch = Watch { manager: manager.clone(), listener, session: Mutex::new(None), art: Mutex::new((0, None)) };
    if WATCH.set(watch).is_err() {
        return Ok(());
    }
    manager.CurrentSessionChanged(&TypedEventHandler::new(|_, _| {
        on_session_changed();
        Ok(())
    }))?;
    on_session_changed();
    Ok(())
}

fn on_session_changed() {
    let Some(watch) = WATCH.get() else { return };
    let current = watch.manager.GetCurrentSession().ok();
    {
        let mut slot = watch.session.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((old, props, playback)) = slot.take() {
            let _ = old.RemoveMediaPropertiesChanged(props);
            let _ = old.RemovePlaybackInfoChanged(playback);
        }
        if let Some(session) = &current {
            let props = session.MediaPropertiesChanged(&TypedEventHandler::new(|s: windows_core::Ref<Session>, _| {
                notify(s.as_ref(), true);
                Ok(())
            }));
            let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(|s: windows_core::Ref<Session>, _| {
                notify(s.as_ref(), false);
                Ok(())
            }));
            if let (Ok(props), Ok(playback)) = (props, playback) {
                *slot = Some((session.clone(), props, playback));
            }
        }
    }
    notify(current.as_ref(), true);
}

fn read_artwork(props: &Properties) -> Result<Option<Artwork>> {
    let Ok(reference) = props.Thumbnail() else { return Ok(None) };
    let stream = reference.OpenReadAsync()?.join()?;
    let size = stream.Size()?;
    if size == 0 || size > MAX_ARTWORK_BYTES {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream.cast::<IInputStream>()?)?;
    let loaded = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut bytes)?;
    let mime = stream.ContentType().map(|m| m.to_string()).unwrap_or_default();
    let mime = if mime.starts_with("image/") { mime } else { "image/png".into() };
    Ok(Some(Artwork { mime, bytes }))
}

/// Stores new artwork and returns its generation (unchanged when the image is the same).
fn update_artwork(watch: &Watch, art: Option<Artwork>) -> u32 {
    let mut slot = watch.art.lock().unwrap_or_else(|e| e.into_inner());
    if slot.1 != art {
        slot.0 = slot.0.wrapping_add(1).max(1);
        slot.1 = art;
    }
    if slot.1.is_some() { slot.0 } else { 0 }
}

fn read(watch: &Watch, session: &Session, props_changed: bool) -> Result<MediaInfo> {
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let art = if props_changed {
        update_artwork(watch, read_artwork(&props).unwrap_or(None))
    } else {
        let slot = watch.art.lock().unwrap_or_else(|e| e.into_inner());
        if slot.1.is_some() { slot.0 } else { 0 }
    };
    let playback = session.GetPlaybackInfo()?;
    let controls = playback.Controls()?;
    Ok(MediaInfo {
        title: props.Title()?.to_string(),
        artist: props.Artist()?.to_string(),
        source: session.SourceAppUserModelId()?.to_string(),
        playing: playback.PlaybackStatus()? == Status::Playing,
        can_previous: controls.IsPreviousEnabled().unwrap_or(true),
        can_next: controls.IsNextEnabled().unwrap_or(true),
        art,
    })
}

fn notify(session: Option<&Session>, props_changed: bool) {
    let Some(watch) = WATCH.get() else { return };
    // A session that only exists (no title yet, e.g. a paused browser tab) shows nothing.
    let info = session.and_then(|s| read(watch, s, props_changed).ok()).filter(|i| !i.title.is_empty());
    if info.is_none() {
        update_artwork(watch, None);
    }
    (watch.listener)(info);
}

/// The artwork of the current session, if it has one.
pub fn artwork() -> Option<Artwork> {
    WATCH.get().and_then(|w| w.art.lock().unwrap_or_else(|e| e.into_inner()).1.clone())
}

/// Sends a transport command to the current session (fire and forget, off the UI thread).
pub fn command(cmd: MediaCommand) {
    let Some(watch) = WATCH.get() else { return };
    let Ok(session) = watch.manager.GetCurrentSession() else { return };
    let result = match cmd {
        MediaCommand::Previous => session.TrySkipPreviousAsync(),
        MediaCommand::TogglePlayPause => session.TryTogglePlayPauseAsync(),
        MediaCommand::Next => session.TrySkipNextAsync(),
    };
    if let Err(e) = result {
        eprintln!("media command {cmd:?} failed: {e:?}");
    }
}
