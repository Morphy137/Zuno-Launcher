//! The Windows media session (SMTC): title, artist and source app of the current session, pushed
//! on change events only (session, media properties, playback state). Timeline events are not
//! subscribed, so a playing track costs nothing between changes.

use std::sync::{Arc, Mutex, OnceLock};

use windows::{
    Foundation::TypedEventHandler,
    Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    },
    core::Result,
};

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
    let watch = Watch { manager: manager.clone(), listener, session: Mutex::new(None) };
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
                notify(s.as_ref());
                Ok(())
            }));
            let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(|s: windows_core::Ref<Session>, _| {
                notify(s.as_ref());
                Ok(())
            }));
            if let (Ok(props), Ok(playback)) = (props, playback) {
                *slot = Some((session.clone(), props, playback));
            }
        }
    }
    notify(current.as_ref());
}

fn read(session: &Session) -> Result<MediaInfo> {
    let props = session.TryGetMediaPropertiesAsync()?.join()?;
    let playback = session.GetPlaybackInfo()?;
    let controls = playback.Controls()?;
    Ok(MediaInfo {
        title: props.Title()?.to_string(),
        artist: props.Artist()?.to_string(),
        source: session.SourceAppUserModelId()?.to_string(),
        playing: playback.PlaybackStatus()? == Status::Playing,
        can_previous: controls.IsPreviousEnabled().unwrap_or(true),
        can_next: controls.IsNextEnabled().unwrap_or(true),
    })
}

fn notify(session: Option<&Session>) {
    let Some(watch) = WATCH.get() else { return };
    // A session that only exists (no title yet, e.g. a paused browser tab) shows nothing.
    let info = session.and_then(|s| read(s).ok()).filter(|i| !i.title.is_empty());
    (watch.listener)(info);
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
