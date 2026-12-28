//! User configuration: schema, migrations, local storage and portable export/import.

mod edit;
pub(crate) mod lenient;
mod portable;
mod schema;
mod store;

use std::fmt;

pub use edit::DeletedSet;
pub use lenient::Unparsed;
pub use portable::PathEnv;
pub use schema::*;
pub use store::{ConfigStore, LoadStatus, Loaded};

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Parse(serde_json::Error),
    /// Written by a newer Zuno; loading it would silently drop settings.
    NewerVersion {
        found: u32,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "config i/o error: {e}"),
            Self::Parse(e) => write!(f, "invalid config: {e}"),
            Self::NewerVersion { found } => {
                write!(f, "config version {found} is newer than supported version {CURRENT_VERSION}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for ConfigError {
    fn from(e: serde_json::Error) -> Self {
        Self::Parse(e)
    }
}

/// Parses config JSON of any supported version into the current schema.
pub fn parse(json: &str) -> Result<Config, ConfigError> {
    let value = migrate(serde_json::from_str(json)?)?;
    let mut config: Config = serde_json::from_value(value)?;
    config.appearance.sanitize();
    Ok(config)
}

/// The version a file claims. Absent means 1; a number above `u32::MAX` is newer than any build; a
/// numeric string or a whole float is read as that number; any other value is unreadable, and
/// treated as current so no migration ever runs again on a file that already migrated.
fn stored_version(value: &serde_json::Value) -> u32 {
    let Some(raw) = value.get("version") else { return 1 };
    let number = raw
        .as_u64()
        .or_else(|| raw.as_str().and_then(|text| text.trim().parse().ok()))
        .or_else(|| raw.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64));
    number.map_or(CURRENT_VERSION, |n| u32::try_from(n).unwrap_or(u32::MAX))
}

/// Upgrades raw config JSON step by step to [`CURRENT_VERSION`]. A file without a version is
/// treated as version 1.
fn migrate(mut value: serde_json::Value) -> Result<serde_json::Value, ConfigError> {
    let found = stored_version(&value);
    if found > CURRENT_VERSION {
        return Err(ConfigError::NewerVersion { found });
    }
    if found < 2 {
        migrate_v1_to_v2(&mut value);
    }
    if found < 3 {
        migrate_v2_to_v3(&mut value);
    }
    if found < 4 {
        migrate_v3_to_v4(&mut value);
    }
    if found < 5 {
        migrate_v4_to_v5(&mut value);
    }
    if found < 6 {
        migrate_v5_to_v6(&mut value);
    }
    if found < 7 {
        migrate_v6_to_v7(&mut value);
    }
    if found < 8 {
        migrate_v7_to_v8(&mut value);
    }
    // v9 adds the personalization options to `appearance`; their defaults are the v8 look, so a v8
    // file needs no rewrite.
    if found < 10 {
        migrate_v9_to_v10(&mut value);
    }
    if found < 11
        && let Some(appearance) = value.get_mut("appearance").and_then(|a| a.as_object_mut())
    {
        let scale = appearance
            .get("uiScale")
            .and_then(|v| v.as_u64())
            .filter(|v| u32::try_from(*v).ok().is_some_and(|n| UI_SCALES.contains(&n)))
            .unwrap_or(100);
        appearance.entry("dockScale").or_insert_with(|| scale.into());
        appearance.entry("widgetScale").or_insert_with(|| scale.into());
    }
    if found < 12 {
        migrate_v11_to_v12(&mut value);
    }
    // Older profiles could only opt into Antigravity through Agent usage.
    if let Some(widgets) = value.get_mut("widgets").and_then(|w| w.as_array_mut())
        && widgets.iter().any(|w| w["kind"] == "agentUsage" && w["antigravity"] == true)
        && let Some(agents) = widgets.iter_mut().find(|w| w["kind"] == "agents").and_then(|w| w.as_object_mut())
    {
        agents.entry("antigravity").or_insert(true.into());
    }
    // Future steps go here as `if found < N { ... }`, each rewriting `value` from N-1 to N.
    if let Some(obj) = value.as_object_mut() {
        obj.insert("version".into(), CURRENT_VERSION.into());
    }
    Ok(value)
}

/// v1 pinned a plain list of items; v2 mixes items and sets, so each entry gets a `type` tag.
fn migrate_v1_to_v2(value: &mut serde_json::Value) {
    let Some(pinned) = value.get_mut("pinned").and_then(|p| p.as_array_mut()) else { return };
    for entry in pinned {
        if let Some(obj) = entry.as_object_mut() {
            obj.entry("type").or_insert_with(|| "item".into());
        }
    }
}

/// v3 makes Running sets and the All apps list opt-in and folds the widgets toggle into a
/// section, so existing files get the new defaults instead of the v2 ones.
fn migrate_v2_to_v3(value: &mut serde_json::Value) {
    let Some(root) = value.as_object_mut() else { return };
    let Some(hub) = root.get_mut("hub").and_then(|h| h.as_object_mut()) else { return };
    let widgets_open = hub.remove("widgetsOpen").and_then(|v| v.as_bool()).unwrap_or(true);
    hub.insert("runningSets".into(), serde_json::json!({ "visible": false, "collapsed": false }));
    hub.insert("allApps".into(), serde_json::json!({ "visible": false, "collapsed": false }));
    hub.insert("widgets".into(), serde_json::json!({ "visible": true, "collapsed": !widgets_open }));
}

/// v4 stores a window layout per set; earlier sets start without saved positions.
fn migrate_v3_to_v4(value: &mut serde_json::Value) {
    let Some(sets) = value.get_mut("sets").and_then(|s| s.as_array_mut()) else { return };
    for set in sets.iter_mut().filter_map(|s| s.as_object_mut()) {
        set.entry("layout").or_insert_with(|| serde_json::json!({}));
    }
}

/// v5 adds the dock's hidden style and edge reveal. Earlier docks always showed the micro notch
/// and revealed on hover, so those are written explicitly rather than left to future defaults.
fn migrate_v4_to_v5(value: &mut serde_json::Value) {
    let Some(root) = value.as_object_mut() else { return };
    let dock = root.entry("dock").or_insert_with(|| serde_json::json!({}));
    if let Some(dock) = dock.as_object_mut() {
        dock.entry("hiddenStyle").or_insert_with(|| "microNotch".into());
        dock.entry("edgeReveal").or_insert_with(|| true.into());
    }
}

/// v6 retires the `fluent-light` theme: files that chose it get its successor, Frost.
fn migrate_v5_to_v6(value: &mut serde_json::Value) {
    let Some(appearance) = value.get_mut("appearance").and_then(|a| a.as_object_mut()) else { return };
    if appearance.get("theme").and_then(|t| t.as_str()) == Some(crate::theme::LEGACY_THEME_ID) {
        appearance.insert("theme".into(), crate::theme::DEFAULT_THEME_ID.into());
    }
}

/// v7 fills the widgets panel (until now a placeholder) with the default widgets and adds the
/// interface size, written explicitly so a later change of defaults never moves existing setups.
fn migrate_v6_to_v7(value: &mut serde_json::Value) {
    let Some(root) = value.as_object_mut() else { return };
    root.entry("widgets").or_insert_with(|| serde_json::to_value(crate::widgets::defaults()).unwrap_or_default());
    let appearance = root.entry("appearance").or_insert_with(|| serde_json::json!({}));
    if let Some(appearance) = appearance.as_object_mut() {
        appearance.entry("uiScale").or_insert_with(|| 100.into());
    }
}

/// v8 drops the hub's Running sets section (the widget stays) and the Pinned section prefs (the
/// grid always shows), and the widgets panel can no longer be hidden: a hidden panel becomes the
/// icon rail.
fn migrate_v7_to_v8(value: &mut serde_json::Value) {
    let Some(hub) = value.get_mut("hub").and_then(|h| h.as_object_mut()) else { return };
    hub.remove("runningSets");
    hub.remove("pinned");
    if let Some(widgets) = hub.get_mut("widgets").and_then(|w| w.as_object_mut()) {
        let hidden = widgets.remove("visible").and_then(|v| v.as_bool()) == Some(false);
        let collapsed = widgets.get("collapsed").and_then(|v| v.as_bool()).unwrap_or(false);
        widgets.insert("collapsed".into(), (hidden || collapsed).into());
    }
}

/// v10 decouples the panel, dock and desktop surfaces: desktop widgets stay out of the panel via
/// `widgetSurfaces`, and legacy per-widget dock-off options move into `widgetSurfaces.<kind>.dock`.
fn migrate_v9_to_v10(value: &mut serde_json::Value) {
    let Some(root) = value.as_object_mut() else { return };
    let mut surfaces: std::collections::BTreeMap<String, (bool, bool)> = std::collections::BTreeMap::new();

    if let Some(desktop) = root.get("desktopWidgets").and_then(serde_json::Value::as_array) {
        for entry in desktop {
            if let Some(kind) = entry.get("kind").and_then(serde_json::Value::as_str) {
                surfaces.entry(kind.to_string()).or_insert((true, true)).0 = false;
            }
        }
    }

    if let Some(widgets) = root.get_mut("widgets").and_then(serde_json::Value::as_array_mut) {
        for widget in widgets.iter_mut().filter_map(serde_json::Value::as_object_mut) {
            let kind = widget.get("kind").and_then(serde_json::Value::as_str).map(str::to_string);
            let dock_off = match kind.as_deref() {
                Some("agentUsage" | "agents")
                    if widget.get("dock").and_then(serde_json::Value::as_str) == Some("hidden") =>
                {
                    widget.remove("dock");
                    true
                }
                Some("focus") if widget.get("dockTimer").and_then(serde_json::Value::as_bool) == Some(false) => {
                    widget.remove("dockTimer");
                    true
                }
                _ => false,
            };
            if dock_off && let Some(kind) = kind {
                surfaces.entry(kind).or_insert((true, true)).1 = false;
            }
        }
    }

    if !surfaces.is_empty() {
        let map = root.entry("widgetSurfaces").or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let Some(obj) = map.as_object_mut() {
            for (kind, (panel, dock)) in surfaces {
                obj.insert(kind, serde_json::json!({ "panel": panel, "dock": dock }));
            }
        }
    }
}

/// v12 removes the Service status widget: its entries would otherwise stay in the file as ones
/// this build cannot read.
fn migrate_v11_to_v12(value: &mut serde_json::Value) {
    const GONE: &str = "serviceStatus";
    let Some(root) = value.as_object_mut() else { return };
    for list in ["widgets", "desktopWidgets"] {
        if let Some(entries) = root.get_mut(list).and_then(|v| v.as_array_mut()) {
            entries.retain(|e| e.get("kind").and_then(|k| k.as_str()) != Some(GONE));
        }
    }
    if let Some(surfaces) = root.get_mut("widgetSurfaces").and_then(|v| v.as_object_mut()) {
        surfaces.remove(GONE);
    }
    if let Some(order) = root.get_mut("dock").and_then(|d| d.get_mut("widgetOrder")).and_then(|v| v.as_array_mut()) {
        order.retain(|k| k.as_str() != Some(GONE));
    }
}

impl Config {
    /// Copy with every path contracted to environment variables, for export. Local bookkeeping
    /// (last export) stays on this PC.
    pub fn to_portable(&self, env: &PathEnv) -> Self {
        let mut out = self.clone();
        out.backup = BackupInfo::default();
        out.main_window = None;
        out.desktop_widgets.clear();
        out.unparsed = out.unparsed.portable();
        out.paths_mut().for_each(|p| *p = env.contract(p));
        out
    }

    /// Copy with every `%VAR%` path expanded for this PC, after import.
    pub fn from_portable(&self, env: &PathEnv) -> Self {
        let mut out = self.clone();
        out.paths_mut().for_each(|p| *p = env.expand(p));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::LanguagePref;

    pub(crate) fn sample() -> Config {
        let win32 = |path: &str| Item {
            id: path.into(),
            name: "App".into(),
            target: Target::Win32App { path: path.into(), args: Some("--new-window".into()) },
        };
        Config {
            general: General { language: LanguagePref::Es, ..General::default() },
            pinned: vec![
                Pinned::Item(win32(r"C:\Users\ana\AppData\Local\Programs\Code\Code.exe")),
                Pinned::Item(Item {
                    id: "calc".into(),
                    name: "Calculator".into(),
                    target: Target::StoreApp { aumid: "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into() },
                }),
                Pinned::Set { set_id: "work".into() },
            ],
            sets: vec![Set {
                id: "work".into(),
                name: "Work".into(),
                layout: [(
                    "docs".to_string(),
                    WindowLayout {
                        monitor: r"\\?\DISPLAY#GSM5B09#5&1a2b&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}".into(),
                        dpi: 144,
                        x: 12,
                        y: 0,
                        width: 1280,
                        height: 1400,
                        maximized: true,
                    },
                )]
                .into(),
                items: vec![
                    Item {
                        id: "docs".into(),
                        name: "Docs".into(),
                        target: Target::Folder { path: r"C:\Users\ana\Documents".into() },
                    },
                    Item {
                        id: "s".into(),
                        name: "Sync".into(),
                        target: Target::Script { path: r"D:\sync.ps1".into() },
                    },
                ],
            }],
            ..Config::default()
        }
    }

    #[test]
    fn legacy_icon_styles_preserve_other_appearance_settings() {
        for style in ["highlight", "color", "mono"] {
            let input = format!(r#"{{"version": 9, "appearance": {{"icons": "{style}", "theme": "midnight"}}}}"#);
            let config = parse(&input).unwrap();
            assert_eq!(config.appearance.icons, IconStyle::Phosphor);
            assert_eq!(config.appearance.theme, "midnight");
        }
    }

    #[test]
    fn legacy_interface_scale_migrates_to_each_surface() {
        let cfg = parse(r#"{ "version": 10, "appearance": { "uiScale": 125 } }"#).unwrap();
        assert_eq!((cfg.appearance.ui_scale, cfg.appearance.dock_scale, cfg.appearance.widget_scale), (125, 125, 125));
        let cfg = parse(r#"{ "version": 10, "appearance": { "uiScale": 130, "dockScale": 75 } }"#).unwrap();
        assert_eq!((cfg.appearance.dock_scale, cfg.appearance.widget_scale), (75, 100));
    }

    #[test]
    fn json_round_trip() {
        let cfg = sample();
        let json = serde_json::to_string_pretty(&cfg).unwrap();
        assert_eq!(parse(&json).unwrap(), cfg);
    }

    #[test]
    fn missing_fields_take_defaults() {
        let cfg = parse(r#"{ "general": { "language": "en" } }"#).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(cfg.general.language, LanguagePref::En);
        assert_eq!(cfg.general.hotkey, General::default().hotkey);
        assert_eq!(cfg.dock, DockConfig::default());
    }

    #[test]
    fn migrates_v1_pinned_items_to_tagged_entries() {
        let v1 = r#"{
            "version": 1,
            "general": { "language": "es", "hotkey": "ctrl+alt+x" },
            "pinned": [
                { "id": "a", "name": "A", "target": { "kind": "folder", "path": "C:\\a" } },
                { "id": "b", "name": "B", "target": { "kind": "storeApp", "aumid": "B_x!App" } }
            ],
            "sets": [ { "id": "s", "name": "S", "items": [] } ]
        }"#;
        let cfg = parse(v1).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(cfg.general.hotkey, "ctrl+alt+x");
        assert_eq!(cfg.pinned.len(), 2);
        assert!(
            matches!(&cfg.pinned[0], Pinned::Item(i) if i.id == "a" && i.target == Target::Folder { path: r"C:\a".into() })
        );
        assert!(matches!(&cfg.pinned[1], Pinned::Item(i) if i.id == "b"));
        assert_eq!(cfg.sets.len(), 1);
        // Fields new in v2 take their defaults.
        assert_eq!(cfg.hub, HubConfig::default());
        // A migrated config is stable: it re-parses to itself.
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn versionless_files_are_treated_as_v1() {
        let cfg = parse(r#"{ "pinned": [ { "id": "a", "name": "A", "target": { "kind": "folder", "path": "x" } } ] }"#)
            .unwrap();
        assert!(matches!(&cfg.pinned[0], Pinned::Item(_)));
    }

    #[test]
    fn v2_pinned_entries_round_trip_with_sets() {
        let json = serde_json::to_value(sample()).unwrap();
        assert_eq!(json["pinned"][2], serde_json::json!({ "type": "set", "setId": "work" }));
        assert_eq!(json["pinned"][0]["type"], "item");
    }

    #[test]
    fn hub_defaults_match_the_v1_design() {
        let hub = HubConfig::default();
        assert!(!hub.widgets.collapsed);
        assert!(hub.recent.visible && hub.recent.collapsed);
        // The All apps list only appears when enabled from the section menu.
        assert!(!hub.all_apps.visible);
    }

    #[test]
    fn migrates_v2_hub_to_the_v3_defaults() {
        let v2 = r#"{
            "version": 2,
            "hub": {
                "pinned": { "visible": true, "collapsed": true },
                "recent": { "visible": false, "collapsed": false },
                "runningSets": { "visible": true, "collapsed": false },
                "allApps": { "visible": true, "collapsed": true },
                "widgetsOpen": false
            }
        }"#;
        let cfg = parse(v2).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert!(!cfg.hub.all_apps.visible);
        assert!(cfg.hub.widgets.collapsed);
        // Choices that do not change in v3 survive.
        assert!(!cfg.hub.recent.visible);
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn migrates_v3_sets_to_empty_layouts() {
        let v3 = r#"{
            "version": 3,
            "sets": [ { "id": "s", "name": "S", "items": [
                { "id": "a", "name": "A", "target": { "kind": "folder", "path": "C:\\a" } }
            ] } ]
        }"#;
        let cfg = parse(v3).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(cfg.sets[0].items.len(), 1);
        assert!(cfg.sets[0].layout.is_empty());
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn layouts_serialize_compactly() {
        let json = serde_json::to_value(sample()).unwrap();
        let docs = &json["sets"][0]["layout"]["docs"];
        assert_eq!(docs["dpi"], 144);
        assert_eq!(docs["maximized"], true);
        let mut normal = sample();
        normal.sets[0].layout.get_mut("docs").unwrap().maximized = false;
        let json = serde_json::to_value(normal).unwrap();
        assert!(json["sets"][0]["layout"]["docs"].get("maximized").is_none());
    }

    #[test]
    fn default_window_width_follows_the_widgets_state() {
        let mut widgets = WidgetsPrefs::default();
        assert_eq!(widgets.default_window_width(), 860.0);
        widgets.collapsed = true;
        assert_eq!(widgets.default_window_width(), 660.0);
        assert_eq!(WidgetsPrefs { collapsed: false }.width() - widgets.width(), 200.0);
    }

    #[test]
    fn migrates_v7_hub_without_running_sets_or_hidden_widgets() {
        let v7 = |widgets: &str| {
            format!(
                r#"{{ "version": 7, "hub": {{
                    "pinned": {{ "visible": false, "collapsed": true }},
                    "recent": {{ "visible": true, "collapsed": false }},
                    "runningSets": {{ "visible": true, "collapsed": false }},
                    "allApps": {{ "visible": true, "collapsed": false }},
                    "widgets": {widgets}
                }} }}"#
            )
        };
        let hidden = parse(&v7(r#"{ "visible": false, "collapsed": false }"#)).unwrap();
        assert_eq!(hidden.version, CURRENT_VERSION);
        assert!(hidden.hub.widgets.collapsed, "a hidden panel becomes the rail");
        assert!(hidden.hub.all_apps.visible && !hidden.hub.recent.collapsed);
        let json = serde_json::to_value(&hidden).unwrap();
        assert_eq!(
            json["hub"],
            serde_json::json!({
                "recent": { "visible": true, "collapsed": false },
                "allApps": { "visible": true, "collapsed": false },
                "widgets": { "collapsed": true }
            })
        );
        assert!(!parse(&v7(r#"{ "visible": true, "collapsed": false }"#)).unwrap().hub.widgets.collapsed);
        assert!(parse(&v7(r#"{ "visible": true, "collapsed": true }"#)).unwrap().hub.widgets.collapsed);
    }

    #[test]
    fn migrates_v8_appearance_to_the_default_personalization() {
        let cfg = parse(r#"{ "version": 8, "appearance": { "theme": "graphite", "uiScale": 125 } }"#).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(
            cfg.appearance,
            Appearance {
                theme: "graphite".into(),
                ui_scale: 125,
                dock_scale: 125,
                widget_scale: 125,
                ..Appearance::default()
            }
        );
        assert!(cfg.appearance.labels && cfg.appearance.accent.is_none());
    }

    #[test]
    fn unusable_personalization_values_fall_back_to_the_defaults() {
        let cfg = parse(
            r##"{ "version": 9, "appearance": { "theme": "frost", "accent": "#12345", "material": "glass",
                "transparency": 250, "corners": "rounded", "dockShape": "floatingIsland", "tileSize": 3, "labels": "no", "density": "compact",
                "icons": "mono", "motion": "off" } }"##,
        )
        .unwrap();
        let a = &cfg.appearance;
        assert_eq!((a.accent.clone(), a.material, a.transparency), (None, MaterialPref::Theme, Some(100)));
        assert_eq!(
            (a.corners, a.dock_shape, a.tile_size, a.labels),
            (Corners::Rounded, DockShape::FloatingIsland, TileSize::Medium, true)
        );
        assert_eq!((a.density, a.icons, a.motion), (Density::Compact, IconStyle::Phosphor, MotionPref::Off));
        let mut reset = a.clone();
        reset.reset_personalization();
        assert_eq!(reset, Appearance { theme: "frost".into(), ..Appearance::default() });
    }

    #[test]
    fn every_material_reads_back() {
        for name in ["theme", "mica", "micaAlt", "acrylic", "liquidGlass", "aurora", "solid"] {
            let cfg = parse(&format!(r#"{{ "version": 9, "appearance": {{ "material": "{name}" }} }}"#)).unwrap();
            assert_eq!(serde_json::to_value(cfg.appearance.material).unwrap(), name);
        }
    }

    #[test]
    fn appearance_patches_change_only_known_options() {
        let patch = |json: &str| serde_json::from_str::<AppearancePatch>(json).unwrap();
        let base = Appearance { theme: "midnight".into(), accent: Some("#112233".into()), ..Appearance::default() };
        let next = patch(r#"{ "accent": null, "corners": "sharp", "dockShape": "flushTab", "labels": false }"#)
            .apply(&base)
            .unwrap();
        assert_eq!(
            next,
            Appearance {
                theme: "midnight".into(),
                corners: Corners::Sharp,
                dock_shape: DockShape::FlushTab,
                labels: false,
                ..Appearance::default()
            }
        );
        assert!(patch(r#"{ "theme": "frost" }"#).apply(&base).is_err());
        assert!(patch(r#"{ "accent": "blue" }"#).apply(&base).is_err());
    }

    #[test]
    fn decoration_is_optional_and_resets_with_personalization() {
        let mut cfg = parse(r#"{"version": 11, "appearance": {"theme": "midnight", "uiScale": 125}}"#).unwrap();
        assert_eq!(cfg.appearance.decoration, None);
        assert!(serde_json::to_value(&cfg).unwrap()["appearance"].get("decoration").is_none());
        cfg.appearance.decoration = Some(Decoration { path: r"C:\Art\cat.png".into(), ..Decoration::default() });
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
        cfg.appearance.reset_personalization();
        assert_eq!(cfg.appearance.decoration, None);
        assert_eq!((cfg.appearance.theme.as_str(), cfg.appearance.ui_scale), ("midnight", 125));
    }

    #[test]
    fn decoration_repairs_options_and_clamps_percentages() {
        let cfg = parse(
            r#"{"version": 11, "appearance": {"decoration": {
                "path": "C:/Art/cat.png", "x": 180, "y": "bad", "size": 5, "opacity": 120
            }}}"#,
        )
        .unwrap();
        assert_eq!(
            cfg.appearance.decoration,
            Some(Decoration { path: "C:/Art/cat.png".into(), x: 100, y: 82, size: 10, opacity: 60 })
        );
        let clear = serde_json::from_str::<AppearancePatch>(r#"{"decoration": null}"#).unwrap();
        assert_eq!(clear.apply(&cfg.appearance).unwrap().decoration, None);
        assert_eq!(parse(r#"{"appearance": {"decoration": {"path": " "}}}"#).unwrap().appearance.decoration, None);
    }

    #[test]
    fn decoration_uses_portable_image_paths() {
        let ana = PathEnv::from_pairs([("USERPROFILE".into(), r"C:\Users\ana".into())]);
        let bob = PathEnv::from_pairs([("USERPROFILE".into(), r"E:\Home\bob".into())]);
        let mut cfg = Config::default();
        cfg.appearance.decoration =
            Some(Decoration { path: r"C:\Users\ana\Pictures\cat.png".into(), ..Decoration::default() });
        let exported = cfg.to_portable(&ana);
        assert_eq!(exported.appearance.decoration.as_ref().unwrap().path, r"%USERPROFILE%\Pictures\cat.png");
        let imported = parse(&serde_json::to_string(&exported).unwrap()).unwrap().from_portable(&bob);
        assert_eq!(
            imported.appearance.decoration.unwrap(),
            Decoration { path: r"E:\Home\bob\Pictures\cat.png".into(), ..Decoration::default() }
        );
    }

    #[cfg(windows)]
    #[test]
    fn decoration_reads_only_drive_qualified_files() {
        let local = |path: &str| Decoration { path: path.into(), ..Decoration::default() }.local_path().is_some();
        assert!(local(r"C:\Pictures\cat.png"));
        assert!(local(r"\\?\D:\Pictures\cat.png"));
        for path in [
            "",
            "cat.png",
            "https://example.com/cat.png",
            "file:///C:/cat.png",
            r"C:cat.png",
            r"\\server\cat.png",
            r"\\?\UNC\server\cat.png",
        ] {
            assert!(!local(path), "{path}");
        }
    }

    #[test]
    fn the_main_window_placement_stays_on_this_pc() {
        let mut cfg = sample();
        cfg.main_window = Some(MainWindow { x: 10, y: 20, width: 900, height: 500, scale: 1.5, maximized: false });
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
        assert_eq!(cfg.to_portable(&PathEnv::default()).main_window, None);
    }

    #[test]
    fn desktop_widgets_are_additive_and_stay_on_this_pc() {
        use crate::widgets::{DesktopWidget, WidgetKind, WidgetSize};
        let mut cfg = sample();
        assert!(!serde_json::to_string(&cfg).unwrap().contains("desktopWidgets"), "absent until used");
        cfg.place_on_desktop(DesktopWidget {
            kind: WidgetKind::Subscriptions,
            display: r"\\?\DISPLAY#1".into(),
            x: 1200.5,
            y: 80.0,
            size: WidgetSize::Large,
            locked: true,
        });
        let text = serde_json::to_string(&cfg).unwrap();
        assert_eq!(parse(&text).unwrap(), cfg);
        assert!(cfg.to_portable(&PathEnv::default()).desktop_widgets.is_empty());
        // Same version: a build without desktop widgets still reads the file.
        assert_eq!(serde_json::from_str::<serde_json::Value>(&text).unwrap()["version"], CURRENT_VERSION);
    }

    #[test]
    fn migrates_v4_dock_to_the_v5_defaults() {
        let v4 = r#"{ "version": 4, "dock": { "autoHide": false, "hotkey": "ctrl+alt+q" } }"#;
        let cfg = parse(v4).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert!(!cfg.dock.auto_hide);
        assert_eq!(cfg.dock.hotkey, "ctrl+alt+q");
        assert_eq!(cfg.dock.hidden_style, HiddenStyle::MicroNotch);
        assert!(cfg.dock.edge_reveal);
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn migrates_v5_fluent_light_to_frost() {
        let v5 = r#"{ "version": 5, "appearance": { "theme": "fluent-light" } }"#;
        let cfg = parse(v5).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(cfg.appearance.theme, "frost");
        let other = r#"{ "version": 5, "appearance": { "theme": "midnight" } }"#;
        assert_eq!(parse(other).unwrap().appearance.theme, "midnight");
    }

    #[test]
    fn migrates_v6_to_the_default_widgets_and_size() {
        let v6 = r#"{ "version": 6, "appearance": { "theme": "graphite" }, "hub": { "widgets": { "visible": true, "collapsed": true } } }"#;
        let cfg = parse(v6).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        assert_eq!(cfg.appearance.theme, "graphite");
        assert_eq!(cfg.appearance.ui_scale, 100);
        assert_eq!(cfg.widgets, crate::widgets::defaults());
        assert!(cfg.hidden_apps.is_empty());
        assert!(cfg.hub.widgets.collapsed);
        let json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(json["widgets"][0], serde_json::json!({ "kind": "media" }));
        assert_eq!(json["widgets"][2], serde_json::json!({ "kind": "subscriptions", "entries": [] }));
        assert!(json.get("hiddenApps").is_none());
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn v7_keeps_an_emptied_widgets_panel_and_falls_back_on_odd_sizes() {
        let cfg = parse(r#"{ "version": 7, "widgets": [], "appearance": { "uiScale": 130 } }"#).unwrap();
        assert!(cfg.widgets.is_empty());
        assert_eq!(cfg.appearance.zoom(), 1.0);
        let big = parse(r#"{ "version": 7, "appearance": { "uiScale": 150 } }"#).unwrap();
        assert_eq!(big.appearance.zoom(), 1.5);
        assert_eq!(big.widgets, crate::widgets::defaults());
    }

    #[test]
    fn hidden_style_serializes_in_camel_case() {
        let mut cfg = Config::default();
        cfg.dock.hidden_style = HiddenStyle::Hairline;
        let json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(json["dock"]["hiddenStyle"], "hairline");
        assert_eq!(json["dock"]["edgeReveal"], true);
    }

    #[test]
    fn dock_tooltip_defaults_to_drip_without_rich_card() {
        let cfg: Config = serde_json::from_str(r#"{ "dock": { "autoHide": true } }"#).unwrap();
        assert_eq!(cfg.dock.tooltip_style, TooltipStyle::Drip);
        assert!(!cfg.dock.rich_card);
        let mut cfg = Config::default();
        cfg.dock.tooltip_style = TooltipStyle::Inline;
        let json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(json["dock"]["tooltipStyle"], "inline");
        assert_eq!(json["dock"]["richCard"], false);
    }

    #[test]
    fn dock_preview_mode_defaults_round_trips_and_falls_back_cleanly() {
        let missing = parse(r#"{ "dock": { "autoHide": false } }"#).unwrap();
        assert_eq!(missing.dock.preview_mode, PreviewMode::Normal);
        assert!(!missing.dock.auto_hide);

        for (mode, expected) in
            [(PreviewMode::Fast, "fast"), (PreviewMode::Normal, "normal"), (PreviewMode::Click, "click")]
        {
            let mut cfg = Config::default();
            cfg.dock.preview_mode = mode;
            let json = serde_json::to_value(&cfg).unwrap();
            assert_eq!(json["dock"]["previewMode"], expected);
            let parsed = parse(&serde_json::to_string(&cfg).unwrap()).unwrap();
            assert_eq!(parsed.dock.preview_mode, mode);
        }

        // Invalid scalar values fall back to Normal while preserving sibling dock options.
        for bad in [r#""instant""#, "42", "true", "null"] {
            let cfg = parse(&format!(
                r#"{{ "dock": {{ "previewMode": {bad}, "hotkey": "ctrl+alt+p", "tooltipStyle": "capsule" }} }}"#
            ))
            .unwrap();
            assert_eq!(cfg.dock.preview_mode, PreviewMode::Normal, "bad={bad}");
            assert_eq!(cfg.dock.hotkey, "ctrl+alt+p");
            assert_eq!(cfg.dock.tooltip_style, TooltipStyle::Capsule);
        }
    }

    #[test]
    fn export_drops_local_bookkeeping() {
        let mut cfg = sample();
        cfg.backup.last_export = Some(ExportRecord { at: 1, file: "zuno-settings.json".into() });
        let portable = cfg.to_portable(&PathEnv::default());
        assert_eq!(portable.backup, BackupInfo::default());
        assert!(serde_json::to_value(&portable).unwrap()["backup"].get("lastExport").is_none());
    }

    #[test]
    fn rejects_newer_versions() {
        let err = parse(&format!(r#"{{ "version": {} }}"#, CURRENT_VERSION + 1)).unwrap_err();
        assert!(matches!(err, ConfigError::NewerVersion { .. }));
    }

    #[test]
    fn odd_versions_never_truncate_or_rerun_migrations() {
        // Past u32::MAX this used to wrap to a small number and re-run every migration.
        let err = parse(r#"{ "version": 4294967305 }"#).unwrap_err();
        assert!(matches!(err, ConfigError::NewerVersion { found: u32::MAX }));
        let err = parse(&format!(r#"{{ "version": "{}" }}"#, CURRENT_VERSION + 1)).unwrap_err();
        assert!(matches!(err, ConfigError::NewerVersion { .. }));
        let err = parse(&format!(r#"{{ "version": {}.0 }}"#, CURRENT_VERSION + 1)).unwrap_err();
        assert!(matches!(err, ConfigError::NewerVersion { .. }));
        // A string version still migrates from where it was.
        let cfg = parse(r#"{ "version": "1", "pinned": [ { "id": "a", "name": "A", "target": { "kind": "folder", "path": "x" } } ] }"#)
            .unwrap();
        assert!(matches!(&cfg.pinned[0], Pinned::Item(_)));
        // Unreadable versions are current: the v2 -> v3 step must not reset the hub.
        for odd in ["null", "true", "-3", "[]", r#""soon""#] {
            let cfg =
                parse(&format!(r#"{{ "version": {odd}, "hub": {{ "allApps": {{ "visible": true }} }} }}"#)).unwrap();
            assert_eq!(cfg.version, CURRENT_VERSION);
            assert!(cfg.hub.all_apps.visible, "version {odd} must not re-run the v3 step");
        }
    }

    #[test]
    fn game_images_travel_with_portable_paths() {
        use crate::widgets::{Widget, games::Game};
        let ana = PathEnv::from_pairs([("USERPROFILE".into(), r"C:\Users\ana".into())]);
        let bob = PathEnv::from_pairs([("USERPROFILE".into(), r"E:\Home\bob".into())]);
        let cfg = Config {
            widgets: vec![Widget::GameReminders(crate::widgets::games::GameReminders {
                games: vec![Game {
                    id: "game-1".into(),
                    icon: Some(r"C:\Users\ana\Pictures\icon.png".into()),
                    banner: Some(r"C:\Users\ana\Pictures\banner.png".into()),
                    ..Game::default()
                }],
                ..Default::default()
            })],
            ..Config::default()
        };
        let exported = cfg.to_portable(&ana);
        let text = serde_json::to_string(&exported).unwrap();
        assert!(!text.contains("ana"), "no user name leaks into the export: {text}");
        let Widget::GameReminders(data) = &exported.from_portable(&bob).widgets[0] else { panic!("kind") };
        assert_eq!(data.games[0].icon.as_deref(), Some(r"E:\Home\bob\Pictures\icon.png"));
        assert_eq!(data.games[0].banner.as_deref(), Some(r"E:\Home\bob\Pictures\banner.png"));
    }

    #[test]
    fn portable_paths_move_between_pcs() {
        let ana = PathEnv::from_pairs([
            ("USERPROFILE".into(), r"C:\Users\ana".into()),
            ("LOCALAPPDATA".into(), r"C:\Users\ana\AppData\Local".into()),
        ]);
        let bob = PathEnv::from_pairs([
            ("USERPROFILE".into(), r"E:\Home\bob".into()),
            ("LOCALAPPDATA".into(), r"E:\Home\bob\AppData\Local".into()),
        ]);
        let exported = sample().to_portable(&ana);
        let paths: Vec<String> = exported.clone().paths_mut().map(|p| p.clone()).collect();
        assert_eq!(paths, [r"%LOCALAPPDATA%\Programs\Code\Code.exe", r"%USERPROFILE%\Documents", r"D:\sync.ps1"]);

        let imported = exported.from_portable(&bob);
        let Pinned::Item(first) = &imported.pinned[0] else { panic!("first pin is an item") };
        assert_eq!(
            first.target,
            Target::Win32App {
                path: r"E:\Home\bob\AppData\Local\Programs\Code\Code.exe".into(),
                args: Some("--new-window".into()),
            }
        );
        // Store apps travel by AUMID, untouched.
        assert_eq!(imported.pinned[1], sample().pinned[1]);
        assert_eq!(imported.sets[0].items[0].target, Target::Folder { path: r"E:\Home\bob\Documents".into() });
    }

    #[test]
    fn agents_inherits_only_a_missing_antigravity_preference() {
        for (usage, live, expected) in [(true, None, true), (false, None, false), (true, Some(false), false)] {
            let mut json = serde_json::json!({
                "version": CURRENT_VERSION,
                "widgets": [{"kind": "agents"}, {"kind": "agentUsage", "antigravity": usage}]
            });
            if let Some(enabled) = live {
                json["widgets"][0]["antigravity"] = enabled.into();
            }
            let config = parse(&json.to_string()).unwrap();
            assert_eq!(config.agents().unwrap().antigravity, expected);
            assert_eq!(parse(&serde_json::to_string(&config).unwrap()).unwrap(), config);
        }
    }

    #[test]
    fn migrates_v9_desktop_widgets_and_legacy_dock_off_flags() {
        use crate::widgets::{
            WidgetKind, WidgetSurfaces, agent_usage::DockShows as UsageDock, agents::DockShows as AgentsDock,
        };
        let v9 = r#"{
            "version": 9,
            "widgets": [
                { "kind": "media" },
                { "kind": "agentUsage", "dock": "hidden" },
                { "kind": "agents", "dock": "hidden" },
                { "kind": "focus", "dockTimer": false },
                { "kind": "subscriptions", "entries": [] }
            ],
            "desktopWidgets": [
                { "kind": "media", "display": "d1", "x": 10.0, "y": 20.0 },
                { "kind": "focus", "display": "d1", "x": 30.0, "y": 40.0 }
            ]
        }"#;
        let cfg = parse(v9).unwrap();
        assert_eq!(cfg.version, CURRENT_VERSION);
        // Desktop-only media keeps dock on, panel off.
        assert!(!cfg.widget_in_panel(WidgetKind::Media));
        assert!(cfg.widget_in_dock(WidgetKind::Media));
        assert!(cfg.widget_on_desktop(WidgetKind::Media));
        // Desktop focus + dockTimer:false has panel off, dock off, desktop on, and dockTimer reset.
        assert!(!cfg.widget_in_panel(WidgetKind::Focus));
        assert!(!cfg.widget_in_dock(WidgetKind::Focus));
        assert!(cfg.widget_on_desktop(WidgetKind::Focus));
        assert!(cfg.focus_settings().unwrap().dock_timer);
        // Legacy dock-off flags moved into widget_surfaces and per-widget dock reset to default.
        assert!(cfg.widget_in_panel(WidgetKind::AgentUsage) && !cfg.widget_in_dock(WidgetKind::AgentUsage));
        assert_eq!(cfg.agent_usage().unwrap().dock, UsageDock::CostActivity);
        assert!(cfg.widget_in_panel(WidgetKind::Agents) && !cfg.widget_in_dock(WidgetKind::Agents));
        assert_eq!(cfg.agents().unwrap().dock, AgentsDock::MostUrgent);
        // Untouched widget stays panel=true, dock=true.
        assert_eq!(cfg.widget_surfaces(WidgetKind::Subscriptions), WidgetSurfaces::default());
        // Portable export preserves widget_surfaces while clearing desktop_widgets.
        let portable = cfg.to_portable(&PathEnv::default());
        assert!(portable.desktop_widgets.is_empty());
        assert_eq!(portable.widget_surfaces, cfg.widget_surfaces);
        // Stable round-trip.
        assert_eq!(parse(&serde_json::to_string(&cfg).unwrap()).unwrap(), cfg);
    }

    #[test]
    fn migrates_v9_keeps_non_hidden_dock_settings_unchanged() {
        use crate::widgets::{WidgetKind, agent_usage::DockShows as UsageDock};
        let v9 = r#"{
            "version": 9,
            "widgets": [
                { "kind": "agentUsage", "dock": "cost" },
                { "kind": "focus", "dockTimer": true }
            ]
        }"#;
        let cfg = parse(v9).unwrap();
        assert!(cfg.widget_surfaces.is_empty());
        assert!(cfg.widget_in_dock(WidgetKind::AgentUsage));
        assert_eq!(cfg.agent_usage().unwrap().dock, UsageDock::Cost);
        assert!(cfg.widget_in_dock(WidgetKind::Focus));
        assert!(cfg.focus_settings().unwrap().dock_timer);
    }

    #[test]
    fn migrates_v11_without_the_service_status_widget() {
        use crate::widgets::WidgetKind;
        let cfg = parse(
            r#"{
            "version": 11,
            "dock": { "widgetOrder": ["github", "serviceStatus", "media"] },
            "widgets": [{ "kind": "media" }, { "kind": "serviceStatus", "checkSecs": 60 }, { "kind": "github" }],
            "desktopWidgets": [{ "kind": "serviceStatus", "x": 1.0, "y": 2.0 }],
            "widgetSurfaces": { "serviceStatus": { "panel": true, "dock": false } }
        }"#,
        )
        .unwrap();
        assert_eq!(cfg.widgets.iter().map(|w| w.kind()).collect::<Vec<_>>(), [WidgetKind::Media, WidgetKind::Github]);
        assert_eq!(cfg.dock.widget_order, [WidgetKind::Github, WidgetKind::Media]);
        assert!(cfg.unparsed.is_empty() && cfg.desktop_widgets.is_empty() && cfg.widget_surfaces.is_empty());
        assert!(!serde_json::to_string(&cfg).unwrap().contains("serviceStatus"));
    }
}
