//! Whether Windows lets a window be translucent right now, and the news when that changes.

use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicU8, Ordering},
};

use windows::{
    Foundation::{EventHandler, TypedEventHandler},
    System::Power::{EnergySaverStatus, PowerManager},
    UI::ViewManagement::UISettings,
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::System::SystemInformation::OSVERSIONINFOW,
};

/// Why a translucent material may show as the theme's solid look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Effects {
    /// Materials show.
    On,
    /// "Transparency effects" is off in Windows.
    Off,
    /// The battery (energy) saver is on.
    Saver,
    /// Windows 10 and older cannot compose the materials.
    Unsupported,
}

impl Effects {
    const ALL: [Self; 4] = [Self::On, Self::Off, Self::Saver, Self::Unsupported];
}

/// First Windows 11 build.
const WINDOWS_11: u32 = 22000;

static CURRENT: AtomicU8 = AtomicU8::new(Effects::On as u8);
static WATCHERS: Mutex<Vec<async_channel::Sender<()>>> = Mutex::new(Vec::new());
/// Keeps the settings object alive: its event stops with it.
static SETTINGS: OnceLock<Option<UISettings>> = OnceLock::new();

fn build() -> u32 {
    let mut version = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    if unsafe { RtlGetVersion(&mut version) }.is_ok() { version.dwBuildNumber } else { 0 }
}

fn read() -> Effects {
    #[cfg(debug_assertions)]
    match std::env::var("ZUNO_TRANSPARENCY").as_deref() {
        Ok("off") => return Effects::Off,
        Ok("saver") => return Effects::Saver,
        Ok("unsupported") => return Effects::Unsupported,
        _ => {}
    }
    if build() < WINDOWS_11 {
        return Effects::Unsupported;
    }
    let settings = SETTINGS.get().and_then(Option::as_ref);
    if settings.is_some_and(|s| s.AdvancedEffectsEnabled().is_ok_and(|on| !on)) {
        Effects::Off
    } else if PowerManager::EnergySaverStatus().is_ok_and(|s| s == EnergySaverStatus::On) {
        Effects::Saver
    } else {
        Effects::On
    }
}

fn refresh() {
    let now = read() as u8;
    if CURRENT.swap(now, Ordering::Relaxed) != now {
        let mut watchers = WATCHERS.lock().unwrap_or_else(|e| e.into_inner());
        // A full channel already has news waiting.
        watchers.retain(|w| !w.is_closed());
        for watcher in watchers.iter() {
            let _ = watcher.try_send(());
        }
    }
}

fn start() {
    SETTINGS.get_or_init(|| {
        // Both events arrive on a thread of the system's pool; nothing polls.
        let settings = UISettings::new().ok()?;
        let _ = settings.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(|_, _| {
            refresh();
            Ok(())
        }));
        let _ = PowerManager::EnergySaverStatusChanged(&EventHandler::new(|_, _| {
            refresh();
            Ok(())
        }));
        Some(settings)
    });
}

/// What Windows allows now.
pub fn effects() -> Effects {
    if SETTINGS.get().is_none() {
        start();
        refresh();
    }
    Effects::ALL[usize::from(CURRENT.load(Ordering::Relaxed)) % Effects::ALL.len()]
}

/// Receives a message every time [`effects`] changes.
pub fn effects_changed() -> async_channel::Receiver<()> {
    let (tx, rx) = async_channel::bounded(1);
    WATCHERS.lock().unwrap_or_else(|e| e.into_inner()).push(tx);
    rx
}
