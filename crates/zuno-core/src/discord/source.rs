//! Where notices come from. [`Source`] is the seam: the real one reads the Windows notification
//! list ([`WindowsNotifications`]); [`Sample`] feeds fixed messages for the layout and tests.
//!
//! `UserNotificationListener` works for an unpackaged `zuno.exe` (no package identity, so no
//! installer change): `GetNotificationsAsync` returns the toasts in the Action Center. Its
//! `NotificationChanged` event does need identity (it fails with "Element not found"), so the
//! feed asks again on a timer, only while the widget is placed.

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

/// Fixed messages (the ones of the design), for the layout and tests. Never talks to anything.
pub struct Sample {
    /// When it was made: the messages keep their times between reads.
    base: i64,
}

impl Default for Sample {
    fn default() -> Self {
        Self { base: unix_now() }
    }
}

impl Source for Sample {
    fn read(&mut self) -> Result<Vec<Notice>, SourceError> {
        let toasts: [(&str, &str, i64); 6] = [
            ("Lena", "are you pushing the build today?", 150),
            ("Lena", "I can test it tonight", 125),
            ("Marco (#dev, Zuno dev)", "@you the tooltip PR is ready", 160),
            ("Sofi", "", 200),
            ("Kai", "can you review my branch?", 260),
            ("Kai", "no rush", 240),
        ];
        Ok(toasts
            .iter()
            .enumerate()
            .filter_map(|(i, (title, body, ago))| parse(i as u32 + 1, self.base - ago, title, body))
            .collect())
    }
}

#[cfg(windows)]
pub use windows_source::WindowsNotifications;

#[cfg(windows)]
mod windows_source {
    use windows::{
        UI::Notifications::{
            KnownNotificationBindings,
            Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
            NotificationKinds,
        },
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    };

    use super::{Notice, Source, SourceError, is_discord, parse};

    /// Seconds between 1601-01-01 (Windows' epoch) and 1970-01-01.
    const EPOCH_GAP: i64 = 11_644_473_600;

    /// The toasts Windows shows for Discord, through `UserNotificationListener`.
    pub struct WindowsNotifications;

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
            let mut notices = Vec::new();
            for toast in toasts {
                let Ok(app) = toast.AppInfo().and_then(|a| a.AppUserModelId()) else { continue };
                if !is_discord(&app.to_string()) {
                    continue;
                }
                let Ok(visual) = toast.Notification().and_then(|n| n.Visual()) else { continue };
                let Ok(binding) = visual.GetBinding(&binding_name) else { continue };
                let Ok(elements) = binding.GetTextElements() else { continue };
                let texts: Vec<String> =
                    elements.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).collect();
                let Some((title, rest)) = texts.split_first() else { continue };
                let ticks = toast.CreationTime().map_or(0, |t| t.UniversalTime);
                let at = ticks / 10_000_000 - EPOCH_GAP;
                if let Some(notice) = parse(toast.Id().unwrap_or(0), at, title, &rest.join("\n")) {
                    notices.push(notice);
                }
            }
            Ok(notices)
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// Reads this PC's notification list; prints counts only, never message text.
    #[test]
    #[ignore = "reads the notifications of this PC"]
    fn the_windows_source_reads_discord_toasts() {
        let notices = WindowsNotifications.read().expect("notification access");
        let qa = notices.iter().find(|n| n.who == "Zuno QA");
        println!("discord notices: {}; test toast: {:?}", notices.len(), qa.map(|n| (&n.place, n.mention, &n.text)));
    }
}
