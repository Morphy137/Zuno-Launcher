//! The two configurable global shortcuts (Settings › General): registered at start, changed from
//! Settings or by an import. One the other shortcut already uses is a conflict, one Windows
//! refuses is unavailable, and either way the old one stays. Zuno actions keys add their own,
//! only while that widget is added; they never take a chord already in use.

use zuno_core::{config::Config, widgets::WidgetKind};
use zuno_shell::{
    Accelerator, ShellService,
    gpui::{App, BorrowAppContext as _},
};

use crate::{
    app::{Input, Inputs},
    state::Store,
};

/// Global hotkey ids.
pub const HOTKEY_MAIN: u32 = 1;
pub const HOTKEY_DOCK: u32 = 2;
/// Only held for the moment Windows is asked about a chord.
const HOTKEY_PROBE: u32 = 99;
/// Zuno actions keys, one id each from here.
const HOTKEY_KEYS: u32 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyKind {
    /// Opens the hub (`general.hotkey`).
    Main,
    /// Reveals the dock (`dock.hotkey`).
    Dock,
}

impl HotkeyKind {
    pub const ALL: [Self; 2] = [Self::Main, Self::Dock];

    pub fn saved(self, config: &Config) -> &str {
        match self {
            Self::Main => &config.general.hotkey,
            Self::Dock => &config.dock.hotkey,
        }
    }

    fn save(self, config: &mut Config, accelerator: String) {
        match self {
            Self::Main => config.general.hotkey = accelerator,
            Self::Dock => config.dock.hotkey = accelerator,
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Main => Self::Dock,
            Self::Dock => Self::Main,
        }
    }

    fn id(self) -> u32 {
        match self {
            Self::Main => HOTKEY_MAIN,
            Self::Dock => HOTKEY_DOCK,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HotkeyFailure {
    Conflict,
    Unavailable,
}

impl HotkeyFailure {
    pub fn message_key(self) -> &'static str {
        match self {
            Self::Conflict => "settings.hotkey.conflict",
            Self::Unavailable => "settings.hotkey.unavailable",
        }
    }
}

pub enum HotkeyCommand {
    /// While Settings records, no Zuno shortcut fires, so the current chords can be typed.
    Record(bool),
    Set(HotkeyKind, String),
    /// An import or a reset replaced the config.
    Reload,
}

/// The configured shortcuts registered with Windows (`None`: unparsable or taken by another app).
#[derive(Default)]
pub struct Hotkeys {
    active: [Option<Accelerator>; 2],
    /// Registered action keys: key id and chord, at [`HOTKEY_KEYS`] + index.
    keys: Vec<(String, Accelerator)>,
    recording: bool,
}

/// The action key shortcuts the config asks for, without clashes.
fn wanted_keys(config: &Config) -> Vec<(String, Accelerator)> {
    let Some(settings) = config
        .widget_active(WidgetKind::ZunoActions)
        .then(|| config.zuno_actions())
        .flatten()
        .filter(|_| cfg!(feature = "zuno-actions"))
    else {
        return Vec::new();
    };
    let mut taken: Vec<Accelerator> = HotkeyKind::ALL.iter().filter_map(|k| k.saved(config).parse().ok()).collect();
    let mut wanted = Vec::new();
    for key in settings.keys.iter().filter(|k| k.action.available()) {
        if let Some(accelerator) = key.hotkey.as_deref().and_then(|h| h.parse::<Accelerator>().ok())
            && !taken.contains(&accelerator)
        {
            taken.push(accelerator);
            wanted.push((key.id.clone(), accelerator));
        }
    }
    wanted
}

fn register(service: &ShellService, id: u32, accelerator: Accelerator) -> bool {
    service.register_hotkey(id, accelerator).inspect_err(|e| eprintln!("global hotkey {id}: {e}")).is_ok()
}

impl Hotkeys {
    /// Registers the saved shortcuts.
    pub fn start(service: &ShellService, cx: &App) -> Self {
        let mut hotkeys = Self::default();
        hotkeys.register_saved(service, cx);
        hotkeys
    }

    /// Runs a command; a `Set` returns its outcome for Settings.
    pub fn run(
        &mut self,
        command: HotkeyCommand,
        service: &ShellService,
        cx: &mut App,
    ) -> Option<(HotkeyKind, Result<(), HotkeyFailure>)> {
        match command {
            HotkeyCommand::Record(true) => {
                for kind in HotkeyKind::ALL {
                    service.unregister_hotkey(kind.id());
                }
                self.recording = true;
                self.unregister_keys(service);
            }
            HotkeyCommand::Record(false) => {
                for kind in HotkeyKind::ALL {
                    if let Some(accelerator) = self.active[kind as usize] {
                        register(service, kind.id(), accelerator);
                    }
                }
                self.recording = false;
                self.sync_keys(service, cx);
            }
            HotkeyCommand::Set(kind, value) => return Some((kind, self.set(kind, value, service, cx))),
            HotkeyCommand::Reload => {
                // Start clean: the new config may swap the two chords.
                for kind in HotkeyKind::ALL {
                    service.unregister_hotkey(kind.id());
                }
                self.unregister_keys(service);
                self.register_saved(service, cx);
                self.sync_keys(service, cx);
            }
        }
        None
    }

    fn unregister_keys(&mut self, service: &ShellService) {
        for (i, _) in std::mem::take(&mut self.keys).iter().enumerate() {
            service.unregister_hotkey(HOTKEY_KEYS + i as u32);
        }
    }

    /// Follows the config's action key shortcuts.
    pub fn sync_keys(&mut self, service: &ShellService, cx: &App) {
        if self.recording {
            return;
        }
        let wanted = wanted_keys(&Store::of(cx).config);
        if wanted == self.keys {
            return;
        }
        self.unregister_keys(service);
        for (i, (_, accelerator)) in wanted.iter().enumerate() {
            register(service, HOTKEY_KEYS + i as u32, *accelerator);
        }
        self.keys = wanted;
    }

    /// The action key behind a pressed hotkey.
    pub fn key(&self, id: u32) -> Option<String> {
        let index = id.checked_sub(HOTKEY_KEYS)?;
        self.keys.get(index as usize).map(|(key, _)| key.clone())
    }

    /// Whether Windows would give Zuno this chord.
    pub fn probe(&self, accelerator: &str, service: &ShellService) -> bool {
        let Ok(accelerator) = accelerator.parse::<Accelerator>() else { return false };
        let free = register(service, HOTKEY_PROBE, accelerator);
        if free {
            service.unregister_hotkey(HOTKEY_PROBE);
        }
        free
    }

    fn register_saved(&mut self, service: &ShellService, cx: &App) {
        let config = &Store::of(cx).config;
        self.active = HotkeyKind::ALL.map(|kind| {
            let accelerator = kind.saved(config).parse::<Accelerator>().ok()?;
            register(service, kind.id(), accelerator).then_some(accelerator)
        });
    }

    fn set(
        &mut self,
        kind: HotkeyKind,
        value: String,
        service: &ShellService,
        cx: &mut App,
    ) -> Result<(), HotkeyFailure> {
        let accelerator: Accelerator = value.parse().map_err(|_| HotkeyFailure::Unavailable)?;
        let config = &Store::of(cx).config;
        let by_key = wanted_keys(config).iter().any(|(_, a)| *a == accelerator);
        if by_key || kind.other().saved(config).parse() == Ok(accelerator) {
            return Err(HotkeyFailure::Conflict);
        }
        let slot = &mut self.active[kind as usize];
        if *slot == Some(accelerator) && kind.saved(config).parse() == Ok(accelerator) {
            return Ok(());
        }
        if !register(service, kind.id(), accelerator) {
            if let Some(previous) = *slot {
                register(service, kind.id(), previous);
            }
            return Err(HotkeyFailure::Unavailable);
        }
        *slot = Some(accelerator);
        let (_, changes) = cx.update_global(|store: &mut Store, _| store.edit(|c| kind.save(c, value)));
        cx.global::<Inputs>().send(Input::StoreEdited(changes));
        Ok(())
    }
}

#[cfg(all(test, feature = "zuno-actions"))]
mod tests {
    use super::*;

    #[test]
    fn action_hotkeys_unregister_when_widget_is_inactive() {
        let mut config = Config::default();
        config.set_widget_panel(WidgetKind::ZunoActions, true);
        config.edit_zuno_actions(|s| {
            if let Some(first) = s.keys.first_mut() {
                first.hotkey = Some("ctrl+alt+1".into());
            }
        });
        assert_eq!(wanted_keys(&config).len(), 1);
        // Turning off all surfaces drops global hotkeys while keeping saved keys intact.
        config.set_widget_panel(WidgetKind::ZunoActions, false);
        assert!(config.widget_entry(WidgetKind::ZunoActions));
        assert!(!config.widget_active(WidgetKind::ZunoActions));
        assert!(wanted_keys(&config).is_empty());
        // Re-enabling dock restores the hotkey without reconfiguring.
        config.set_widget_dock(WidgetKind::ZunoActions, true);
        assert_eq!(wanted_keys(&config).len(), 1);
    }
}
