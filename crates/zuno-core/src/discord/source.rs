//! Where notices come from. [`Source`] is the seam: the real one reads the Windows notification
//! list ([`WindowsNotifications`]); [`Sample`] feeds fixed messages for the layout and tests.
//!
//! `UserNotificationListener` works for an unpackaged `zuno.exe` (no package identity, so no
//! installer change): `GetNotificationsAsync` returns the toasts in the Action Center. Its
//! `NotificationChanged` event does need identity (it fails with "Element not found"), so the
//! feed asks again on a timer, only while the widget is placed.

use std::path::PathBuf;

use super::{Notice, parse};

#[derive(Debug, PartialEq, Eq)]
pub enum SourceError {
    /// Windows refused notification access.
    Denied,
    /// Anything else (the text is for the log).
    Failed(String),
}

pub trait Source: Send {
    /// The Discord notices Windows holds right now.
    fn read(&mut self) -> Result<Vec<Notice>, SourceError>;
}

/// Seconds since 1970.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Whether a toast's app user model id is a Discord client (stable, PTB, Canary or the Store build).
pub fn is_discord(aumid: &str) -> bool {
    aumid.to_lowercase().contains("discord")
}

/// Fixed messages (the ones of the design), for the layout and tests, plus the lines of an
/// optional script file (`title<TAB>text`), so messages can arrive while it runs. A first line `only`
/// leaves the fixed ones out and `denied` answers as Windows without access. Never talks to
/// anything.
pub struct Sample {
    /// When it was made: the messages keep their times between reads.
    base: i64,
    script: Option<PathBuf>,
    /// When each line of the script was first read.
    arrived: Vec<i64>,
}

impl Sample {
    pub fn new(script: Option<PathBuf>) -> Self {
        Self { base: unix_now(), script, arrived: Vec::new() }
    }

    fn scripted(&mut self, text: &str) -> Vec<Notice> {
        let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        self.arrived.resize(lines.len().max(self.arrived.len()), unix_now());
        let notice = |(i, line): (usize, &&str)| {
            let (title, body) = line.split_once('\t').unwrap_or((line, ""));
            parse(1000 + i as u32, self.arrived[i], title, body)
        };
        lines.iter().enumerate().filter_map(notice).collect()
    }
}

impl Source for Sample {
    fn read(&mut self) -> Result<Vec<Notice>, SourceError> {
        let text = self.script.as_ref().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        let text = match text.trim_start().split_once('\n').map_or(text.trim(), |(first, _)| first.trim()) {
            "denied" => return Err(SourceError::Denied),
            "only" => return Ok(self.scripted(text.trim_start().trim_start_matches("only"))),
            _ => text.as_str(),
        };
        let toasts: [(&str, &str, i64); 6] = [
            ("Lena", "are you pushing the build today?", 150),
            ("Lena", "I can test it tonight", 125),
            ("Marco (#dev, Zuno dev)", "@you the tooltip PR is ready", 160),
            ("Sofi", "", 200),
            ("Kai", "can you review my branch?", 260),
            ("Kai", "no rush", 240),
        ];
        let mut notices: Vec<Notice> = toasts
            .iter()
            .enumerate()
            .filter_map(|(i, (title, body, ago))| parse(i as u32 + 1, self.base - ago, title, body))
            .collect();
        notices.extend(self.scripted(text));
        Ok(notices)
    }
}

#[cfg(windows)]
pub use windows_source::WindowsNotifications;

#[cfg(windows)]
mod windows_source {
    use std::collections::HashMap;

    use windows::{
        UI::Notifications::{
            KnownNotificationBindings,
            Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
            NotificationKinds, UserNotification,
        },
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        core::HSTRING,
    };

    use super::{Notice, Source, SourceError, is_discord, parse};

    /// Seconds between 1601-01-01 (Windows' epoch) and 1970-01-01.
    const EPOCH_GAP: i64 = 11_644_473_600;

    /// The toasts Windows shows for Discord, through `UserNotificationListener`.
    #[derive(Default)]
    pub struct WindowsNotifications {
        /// What each listed toast turned out to be (`None`: not a message of Discord). Asking which
        /// app a toast is from takes several ms, so each is looked at once.
        known: HashMap<(u32, i64), Option<Notice>>,
    }

    fn failed(e: windows::core::Error) -> SourceError {
        SourceError::Failed(format!("{:#x}: {}", e.code().0, e.message()))
    }

    impl Source for WindowsNotifications {
        fn read(&mut self) -> Result<Vec<Notice>, SourceError> {
            // The worker thread joins the multithreaded apartment so `.get()` can block on it.
            let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
            let listener = UserNotificationListener::Current().map_err(failed)?;
            let mut status = listener.GetAccessStatus().map_err(failed)?;
            if status != UserNotificationListenerAccessStatus::Allowed {
                status = listener.RequestAccessAsync().map_err(failed)?.join().map_err(failed)?;
            }
            if status != UserNotificationListenerAccessStatus::Allowed {
                return Err(SourceError::Denied);
            }
            let toasts =
                listener.GetNotificationsAsync(NotificationKinds::Toast).map_err(failed)?.join().map_err(failed)?;
            let binding_name = KnownNotificationBindings::ToastGeneric().map_err(failed)?;
            let mut seen = HashMap::new();
            let mut notices = Vec::new();
            for toast in toasts {
                let (Ok(id), Ok(time)) = (toast.Id(), toast.CreationTime()) else { continue };
                let at = time.UniversalTime / 10_000_000 - EPOCH_GAP;
                let notice = match self.known.remove(&(id, at)) {
                    Some(notice) => notice,
                    None => match look(&toast, id, at, &binding_name) {
                        Ok(notice) => notice,
                        // Looked at again in the next read.
                        Err(_) => continue,
                    },
                };
                notices.extend(notice.clone());
                seen.insert((id, at), notice);
            }
            self.known = seen;
            Ok(notices)
        }
    }

    /// The message of a toast, or `None` when it is not one of Discord's.
    fn look(toast: &UserNotification, id: u32, at: i64, binding: &HSTRING) -> windows::core::Result<Option<Notice>> {
        if !is_discord(&toast.AppInfo()?.AppUserModelId()?.to_string()) {
            return Ok(None);
        }
        let elements = toast.Notification()?.Visual()?.GetBinding(binding)?.GetTextElements()?;
        let texts: Vec<String> = elements.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).collect();
        Ok(texts.split_first().and_then(|(title, rest)| parse(id, at, title, &rest.join("\n"))))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Reads this PC's notification list; prints counts only, never message text.
    #[test]
    #[ignore = "reads the notifications of this PC"]
    fn the_windows_source_reads_discord_toasts() {
        let notices = WindowsNotifications::default().read().expect("notification access");
        let qa = notices.iter().find(|n| n.who == "Zuno QA");
        println!("discord notices: {}; test toast: {:?}", notices.len(), qa.map(|n| (&n.place, n.mention, &n.text)));
    }

    /// Times each part of a read without looking at any text.
    #[test]
    #[ignore = "reads the notification list of this PC"]
    fn the_cost_of_a_read() {
        use std::time::Instant;
        use windows::{
            UI::Notifications::{
                Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
                NotificationKinds,
            },
            Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
        };
        let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
        let mut source = WindowsNotifications::default();
        let listener = UserNotificationListener::Current().unwrap();
        if listener.GetAccessStatus().unwrap() != UserNotificationListenerAccessStatus::Allowed {
            return println!("no notification access: nothing measured");
        }
        for _ in 0..8 {
            let start = Instant::now();
            let toasts = listener.GetNotificationsAsync(NotificationKinds::Toast).unwrap().join().unwrap();
            let listed = start.elapsed();
            let (mut all, mut discord) = (0, 0);
            for toast in toasts {
                all += 1;
                let id = toast.AppInfo().and_then(|a| a.AppUserModelId()).map(|a| a.to_string());
                discord += usize::from(id.is_ok_and(|id| is_discord(&id)));
            }
            println!("list {listed:?}, apps {:?}, {all} toasts, {discord} of Discord", start.elapsed() - listed);
            // A whole read looks at the text of Discord's toasts: only while there are none.
            if discord == 0 {
                let start = Instant::now();
                let _ = source.read();
                println!("whole read {:?}", start.elapsed());
            }
        }
    }
}
