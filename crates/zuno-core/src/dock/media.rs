//! The Windows media sessions (SMTC), watched only while something shows the Music widget
//! ([`start`] / [`stop`]). One worker thread owns the sessions and their event subscriptions,
//! picks the one to follow ([`crate::widgets::media::select`]) and pushes it on changes only:
//! sessions, media properties, playback state and the timeline reports players send. Artwork is
//! read once per media properties change of the followed session and kept in memory; the info
//! only carries its generation number. Nothing polls.

#[cfg(debug_assertions)]
mod sample;

use std::{
    sync::{Mutex, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use windows::{
    Foundation::TypedEventHandler,
    Media::{
        Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionMediaProperties as Properties,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        MediaPlaybackAutoRepeatMode as AutoRepeat,
    },
    Storage::Streams::{DataReader, IInputStream},
    core::{Interface, Result},
};

use crate::widgets::media::{self as model, Candidate, MediaSettings, Player, Timeline};

/// Thumbnails larger than this are ignored (a cover is usually well under 200 KB).
const MAX_ARTWORK_BYTES: u64 = 4 * 1024 * 1024;

/// The session manager can be unavailable for a while (early at sign-in): retry with backoff.
const RETRY_MIN: Duration = Duration::from_secs(2);
const RETRY_MAX: Duration = Duration::from_secs(300);

/// 100 ns ticks between 1601-01-01 and 1970-01-01.
const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    /// Empty when the player does not report it.
    pub album: String,
    /// AUMID (or executable name for classic apps) of the app that owns the session.
    pub source: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    /// The player lets others change the position.
    pub can_seek: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// Generation of the current artwork ([`artwork`]); 0 when the session has none.
    pub art: u32,
    /// `None` when the player reports no duration.
    pub timeline: Option<Timeline>,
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
    ToggleShuffle,
    /// Off → all → one → off.
    CycleRepeat,
    /// To this position of the track, in ms.
    Seek(u64),
}

/// Current time on the clock of [`Timeline::updated_ms`].
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Properties,
    Playback,
    Timeline,
}

enum Message {
    Sessions,
    Session(u64, Change),
    Configure(Box<MediaSettings>),
    Command(MediaCommand),
    Stop,
}

struct Shared {
    sender: Option<mpsc::Sender<Message>>,
    /// Rises with every [`start`]: a thread only touches the state of its own run.
    epoch: u64,
    /// The last watcher thread, joined by the next one so their sessions never overlap.
    thread: Option<JoinHandle<()>>,
    /// Current artwork and its generation.
    art: (u32, Option<Artwork>),
    /// Players with a session now, and whether one of theirs plays.
    players: Vec<(Player, bool)>,
}

static SHARED: Mutex<Shared> =
    Mutex::new(Shared { sender: None, epoch: 0, thread: None, art: (0, None), players: Vec::new() });

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

fn send(message: Message) {
    if let Some(sender) = &shared().sender {
        let _ = sender.send(message);
    }
}

/// Starts watching on a background thread; `listener` gets every change (`None`: no session to
/// follow). While already watching it only applies `settings`.
pub fn start(settings: MediaSettings, listener: impl Fn(Option<MediaInfo>) + Send + 'static) {
    let mut state = shared();
    if let Some(sender) = &state.sender {
        let _ = sender.send(Message::Configure(Box::new(settings)));
        return;
    }
    let (sender, receiver) = mpsc::channel();
    let events = sender.clone();
    let epoch = state.epoch.wrapping_add(1);
    let previous = state.thread.take();
    let spawned = std::thread::Builder::new().name("zuno-media".into()).spawn(move || {
        if let Some(previous) = previous {
            let _ = previous.join();
        }
        let _exit = Exit(epoch);
        watch(settings, events, receiver, epoch, &listener);
    });
    match spawned {
        Ok(thread) => {
            state.epoch = epoch;
            state.sender = Some(sender);
            state.thread = Some(thread);
        }
        Err(e) => eprintln!("cannot start media watcher: {e}"),
    }
}

/// Runs the watcher until [`stop`], retrying with backoff while the session manager fails.
fn watch(
    mut settings: MediaSettings,
    events: mpsc::Sender<Message>,
    receiver: mpsc::Receiver<Message>,
    epoch: u64,
    listener: &dyn Fn(Option<MediaInfo>),
) {
    #[cfg(debug_assertions)]
    if let Some(script) = std::env::var_os("ZUNO_MEDIA_SAMPLE") {
        return sample::watch(&script, &receiver, listener);
    }
    let mut backoff = RETRY_MIN;
    loop {
        match Watcher::run(settings.clone(), events.clone(), &receiver, epoch, listener) {
            Ok(()) => return,
            Err(e) => eprintln!("media session unavailable, retrying in {backoff:?}: {e:?}"),
        }
        let until = Instant::now() + backoff;
        loop {
            match receiver.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Message::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Ok(Message::Configure(next)) => settings = *next,
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
        }
        backoff = (backoff * 2).min(RETRY_MAX);
    }
}

/// Clears the watching state when its thread ends for any reason (stop, panic), so the next
/// [`start`] starts a new one instead of sending to a dead thread.
struct Exit(u64);

impl Drop for Exit {
    fn drop(&mut self) {
        let mut state = shared();
        if state.epoch == self.0 && state.sender.is_some() {
            state.sender = None;
            state.art.1 = None;
            state.players.clear();
        }
    }
}

/// Stops watching: the thread unsubscribes everything and ends. The listener hears nothing more.
pub fn stop() {
    let mut state = shared();
    if let Some(sender) = state.sender.take() {
        let _ = sender.send(Message::Stop);
    }
    state.art.1 = None;
    state.players.clear();
}

pub fn is_watching() -> bool {
    shared().sender.is_some()
}

/// The artwork of the followed session, if it has one.
pub fn artwork() -> Option<Artwork> {
    shared().art.1.clone()
}

/// Players that have a session now (`true`: playing).
pub fn players() -> Vec<(Player, bool)> {
    shared().players.clone()
}

/// Sends a transport command to the followed session (returns at once).
pub fn command(command: MediaCommand) {
    send(Message::Command(command));
}

struct Tracked {
    key: u64,
    source: String,
    session: Session,
    /// Properties, playback and timeline event tokens.
    tokens: [i64; 3],
    info: MediaInfo,
    /// Rises with every media properties change, so the artwork is read once per change.
    version: u32,
    started: u64,
}

impl Tracked {
    fn subscribe(key: u64, session: Session, events: &mpsc::Sender<Message>) -> Result<Self> {
        let source = session.SourceAppUserModelId()?.to_string();
        let info = MediaInfo { source: source.clone(), ..MediaInfo::default() };
        let mut tracked = Self { key, source, session, tokens: [0; 3], info, version: 0, started: 0 };
        // A failed registration must not leave the earlier handlers behind.
        if let Err(e) = tracked.register(events) {
            tracked.unsubscribe();
            return Err(e);
        }
        Ok(tracked)
    }

    fn register(&mut self, events: &mpsc::Sender<Message>) -> Result<()> {
        let key = self.key;
        let handler = |change: Change| {
            let events = Mutex::new(events.clone());
            move || {
                if let Ok(events) = events.lock() {
                    let _ = events.send(Message::Session(key, change));
                }
            }
        };
        let (props, playback, timeline) =
            (handler(Change::Properties), handler(Change::Playback), handler(Change::Timeline));
        self.tokens[0] = self.session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            props();
            Ok(())
        }))?;
        self.tokens[1] = self.session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            playback();
            Ok(())
        }))?;
        self.tokens[2] = self.session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            timeline();
            Ok(())
        }))?;
        Ok(())
    }

    /// Removes the handlers registered so far (a zero token was never registered).
    fn unsubscribe(&self) {
        let [props, playback, timeline] = self.tokens;
        if props != 0 {
            let _ = self.session.RemoveMediaPropertiesChanged(props);
        }
        if playback != 0 {
            let _ = self.session.RemovePlaybackInfoChanged(playback);
        }
        if timeline != 0 {
            let _ = self.session.RemoveTimelinePropertiesChanged(timeline);
        }
    }

    fn read(&mut self, change: Change) {
        let result = match change {
            Change::Properties => self.read_properties(),
            Change::Playback => self.read_playback(),
            Change::Timeline => self.read_timeline(),
        };
        // A closing session fails every call; the sessions event removes it.
        let _ = result;
    }

    fn properties(&self) -> Result<Properties> {
        self.session.TryGetMediaPropertiesAsync()?.join()
    }

    fn read_properties(&mut self) -> Result<()> {
        let props = self.properties()?;
        self.info.title = props.Title()?.to_string();
        self.info.artist = props.Artist()?.to_string();
        self.info.album = props.AlbumTitle().map(|a| a.to_string()).unwrap_or_default();
        self.version = self.version.wrapping_add(1);
        Ok(())
    }

    fn read_playback(&mut self) -> Result<()> {
        let playback = self.session.GetPlaybackInfo()?;
        let controls = playback.Controls()?;
        let info = &mut self.info;
        info.playing = playback.PlaybackStatus()? == Status::Playing;
        info.can_previous = controls.IsPreviousEnabled().unwrap_or(true);
        info.can_next = controls.IsNextEnabled().unwrap_or(true);
        info.can_shuffle = controls.IsShuffleEnabled().unwrap_or(false);
        info.can_repeat = controls.IsRepeatEnabled().unwrap_or(false);
        info.can_seek = controls.IsPlaybackPositionEnabled().unwrap_or(false);
        info.shuffle = playback.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false);
        info.repeat = match playback.AutoRepeatMode().and_then(|v| v.Value()) {
            Ok(AutoRepeat::List) => Repeat::All,
            Ok(AutoRepeat::Track) => Repeat::One,
            _ => Repeat::Off,
        };
        // Most players report the position along with a pause or a resume.
        self.read_timeline()
    }

    fn read_timeline(&mut self) -> Result<()> {
        let timeline = self.session.GetTimelineProperties()?;
        let start = timeline.StartTime()?.Duration;
        let duration = (timeline.EndTime()?.Duration - start).max(0) / 10_000;
        let position = (timeline.Position()?.Duration - start).max(0) / 10_000;
        let updated = (timeline.LastUpdatedTime()?.UniversalTime - UNIX_EPOCH_TICKS) / 10_000;
        let updated = if updated > 0 { updated as u64 } else { now_ms() };
        self.info.timeline = (duration > 0).then_some(Timeline {
            position_ms: position as u64,
            duration_ms: duration as u64,
            updated_ms: updated,
        });
        Ok(())
    }
}

struct Watcher<'a> {
    manager: Manager,
    events: mpsc::Sender<Message>,
    settings: MediaSettings,
    sessions: Vec<Tracked>,
    followed: Option<u64>,
    next_key: u64,
    /// Rising counter of "started playing".
    starts: u64,
    /// Session and properties version the artwork was read from.
    art_of: Option<(u64, u32)>,
    sent: Option<Option<MediaInfo>>,
    epoch: u64,
    listener: &'a dyn Fn(Option<MediaInfo>),
}

impl<'a> Watcher<'a> {
    fn run(
        settings: MediaSettings,
        events: mpsc::Sender<Message>,
        receiver: &mpsc::Receiver<Message>,
        epoch: u64,
        listener: &'a dyn Fn(Option<MediaInfo>),
    ) -> Result<()> {
        let manager = Manager::RequestAsync()?.join()?;
        let changed = Mutex::new(events.clone());
        let token = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            if let Ok(events) = changed.lock() {
                let _ = events.send(Message::Sessions);
            }
            Ok(())
        }))?;
        let mut watcher = Watcher {
            manager,
            events,
            settings,
            sessions: Vec::new(),
            followed: None,
            next_key: 0,
            starts: 0,
            art_of: None,
            sent: None,
            epoch,
            listener,
        };
        watcher.resync();
        watcher.publish();
        'run: while let Ok(first) = receiver.recv() {
            // A track change raises several events at once: read, then publish once.
            let mut batch = vec![first];
            batch.extend(receiver.try_iter());
            let mut changes: Vec<(u64, Change)> = Vec::new();
            for message in batch {
                match message {
                    Message::Sessions => watcher.resync(),
                    Message::Session(key, change) => {
                        if !changes.contains(&(key, change)) {
                            changes.push((key, change));
                        }
                    }
                    Message::Configure(settings) => watcher.settings = *settings,
                    Message::Command(command) => watcher.run_command(command),
                    Message::Stop => break 'run,
                }
            }
            for (key, change) in changes {
                watcher.read(key, change);
            }
            watcher.publish();
        }
        let _ = watcher.manager.RemoveSessionsChanged(token);
        watcher.sessions.iter().for_each(Tracked::unsubscribe);
        Ok(())
    }

    /// Follows the list of sessions, keeping what is known about the ones still there.
    fn resync(&mut self) {
        let Ok(list) = self.manager.GetSessions() else { return };
        let mut old = std::mem::take(&mut self.sessions);
        for session in list {
            let Ok(source) = session.SourceAppUserModelId().map(|s| s.to_string()) else { continue };
            if let Some(i) = old.iter().position(|t| t.source == source && t.session == session) {
                self.sessions.push(old.swap_remove(i));
                continue;
            }
            self.next_key += 1;
            if let Ok(mut tracked) = Tracked::subscribe(self.next_key, session, &self.events) {
                tracked.read(Change::Properties);
                tracked.read(Change::Playback);
                if tracked.info.playing {
                    self.starts += 1;
                    tracked.started = self.starts;
                }
                self.sessions.push(tracked);
            }
        }
        old.iter().for_each(Tracked::unsubscribe);
    }

    fn read(&mut self, key: u64, change: Change) {
        let Some(tracked) = self.sessions.iter_mut().find(|t| t.key == key) else { return };
        let was = tracked.info.playing;
        tracked.read(change);
        if tracked.info.playing && !was {
            self.starts += 1;
            tracked.started = self.starts;
        }
    }

    fn publish(&mut self) {
        // A session that only exists (no title yet, e.g. a paused browser tab) is not one.
        let usable: Vec<&Tracked> = self.sessions.iter().filter(|t| !t.info.title.is_empty()).collect();
        let candidates: Vec<Candidate> = usable
            .iter()
            .map(|t| Candidate { player: model::classify(&t.source), playing: t.info.playing, started: t.started })
            .collect();
        let current = usable.iter().position(|t| Some(t.key) == self.followed);
        let followed = model::select(&candidates, &self.settings, current).map(|i| usable[i]);

        let mut players: Vec<(Player, bool)> = Vec::new();
        for c in &candidates {
            match players.iter_mut().find(|(p, _)| *p == c.player) {
                Some(entry) => entry.1 |= c.playing,
                None => players.push((c.player, c.playing)),
            }
        }

        let wanted = followed.map(|t| (t.key, t.version));
        let art = (wanted != self.art_of).then(|| {
            match followed.map(|t| t.properties().and_then(|p| read_artwork(&p))).transpose() {
                Ok(art) => {
                    self.art_of = wanted;
                    art.flatten()
                }
                // Not marked as read: the next publish tries again.
                Err(_) => None,
            }
        });
        self.followed = followed.map(|t| t.key);
        let info = followed.map(|t| t.info.clone());

        let info = {
            let mut state = shared();
            // Stopped (or restarted) meanwhile: leave the newer state alone.
            if state.sender.is_none() || state.epoch != self.epoch {
                return;
            }
            state.players = players;
            if let Some(art) = art
                && state.art.1 != art
            {
                state.art.0 = state.art.0.wrapping_add(1).max(1);
                state.art.1 = art;
            }
            let generation = if state.art.1.is_some() { state.art.0 } else { 0 };
            info.map(|i| MediaInfo { art: generation, ..i })
        };
        if self.sent.as_ref() != Some(&info) {
            self.sent = Some(info.clone());
            (self.listener)(info);
        }
    }

    fn run_command(&self, command: MediaCommand) {
        let Some(tracked) = self.sessions.iter().find(|t| Some(t.key) == self.followed) else { return };
        let session = &tracked.session;
        let result = match command {
            MediaCommand::Previous => session.TrySkipPreviousAsync().map(drop),
            MediaCommand::TogglePlayPause => session.TryTogglePlayPauseAsync().map(drop),
            MediaCommand::Next => session.TrySkipNextAsync().map(drop),
            MediaCommand::ToggleShuffle => session.TryChangeShuffleActiveAsync(!tracked.info.shuffle).map(drop),
            MediaCommand::CycleRepeat => {
                let next = match tracked.info.repeat {
                    Repeat::Off => AutoRepeat::List,
                    Repeat::All => AutoRepeat::Track,
                    Repeat::One => AutoRepeat::None,
                };
                session.TryChangeAutoRepeatModeAsync(next).map(drop)
            }
            // The position counts from the start the player reports, which is not always zero.
            MediaCommand::Seek(ms) => session
                .GetTimelineProperties()
                .and_then(|t| t.StartTime())
                .and_then(|start| session.TryChangePlaybackPositionAsync(start.Duration + ms as i64 * 10_000))
                .map(drop),
        };
        if let Err(e) = result {
            eprintln!("media command {command:?} failed: {e:?}");
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ended_watcher_clears_only_its_own_run() {
        let (sender, _receiver) = mpsc::channel();
        {
            let mut state = shared();
            state.epoch = 7;
            state.sender = Some(sender);
        }
        drop(Exit(6));
        assert!(is_watching(), "an older thread leaves a newer run alone");
        drop(Exit(7));
        assert!(!is_watching(), "the next start must spawn a new watcher");
    }
}
