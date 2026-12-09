//! The two configurable global shortcuts (Settings › General): registered at start, changed from
//! Settings or by an import. One the other shortcut already uses is a conflict, one Windows
//! refuses is unavailable, and either way the old one stays.

use zuno_core::config::Config;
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
            }
            HotkeyCommand::Record(false) => {
                for kind in HotkeyKind::ALL {
                    if let Some(accelerator) = self.active[kind as usize] {
                        register(service, kind.id(), accelerator);
                    }
                }
            }
            HotkeyCommand::Set(kind, value) => return Some((kind, self.set(kind, value, service, cx))),
            HotkeyCommand::Reload => {
                // Start clean: the new config may swap the two chords.
                for kind in HotkeyKind::ALL {
                    service.unregister_hotkey(kind.id());
                }
                self.register_saved(service, cx);
            }
        }
        None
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
        if kind.other().saved(config).parse() == Ok(accelerator) {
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
