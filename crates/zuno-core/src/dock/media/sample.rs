//! Debug builds only: a pretend player for looking at the Music widget without playing anything.
//! `ZUNO_MEDIA_SAMPLE` names a JSON file that is read again whenever it changes: `title`, `artist`,
//! `album`, `source`, `cover` (an image path), `duration` and `position` (seconds), `playing`. A file
//! without a title is a PC with nothing playing.

use std::{ffi::OsStr, sync::mpsc, time::Duration};

use super::{Artwork, MediaCommand, MediaInfo, Message, Repeat, now_ms, shared};
use crate::widgets::media::Timeline;

const LOOK: Duration = Duration::from_millis(150);

#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct Script {
    title: String,
    artist: String,
    album: String,
    source: String,
    cover: String,
    duration: u64,
    position: u64,
    playing: bool,
}

fn info(script: Script) -> Option<MediaInfo> {
    let mut state = shared();
    let bytes = std::fs::read(&script.cover).ok();
    let changed = state.art.1.as_ref().map(|a| &a.bytes) != bytes.as_ref();
    if changed {
        state.art = (state.art.0 + 1, bytes.map(|bytes| Artwork { mime: String::new(), bytes }));
    }
    let art = if state.art.1.is_some() { state.art.0 } else { 0 };
    (!script.title.is_empty()).then(|| MediaInfo {
        title: script.title,
        artist: script.artist,
        album: script.album,
        source: script.source,
        playing: script.playing,
        can_previous: true,
        can_next: true,
        can_shuffle: true,
        can_repeat: true,
        can_seek: true,
        art,
        timeline: (script.duration > 0).then(|| Timeline {
            position_ms: script.position * 1000,
            duration_ms: script.duration * 1000,
            updated_ms: now_ms(),
        }),
        ..MediaInfo::default()
    })
}

fn apply(info: &mut MediaInfo, command: MediaCommand) {
    let playing = info.playing;
    if let Some(timeline) = &mut info.timeline {
        let now = now_ms();
        let at = timeline.position_at(now, playing);
        *timeline = Timeline { position_ms: at, updated_ms: now, ..*timeline };
        if let MediaCommand::Seek(to) = command {
            timeline.position_ms = to;
        }
    }
    match command {
        MediaCommand::TogglePlayPause => info.playing = !playing,
        MediaCommand::ToggleShuffle => info.shuffle = !info.shuffle,
        MediaCommand::CycleRepeat => {
            info.repeat = match info.repeat {
                Repeat::Off => Repeat::All,
                Repeat::All => Repeat::One,
                Repeat::One => Repeat::Off,
            }
        }
        _ => {}
    }
}

/// Plays the script until the widget stops watching.
pub(super) fn watch(path: &OsStr, receiver: &mpsc::Receiver<Message>, listener: &dyn Fn(Option<MediaInfo>)) {
    let (mut read, mut now) = (None, None);
    loop {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        if read.as_ref() != Some(&text) {
            now = info(serde_json::from_str(&text).unwrap_or_default());
            read = Some(text);
            listener(now.clone());
        }
        match receiver.recv_timeout(LOOK) {
            Ok(Message::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Ok(Message::Command(command)) => {
                if let Some(info) = &mut now {
                    apply(info, command);
                }
                listener(now.clone());
            }
            _ => {}
        }
    }
}
