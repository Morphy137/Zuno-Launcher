//! Versioned configuration schema. Every struct defaults field by field, so a file written by an
//! older build (or edited by hand) loads with the missing values filled in.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    i18n::LanguagePref,
    widgets::{self, Widget},
};

/// Bump when a change needs a migration step in [`super::migrate`].
pub const CURRENT_VERSION: u32 = 7;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub version: u32,
    pub general: General,
    pub dock: DockConfig,
    pub appearance: Appearance,
    pub hub: HubConfig,
    /// The Pinned grid of the main window, in display order: items and sets mixed.
    pub pinned: Vec<Pinned>,
    pub sets: Vec<Set>,
    /// Widgets panel, in display order, each with its settings (v7).
    #[serde(deserialize_with = "widgets::lenient")]
    pub widgets: Vec<Widget>,
    /// Catalog app ids hidden from All apps and search (v7).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden_apps: Vec<String>,
    /// Local bookkeeping (last export); never part of an exported file.
    pub backup: BackupInfo,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            general: General::default(),
            dock: DockConfig::default(),
            appearance: Appearance::default(),
            hub: HubConfig::default(),
            pinned: Vec::new(),
            sets: Vec::new(),
            widgets: widgets::defaults(),
            hidden_apps: Vec::new(),
            backup: BackupInfo::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct General {
    pub language: LanguagePref,
    pub start_with_windows: bool,
    /// Accelerator in `tauri-plugin-global-shortcut` syntax, e.g. `ctrl+alt+z`.
    pub hotkey: String,
}

impl Default for General {
    fn default() -> Self {
        Self { language: LanguagePref::System, start_with_windows: false, hotkey: "ctrl+alt+z".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DockConfig {
    pub auto_hide: bool,
    pub hide_on_fullscreen: bool,
    /// The dock's own global hotkey (the main window has `general.hotkey`).
    pub hotkey: String,
    /// What stays on screen while the dock is collapsed.
    pub hidden_style: HiddenStyle,
    /// Reveal the dock when the pointer reaches the screen edge (the hotkey always works).
    pub edge_reveal: bool,
    /// Set ids shown as dock sections, in order. `None` shows every set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<String>>,
    /// Section shown when the dock opens (a set id).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_section: Option<String>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            auto_hide: true,
            hide_on_fullscreen: true,
            hotkey: "ctrl+alt+d".into(),
            hidden_style: HiddenStyle::default(),
            edge_reveal: true,
            sections: None,
            active_section: None,
        }
    }
}

/// Collapsed dock look (v6 H1–H3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HiddenStyle {
    /// 56 × 8 px notch in the dock material.
    #[default]
    MicroNotch,
    /// 44 × 3 px line, like a phone home indicator.
    Hairline,
    /// Nothing drawn; only the edge hot zone remains.
    Invisible,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BackupInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_export: Option<ExportRecord>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRecord {
    /// Unix seconds.
    pub at: u64,
    /// File name only (no folder), as shown in Settings.
    pub file: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Appearance {
    pub theme: String,
    /// Interface size in percent (one of [`UI_SCALES`]), on top of the Windows display scaling.
    pub ui_scale: u32,
}

/// Interface sizes offered in Settings › Personalization.
pub const UI_SCALES: [u32; 5] = [50, 75, 100, 125, 150];

impl Appearance {
    /// Page zoom factor of every Zuno surface; an unknown stored value means 100 %.
    pub fn zoom(&self) -> f64 {
        if UI_SCALES.contains(&self.ui_scale) { f64::from(self.ui_scale) / 100.0 } else { 1.0 }
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self { theme: crate::theme::DEFAULT_THEME_ID.into(), ui_scale: 100 }
    }
}

/// Main-window layout preferences: which sections show, which are collapsed, widgets panel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HubConfig {
    pub pinned: SectionPrefs,
    pub recent: SectionPrefs,
    pub running_sets: SectionPrefs,
    pub all_apps: SectionPrefs,
    /// `collapsed` is the icon-rail state of the widgets panel.
    pub widgets: SectionPrefs,
}

/// Window widths of the three widgets states (v6 V1, V4 and V3 frames).
const WIDTH_WIDGETS_PANEL: f64 = 860.0;
const WIDTH_WIDGETS_RAIL: f64 = 660.0;
const WIDTH_NO_WIDGETS: f64 = 580.0;

impl HubConfig {
    /// Logical width of the main window for the current widgets state.
    pub fn window_width(&self) -> f64 {
        match (self.widgets.visible, self.widgets.collapsed) {
            (false, _) => WIDTH_NO_WIDGETS,
            (true, true) => WIDTH_WIDGETS_RAIL,
            (true, false) => WIDTH_WIDGETS_PANEL,
        }
    }
}

impl Default for HubConfig {
    fn default() -> Self {
        let open = SectionPrefs::default();
        Self {
            pinned: open,
            recent: SectionPrefs { collapsed: true, ..open },
            running_sets: SectionPrefs { visible: false, ..open },
            all_apps: SectionPrefs { visible: false, ..open },
            widgets: open,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SectionPrefs {
    pub visible: bool,
    pub collapsed: bool,
}

impl Default for SectionPrefs {
    fn default() -> Self {
        Self { visible: true, collapsed: false }
    }
}

/// One tile of the Pinned grid: a launchable item, or a set shown as a folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Pinned {
    Item(Item),
    #[serde(rename_all = "camelCase")]
    Set {
        set_id: String,
    },
}

impl Pinned {
    /// Stable key of a tile in the Pinned grid: the item id, or `set:<id>` for a set.
    pub fn key(&self) -> String {
        match self {
            Pinned::Item(item) => item.id.clone(),
            Pinned::Set { set_id } => format!("set:{set_id}"),
        }
    }
}

/// A launchable entry: pinned in the hub or part of a set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub name: String,
    pub target: Target,
}

/// What an item launches. File system paths are stored expanded in the local config and
/// contracted to environment variables on export (see [`super::portable`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Target {
    /// Packaged app, identified by its AUMID (stable across PCs and install paths).
    StoreApp {
        aumid: String,
    },
    /// Classic app: `AppsFolder` parsing name or executable path, plus optional arguments.
    #[serde(rename_all = "camelCase")]
    Win32App {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        args: Option<String>,
    },
    Folder {
        path: String,
    },
    Script {
        path: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Set {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub items: Vec<Item>,
    /// Saved window position per item id ("Save current layout"). Items without one launch
    /// wherever the app opens.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layout: BTreeMap<String, WindowLayout>,
}

/// Where a set item's window goes (S1): its visible frame (DWM extended frame bounds) relative
/// to the work area of `monitor`, in physical pixels at the monitor's `dpi` when it was saved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLayout {
    /// Stable monitor id: the `QueryDisplayConfig` target device path. A missing monitor falls
    /// back to the primary one.
    pub monitor: String,
    pub dpi: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Maximized on `monitor`; the rect is then the restore position.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maximized: bool,
}

impl Config {
    /// Every file system path in the config, for path rewriting on export/import.
    pub(crate) fn paths_mut(&mut self) -> impl Iterator<Item = &mut String> {
        let pinned = self.pinned.iter_mut().filter_map(|p| match p {
            Pinned::Item(item) => Some(item),
            Pinned::Set { .. } => None,
        });
        pinned.chain(self.sets.iter_mut().flat_map(|s| s.items.iter_mut())).filter_map(|item| match &mut item.target {
            Target::StoreApp { .. } => None,
            Target::Win32App { path, .. } | Target::Folder { path } | Target::Script { path } => Some(path),
        })
    }
}
