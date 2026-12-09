//! The two configurable global shortcuts (Settings › General), validated as the Tauri app does:
//! one the other shortcut already uses is a conflict, one Windows refuses is unavailable, and
//! either way the old one stays.
//!
//! Side by side with the Tauri app, which owns the configured shortcuts, this build answers to its
//! own preview chords and only registers a configured one after it is changed here. Phase 8
//! registers them at start.

use zuno_core::config::Config;
use zuno_shell::{Accelerator, ShellService, gpui::{App, BorrowAppContext as _}};

use crate::{
    app::{HOTKEY_DOCK, HOTKEY_HUB, Input, Inputs, SIDE_BY_SIDE_DOCK_HOTKEY, SIDE_BY_SIDE_HUB_HOTKEY},
    state::Store,
};

pub const CONFIG_MAIN: u32 = 3;
pub const CONFIG_DOCK: u32 = 4;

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
            Self::Main => CONFIG_MAIN,
            Self::Dock => CONFIG_DOCK,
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
    /// An import or a reset replaced the config; `before` holds the shortcuts it had.
    Reload { before: [String; 2] },
}

/// The configured shortcuts this build registered.
#[derive(Default)]
pub struct Hotkeys {
    active: [Option<Accelerator>; 2],
}

fn preview() -> impl Iterator<Item = (u32, Accelerator)> {
    [(HOTKEY_DOCK, SIDE_BY_SIDE_DOCK_HOTKEY), (HOTKEY_HUB, SIDE_BY_SIDE_HUB_HOTKEY)]
        .into_iter()
        .filter_map(|(id, chord)| Some((id, chord.parse().ok()?)))
}

fn register(service: &ShellService, id: u32, accelerator: Accelerator) -> bool {
    service.register_hotkey(id, accelerator).inspect_err(|e| eprintln!("global hotkey {id}: {e}")).is_ok()
}

impl Hotkeys {
    /// Runs a command; a `Set` returns its outcome for Settings.
    pub fn run(
        &mut self,
        command: HotkeyCommand,
        service: &ShellService,
        cx: &mut App,
    ) -> Option<(HotkeyKind, Result<(), HotkeyFailure>)> {
        match command {
            HotkeyCommand::Record(true) => {
                for id in [HOTKEY_DOCK, HOTKEY_HUB, CONFIG_MAIN, CONFIG_DOCK] {
                    service.unregister_hotkey(id);
                }
            }
            HotkeyCommand::Record(false) => {
                for (id, accelerator) in preview() {
                    register(service, id, accelerator);
                }
                for kind in HotkeyKind::ALL {
                    if let Some(accelerator) = self.active[kind as usize] {
                        register(service, kind.id(), accelerator);
                    }
                }
            }
            HotkeyCommand::Set(kind, value) => return Some((kind, self.set(kind, value, service, cx))),
            HotkeyCommand::Reload { before } => self.reload(&before, service, cx),
        }
        None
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
        let taken = kind.other().saved(config).parse() == Ok(accelerator)
            || preview().any(|(_, chord)| chord == accelerator);
        if taken {
            return Err(HotkeyFailure::Conflict);
        }
        let slot = &mut self.active[kind as usize];
        // The saved chord, never registered here: the Tauri app has it, so nothing changes.
        if slot.is_none() && kind.saved(config).parse() == Ok(accelerator) {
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

    fn reload(&mut self, before: &[String; 2], service: &ShellService, cx: &mut App) {
        // Start clean: the new config may swap the two chords.
        let was_active = std::mem::take(&mut self.active).map(|slot| slot.is_some());
        for kind in HotkeyKind::ALL {
            service.unregister_hotkey(kind.id());
        }
        let config = &Store::of(cx).config;
        for kind in HotkeyKind::ALL {
            let saved = kind.saved(config);
            if !was_active[kind as usize] && saved == before[kind as usize] {
                continue;
            }
            if let Ok(accelerator) = saved.parse::<Accelerator>()
                && register(service, kind.id(), accelerator)
            {
                self.active[kind as usize] = Some(accelerator);
            }
        }
    }
}
