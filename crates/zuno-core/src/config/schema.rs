//! Versioned configuration schema. Every struct defaults field by field, so a file written by an
//! older build (or edited by hand) loads with the missing values filled in.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _, ser::Error as _};

use super::lenient::{self, Unparsed};
use crate::{
    i18n::LanguagePref,
    widgets::{self, DesktopWidget, Widget, WidgetKind, WidgetSurfaces, zuno_actions::Action},
};

/// Bump when a change needs a migration step in [`super::migrate`].
pub const CURRENT_VERSION: u32 = 12;

/// Reading is tolerant (see [`lenient`]): a section or list entry this build cannot use never makes
/// the file unreadable. The entries it leaves out stay in [`Config::unparsed`] and are written back
/// as they were.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", remote = "Self")]
pub struct Config {
    pub version: u32,
    #[serde(deserialize_with = "lenient::tolerant")]
    pub general: General,
    #[serde(deserialize_with = "lenient::tolerant")]
    pub dock: DockConfig,
    #[serde(deserialize_with = "lenient::tolerant")]
    pub appearance: Appearance,
    #[serde(deserialize_with = "lenient::tolerant")]
    pub hub: HubConfig,
    /// The Pinned grid of the main window, in display order: items and sets mixed.
    #[serde(deserialize_with = "lenient::strict_list")]
    pub pinned: Vec<Pinned>,
    #[serde(deserialize_with = "lenient::strict_list")]
    pub sets: Vec<Set>,
    /// Widgets panel, in display order, each with its settings (v7).
    #[serde(deserialize_with = "widgets::lenient")]
    pub widgets: Vec<Widget>,
    /// Portable surface toggles (`panel`, `dock`) per configured widget (v10). Omitted kinds
    /// present in `widgets` default to both enabled.
    #[serde(default, deserialize_with = "widgets::surfaces_lenient", skip_serializing_if = "BTreeMap::is_empty")]
    pub widget_surfaces: BTreeMap<WidgetKind, WidgetSurfaces>,
    /// Widgets moved out of the panel onto the desktop, with their place (additive, no version
    /// bump: a build without desktop widgets ignores it and shows them in the panel). Local to
    /// this PC; never exported.
    #[serde(deserialize_with = "widgets::desktop::lenient", skip_serializing_if = "Vec::is_empty")]
    pub desktop_widgets: Vec<DesktopWidget>,
    /// Catalog app ids hidden from All apps and search (v7).
    #[serde(deserialize_with = "lenient::tolerant", skip_serializing_if = "Vec::is_empty")]
    pub hidden_apps: Vec<String>,
    /// Local bookkeeping (last export); never part of an exported file.
    #[serde(deserialize_with = "lenient::tolerant")]
    pub backup: BackupInfo,
    /// Where the user left the main window (v8). Local to this PC; never exported.
    #[serde(deserialize_with = "lenient::tolerant", skip_serializing_if = "Option::is_none")]
    pub main_window: Option<MainWindow>,
    /// List entries this build could not read, kept raw and written back on save.
    #[serde(skip)]
    pub unparsed: Unparsed,
}

impl Serialize for Config {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.unparsed.is_empty() {
            return Self::serialize(self, serializer);
        }
        struct Typed<'a>(&'a Config);
        impl Serialize for Typed<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                Config::serialize(self.0, serializer)
            }
        }
        let mut value = serde_json::to_value(Typed(self)).map_err(S::Error::custom)?;
        self.unparsed.merge_into(&mut value);
        value.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Config {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        let mut config = Self::deserialize(&value).map_err(D::Error::custom)?;
        config.unparsed = Unparsed::collect(&value);
        Ok(config)
    }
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
            widget_surfaces: BTreeMap::new(),
            desktop_widgets: Vec::new(),
            hidden_apps: Vec::new(),
            backup: BackupInfo::default(),
            main_window: None,
            unparsed: Unparsed::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct General {
    pub language: LanguagePref,
    pub start_with_windows: bool,
    /// Accelerator such as `ctrl+alt+z` (`zuno_shell::Accelerator` syntax).
    pub hotkey: String,
    /// Look for a new Zuno when it starts, and install it.
    pub auto_update: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: LanguagePref::System,
            start_with_windows: false,
            hotkey: "ctrl+alt+z".into(),
            auto_update: true,
        }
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_color: Option<String>,
    /// Reveal the dock when the pointer reaches the screen edge (the hotkey always works).
    pub edge_reveal: bool,
    /// How a hovered dock control shows its label (v12).
    pub tooltip_style: TooltipStyle,
    /// How hovering or clicking a dock widget well opens its preview.
    #[serde(default)]
    pub preview_mode: PreviewMode,
    /// Resting on an app opens a card with its windows and quick actions (v12 T5).
    pub rich_card: bool,
    /// Set ids shown as dock sections, in order. `None` shows every set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sections: Option<Vec<String>>,
    /// Section shown when the dock opens (a set id).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_section: Option<String>,
    /// Left-to-right order of widget wells in the dock, independent of the hub panel order.
    #[serde(default, deserialize_with = "crate::widgets::kind_list_lenient", skip_serializing_if = "Vec::is_empty")]
    pub widget_order: Vec<WidgetKind>,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self {
            auto_hide: true,
            hide_on_fullscreen: true,
            hotkey: "ctrl+alt+d".into(),
            hidden_style: HiddenStyle::default(),
            hidden_color: None,
            edge_reveal: true,
            tooltip_style: TooltipStyle::default(),
            preview_mode: PreviewMode::default(),
            rich_card: false,
            sections: None,
            active_section: None,
            widget_order: Vec::new(),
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
    /// A circular marker.
    Orb,
    /// A wide, rounded marker.
    Beacon,
    /// Nothing drawn; only the edge hot zone remains.
    Invisible,
}

/// Dock hover label (v12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TooltipStyle {
    /// T1: the slab flows down from the hovered control into a short tab with the name.
    #[default]
    Drip,
    /// T3: a small glass capsule under the control.
    Capsule,
    /// T4: an app's name inside the dock, under its icon; other controls use the capsule.
    Inline,
}

/// How a dock widget well opens its preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewMode {
    /// Short cold hover-intent delay (120 ms).
    Fast,
    /// Standard cold hover-intent delay (400 ms).
    #[default]
    Normal,
    /// Click the well to toggle its preview; hovering never opens it.
    Click,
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
    /// A built-in theme id, `adaptive`, or a user theme id (`user-…`).
    pub theme: String,
    /// Interface size in percent (one of [`UI_SCALES`]), on top of the Windows display scaling.
    pub ui_scale: u32,
    pub dock_scale: u32,
    pub widget_scale: u32,
    /// Accent color `#RRGGBB`; `None` keeps the theme's accent (v9).
    #[serde(deserialize_with = "lenient")]
    pub accent: Option<String>,
    /// Window backdrop; `Theme` keeps the theme's own (v9).
    #[serde(deserialize_with = "lenient")]
    pub material: MaterialPref,
    /// Panels and cards: 0 (opaque) to 100 (most see-through); `None` keeps the theme's (v9).
    #[serde(deserialize_with = "lenient")]
    pub transparency: Option<u8>,
    /// The window material moves slowly by itself (additive, no version bump).
    #[serde(deserialize_with = "lenient_true")]
    pub background_motion: bool,
    #[serde(deserialize_with = "lenient")]
    pub corners: Corners,
    #[serde(deserialize_with = "lenient")]
    pub dock_shape: DockShape,
    #[serde(deserialize_with = "lenient")]
    pub tile_size: TileSize,
    /// App names under the hub tiles.
    #[serde(deserialize_with = "lenient_true")]
    pub labels: bool,
    #[serde(deserialize_with = "lenient")]
    pub density: Density,
    #[serde(deserialize_with = "lenient")]
    pub icons: IconStyle,
    #[serde(deserialize_with = "lenient")]
    pub motion: MotionPref,
    /// Optional image behind the hub interface, independent of the active theme.
    #[serde(deserialize_with = "lenient_decoration", skip_serializing_if = "Option::is_none")]
    pub decoration: Option<Decoration>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Decoration {
    pub path: String,
    /// Position as a percentage of the image box's available travel.
    pub x: u8,
    pub y: u8,
    /// Image box size relative to the shorter side of the viewport.
    pub size: u8,
    pub opacity: u8,
}

impl Default for Decoration {
    fn default() -> Self {
        Self { path: String::new(), x: 16, y: 82, size: 35, opacity: 24 }
    }
}

impl Decoration {
    /// The drive-qualified local file to read, after portable paths have been expanded.
    pub fn local_path(&self) -> Option<&std::path::Path> {
        use std::path::{Component, Path, Prefix};
        let path = Path::new(&self.path);
        let drive = matches!(path.components().next(), Some(Component::Prefix(p))
            if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)));
        (drive && path.is_absolute()).then_some(path)
    }
}

fn lenient_decoration<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Decoration>, D::Error> {
    Ok(lenient::repair(&serde_json::Value::deserialize(deserializer)?, &[]))
}

/// An unusable value (unknown option, wrong type) falls back to the default instead of making the
/// whole file unreadable.
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn lenient_true<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(deserializer)?.as_bool().unwrap_or(true))
}

/// Interface sizes offered in Settings › Personalization.
pub const UI_SCALES: [u32; 5] = [50, 75, 100, 125, 150];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MaterialPref {
    #[default]
    Theme,
    Mica,
    MicaAlt,
    Acrylic,
    LiquidGlass,
    Aurora,
    Solid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Corners {
    Sharp,
    #[default]
    Default,
    Rounded,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockShape {
    /// E1: compact concave shoulders (10 px) and 10 px bottom corners.
    #[default]
    TightNotch,
    /// E5: detached floating pill (6 px below screen edge, 16 px corners, no shoulders).
    FloatingIsland,
    /// E6: flush 90° vertical drop from the top edge (0 px shoulders, 16 px bottom corners).
    FlushTab,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TileSize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
}

/// The bundled UI icon style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IconStyle {
    #[default]
    #[serde(alias = "highlight", alias = "color", alias = "mono")]
    Phosphor,
    Tabler,
}

/// `System` follows the Windows "Animation effects" setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MotionPref {
    #[default]
    System,
    Full,
    Reduced,
    Off,
}

impl Appearance {
    /// Page zoom factor of every Zuno surface; an unknown stored value means 100 %.
    pub fn zoom(&self) -> f64 {
        if UI_SCALES.contains(&self.ui_scale) { f64::from(self.ui_scale) / 100.0 } else { 1.0 }
    }

    /// Back to the default look, keeping the theme and the interface size.
    pub fn reset_personalization(&mut self) {
        *self = Self {
            theme: std::mem::take(&mut self.theme),
            ui_scale: self.ui_scale,
            dock_scale: self.dock_scale,
            widget_scale: self.widget_scale,
            ..Self::default()
        };
    }

    /// Drops values a hand-edited or imported file could carry but Zuno cannot use.
    pub fn sanitize(&mut self) {
        if self.accent.as_deref().is_some_and(|a| crate::personalize::parse_rgb(a).is_none()) {
            self.accent = None;
        }
        self.transparency = self.transparency.map(|t| t.min(100));
        if let Some(d) = self.decoration.as_mut() {
            d.x = d.x.min(100);
            d.y = d.y.min(100);
            d.size = d.size.clamp(10, 70);
            d.opacity = d.opacity.clamp(5, 60);
            if d.path.trim().is_empty() {
                self.decoration = None;
            }
        }
    }
}

/// Personalization options that changed in Settings, by their config key (`accent: null` goes back
/// to the theme's accent). The theme and the interface size have their own commands.
#[derive(Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct AppearancePatch(serde_json::Map<String, serde_json::Value>);

impl AppearancePatch {
    const KEYS: [&'static str; 12] = [
        "accent",
        "material",
        "transparency",
        "backgroundMotion",
        "corners",
        "dockShape",
        "tileSize",
        "labels",
        "density",
        "icons",
        "motion",
        "decoration",
    ];

    /// `appearance` with the patch applied; unknown keys and unusable accents are refused.
    pub fn apply(&self, appearance: &Appearance) -> Result<Appearance, String> {
        if let Some(key) = self.0.keys().find(|k| !Self::KEYS.contains(&k.as_str())) {
            return Err(format!("unknown option {key}"));
        }
        if let Some(accent) = self.0.get("accent").and_then(|a| a.as_str())
            && crate::personalize::parse_rgb(accent).is_none()
        {
            return Err(format!("invalid accent {accent}"));
        }
        let mut value = serde_json::to_value(appearance).map_err(|e| e.to_string())?;
        if let Some(obj) = value.as_object_mut() {
            obj.extend(self.0.clone());
        }
        let mut next: Appearance = serde_json::from_value(value).map_err(|e| e.to_string())?;
        next.sanitize();
        Ok(next)
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: crate::theme::DEFAULT_THEME_ID.into(),
            ui_scale: 100,
            dock_scale: 100,
            widget_scale: 100,
            accent: None,
            material: MaterialPref::Theme,
            transparency: None,
            background_motion: true,
            corners: Corners::Default,
            dock_shape: DockShape::TightNotch,
            tile_size: TileSize::Medium,
            labels: true,
            density: Density::Comfortable,
            icons: IconStyle::Phosphor,
            motion: MotionPref::System,
            decoration: None,
        }
    }
}

/// Main-window layout preferences: optional sections and the widgets panel. The Pinned grid
/// always shows, and the widgets panel is always there, expanded or as an icon rail (v8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HubConfig {
    pub recent: SectionPrefs,
    pub all_apps: SectionPrefs,
    pub widgets: WidgetsPrefs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WidgetsPrefs {
    /// Icon rail instead of the expanded panel.
    pub collapsed: bool,
}

/// Width the widgets panel takes in the main window (divider included), logical px.
const WIDGETS_PANEL_WIDTH: f64 = 281.0;
const WIDGETS_RAIL_WIDTH: f64 = 81.0;
/// Default window width with the expanded panel (v6 V1 frame); the rail saves the difference.
const DEFAULT_WINDOW_WIDTH: f64 = 860.0;

impl WidgetsPrefs {
    /// Logical width of the widgets area (panel or rail, plus its divider).
    pub fn width(&self) -> f64 {
        if self.collapsed { WIDGETS_RAIL_WIDTH } else { WIDGETS_PANEL_WIDTH }
    }

    /// Logical width of a main window that was never resized by the user.
    pub fn default_window_width(&self) -> f64 {
        DEFAULT_WINDOW_WIDTH - WIDGETS_PANEL_WIDTH + self.width()
    }
}

impl Default for HubConfig {
    fn default() -> Self {
        let open = SectionPrefs::default();
        Self {
            recent: SectionPrefs { collapsed: true, ..open },
            all_apps: SectionPrefs { visible: false, ..open },
            widgets: WidgetsPrefs::default(),
        }
    }
}

/// Last placement of the main window: outer bounds in physical px at `scale` (the window's
/// DPI scale factor then), so a display scale change can convert the size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MainWindow {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maximized: bool,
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
    #[serde(default, deserialize_with = "lenient::strict_list")]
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
        let widget_paths = self.widgets.iter_mut().flat_map(|w| -> Vec<&mut String> {
            match w {
                Widget::ZunoActions(settings) => settings
                    .keys
                    .iter_mut()
                    .filter_map(|key| match &mut key.action {
                        Action::OpenFolder { path } | Action::RunScript { path } => Some(path),
                        _ => None,
                    })
                    .collect(),
                Widget::GameReminders(data) => {
                    data.games.iter_mut().flat_map(|g| g.icon.iter_mut().chain(g.banner.iter_mut())).collect()
                }
                _ => Vec::new(),
            }
        });
        pinned
            .chain(self.sets.iter_mut().flat_map(|s| s.items.iter_mut()))
            .filter_map(|item| match &mut item.target {
                Target::StoreApp { .. } => None,
                Target::Win32App { path, .. } | Target::Folder { path } | Target::Script { path } => Some(path),
            })
            .chain(widget_paths)
            .chain(self.appearance.decoration.iter_mut().map(|d| &mut d.path))
    }
}
