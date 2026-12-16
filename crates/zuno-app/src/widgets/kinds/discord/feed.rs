//! The data behind every surface. Windows gives an unpackaged app no change event for other apps'
//! notifications, so the list is read again on a timer: every [`SHOWING`] while a surface shows
//! the widget, every [`WAITING`] otherwise, and only while the widget is placed. Messages are kept
//! in memory only.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use zuno_core::{
    discord::{
        Inbox, Thread, capture,
        source::{Sample, Source, SourceError, WindowsNotifications, unix_now},
    },
    focus, launch,
    widgets::{DiscordSettings, WidgetKind},
};
use zuno_shell::gpui::{App, AppContext as _, Global, Task};

use crate::{hub, state::Store};

const SHOWING: Duration = Duration::from_secs(3);
const WAITING: Duration = Duration::from_secs(30);

/// A surface that can show the widget.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Hub,
    Desktop,
    Dock,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Loading,
    Ready,
    /// Windows refused notification access.
    Denied,
    Failed,
}

type Shared = Arc<Mutex<Box<dyn Source>>>;

#[derive(Default)]
struct Feed {
    visible: [bool; 3],
    settings: Option<DiscordSettings>,
    source: Option<Shared>,
    inbox: Inbox,
    status: Status,
    sharing: bool,
    /// The minute last drawn, so "2 min" moves on.
    minute: i64,
    reading: bool,
    /// Something changed during the read: run another when it ends.
    again: bool,
    timer: Option<Task<()>>,
}

impl Global for Feed {}

/// What a surface draws.
#[derive(Clone)]
pub struct Data {
    pub status: Status,
    pub settings: DiscordSettings,
    pub threads: Vec<Thread>,
    /// Message text is withheld (screen share or Focus).
    pub hidden: bool,
    pub now: i64,
}

impl Data {
    /// Messages the surfaces count: one conversation each.
    pub fn count(&self) -> usize {
        self.threads.len()
    }
}

/// Hiding asked by a Focus session or a screen share.
fn hidden(settings: &DiscordSettings, sharing: bool) -> bool {
    let quiet = focus::quiet();
    quiet.hide_discord_previews
        || (settings.hide_in_focus && quiet.focusing)
        || (settings.hide_while_sharing && sharing)
}

pub fn data(cx: &App) -> Data {
    let now = unix_now();
    let feed = cx.try_global::<Feed>();
    // The config wins over the feed's copy, which follows it a moment later.
    let settings = Store::of(cx).config.discord().cloned().unwrap_or_default();
    let threads = feed.map_or_else(Vec::new, |f| f.inbox.threads(&settings, now));
    Data {
        status: feed.map_or(Status::Loading, |f| f.status),
        hidden: hidden(&settings, feed.is_some_and(|f| f.sharing)),
        threads,
        settings,
        now,
    }
}

/// Servers and channels seen, and the people seen (newest first), for the settings.
pub fn seen(cx: &App) -> (Vec<(String, Vec<String>)>, Vec<String>) {
    cx.try_global::<Feed>().map_or_else(Default::default, |f| (f.inbox.servers(), f.inbox.people()))
}

pub fn open(cx: &mut App) {
    cx.background_spawn(async {
        if let Err(e) = launch::open_discord() {
            eprintln!("Discord not opened: {e}");
        }
    })
    .detach();
}

pub fn set_visible(place: Place, visible: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.visible[place as usize] == visible {
        return;
    }
    let was = feed.visible.contains(&true);
    feed.visible[place as usize] = visible;
    if visible && !was {
        refresh(cx);
    } else if !visible {
        schedule(cx);
    }
}

/// Follows the config: the widget placed, removed or its settings changed.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let settings = config.widget_active(WidgetKind::Discord).then(|| config.discord().cloned()).flatten();
    let feed = cx.default_global::<Feed>();
    if feed.settings == settings {
        return;
    }
    feed.settings = settings;
    if feed.settings.is_none() {
        // Removed: forget the messages and stop.
        feed.source = None;
        feed.inbox.clear();
        feed.status = Status::Loading;
        feed.timer = None;
        cx.refresh_windows();
        return;
    }
    cx.refresh_windows();
    refresh(cx);
}

/// Debug builds can feed fixed messages instead of Windows' list (`ZUNO_DISCORD_SAMPLE=1`).
fn source() -> Box<dyn Source> {
    if cfg!(debug_assertions) && std::env::var_os("ZUNO_DISCORD_SAMPLE").is_some() {
        Box::new(Sample::default())
    } else {
        Box::new(WindowsNotifications)
    }
}

fn refresh(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    let Some(settings) = &feed.settings else { return };
    if feed.reading {
        feed.again = true;
        return;
    }
    let watch_sharing = settings.hide_while_sharing;
    feed.reading = true;
    feed.timer = None;
    let source = feed.source.get_or_insert_with(|| Arc::new(Mutex::new(source()))).clone();
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move {
            let notices = source.lock().unwrap_or_else(|e| e.into_inner()).read();
            (notices, watch_sharing && capture::screen_sharing())
        });
        let (notices, sharing) = read.await;
        cx.update(|cx| finish(notices, sharing, cx));
    })
    .detach();
}

fn finish(notices: Result<Vec<zuno_core::discord::Notice>, SourceError>, sharing: bool, cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    feed.reading = false;
    let Some(settings) = feed.settings.clone() else { return };
    let now = unix_now();
    let (status, mut changed) = match notices {
        Ok(notices) => (Status::Ready, feed.inbox.ingest(notices)),
        Err(SourceError::Denied) => (Status::Denied, false),
        Err(SourceError::Failed(e)) => {
            if feed.status != Status::Failed {
                eprintln!("Discord notifications not read: {e}");
            }
            (Status::Failed, false)
        }
    };
    changed |= feed.inbox.prune(now, settings.keep.seconds());
    changed |= std::mem::replace(&mut feed.status, status) != status;
    changed |= std::mem::replace(&mut feed.sharing, sharing) != sharing;
    let minute = now / 60;
    changed |= std::mem::replace(&mut feed.minute, minute) != minute && !feed.inbox.is_empty();
    let new_servers: Vec<String> = feed
        .inbox
        .servers()
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| !settings.servers.iter().any(|s| s.name.eq_ignore_ascii_case(name)))
        .collect();
    let again = std::mem::take(&mut feed.again);
    if changed {
        cx.refresh_windows();
    }
    if !new_servers.is_empty() {
        hub::edit(cx, |c| {
            c.edit_discord(|s| {
                for name in &new_servers {
                    s.remember_server(name);
                }
            })
        });
    }
    if again { refresh(cx) } else { schedule(cx) }
}

fn schedule(cx: &mut App) {
    let feed = cx.default_global::<Feed>();
    if feed.reading || feed.settings.is_none() {
        return;
    }
    let wait = if feed.visible.contains(&true) { SHOWING } else { WAITING };
    let timer = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(refresh);
    });
    cx.default_global::<Feed>().timer = Some(timer);
}

#[cfg(test)]
mod tests {
    use zuno_core::focus::{Quiet, set_quiet};

    use super::*;

    #[test]
    fn text_is_withheld_for_focus_and_screen_sharing() {
        let settings = DiscordSettings::default();
        let off = DiscordSettings { hide_in_focus: false, hide_while_sharing: false, ..settings.clone() };
        set_quiet(Quiet::default());
        assert!(!hidden(&settings, false));
        assert!(hidden(&settings, true));
        assert!(!hidden(&off, true));
        set_quiet(Quiet { focusing: true, hide_discord_previews: false });
        assert!(hidden(&settings, false));
        assert!(!hidden(&off, false));
        // Focus asking for it wins over the widget's own switch.
        set_quiet(Quiet { focusing: true, hide_discord_previews: true });
        assert!(hidden(&off, false));
        set_quiet(Quiet::default());
    }
}
