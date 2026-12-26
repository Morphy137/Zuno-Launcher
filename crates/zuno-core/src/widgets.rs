//! Widgets panel: the registry of widget kinds, per-widget settings as stored in the config, and
//! the calendar math of the Subscriptions widget (local dates, no time zone handling needed).

use serde::{Deserialize, Deserializer, Serialize};

use crate::focus::FocusSettings;

pub mod agent_usage;
pub mod agents;
pub mod desktop;
pub mod discord;
pub mod games;
pub mod github;
pub mod media;
pub mod quiet;
pub mod subs;
pub mod zuno_actions;

pub use agent_usage::AgentUsageSettings;
pub use agents::AgentsSettings;
pub use desktop::{DesktopWidget, PANEL_GAP, PANEL_UNIT, PANEL_WIDTH, WidgetSize};
pub use discord::DiscordSettings;
pub use github::GithubSettings;
pub use media::MediaSettings;
pub use quiet::QuietHours;
pub use subs::{Repeat, Subscription};

/// One widget of the panel with its settings. A kind appears at most once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Widget {
    /// Music: the Windows media sessions (SMTC).
    Media(MediaSettings),
    /// Sets with open windows.
    RunningSets,
    /// Manual renewals, local only ([`subs`]).
    Subscriptions {
        #[serde(default, deserialize_with = "crate::config::lenient::strict_list")]
        entries: Vec<Subscription>,
        #[serde(default, skip_serializing_if = "subs::Options::is_default")]
        options: subs::Options,
    },
    /// Token and cost usage of coding agents, from their local logs.
    AgentUsage(AgentUsageSettings),
    /// CPU, memory and GPU use of the running apps.
    OpenApps {
        #[serde(default)]
        options: crate::open_apps::Options,
    },
    /// A Pomodoro timer with a sky that follows the time of day.
    Focus(FocusSettings),
    /// Game energy, resets and custom reminders ([`games`]).
    GameReminders(games::GameReminders),
    /// Keys that mostly control the dock.
    ZunoActions(zuno_actions::Settings),
    /// Live coding-agent sessions and their permission requests.
    Agents(AgentsSettings),
    /// Direct messages and mentions read from Discord's Windows notifications.
    Discord(DiscordSettings),
    /// Pull requests, CI and the contribution graph of the user's GitHub account.
    Github(GithubSettings),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetKind {
    Media,
    RunningSets,
    Subscriptions,
    AgentUsage,
    OpenApps,
    Focus,
    GameReminders,
    ZunoActions,
    Agents,
    Discord,
    Github,
}

impl WidgetKind {
    /// The registry, in the order the add-widget picker lists it.
    pub const ALL: [WidgetKind; 11] = [
        WidgetKind::Media,
        WidgetKind::RunningSets,
        WidgetKind::Subscriptions,
        WidgetKind::AgentUsage,
        WidgetKind::OpenApps,
        WidgetKind::Focus,
        WidgetKind::GameReminders,
        WidgetKind::ZunoActions,
        WidgetKind::Agents,
        WidgetKind::Discord,
        WidgetKind::Github,
    ];
    /// The panel of a new install, in order; the other kinds are added from the picker.
    pub const DEFAULT: [WidgetKind; 3] = [WidgetKind::Media, WidgetKind::RunningSets, WidgetKind::Subscriptions];

    pub fn create(self) -> Widget {
        match self {
            WidgetKind::Media => Widget::Media(MediaSettings::default()),
            WidgetKind::RunningSets => Widget::RunningSets,
            WidgetKind::Subscriptions => Widget::Subscriptions { entries: Vec::new(), options: Default::default() },
            WidgetKind::AgentUsage => Widget::AgentUsage(AgentUsageSettings::default()),
            WidgetKind::OpenApps => Widget::OpenApps { options: Default::default() },
            WidgetKind::Focus => Widget::Focus(FocusSettings::default()),
            WidgetKind::GameReminders => Widget::GameReminders(Default::default()),
            WidgetKind::ZunoActions => Widget::ZunoActions(Default::default()),
            WidgetKind::Agents => Widget::Agents(AgentsSettings::default()),
            WidgetKind::Discord => Widget::Discord(Default::default()),
            WidgetKind::Github => Widget::Github(Default::default()),
        }
    }
}

/// Default left-to-right order of widget wells in the dock.
pub const DEFAULT_DOCK_ORDER: [WidgetKind; 11] = [
    WidgetKind::Subscriptions,
    WidgetKind::RunningSets,
    WidgetKind::Focus,
    WidgetKind::AgentUsage,
    WidgetKind::OpenApps,
    WidgetKind::Discord,
    WidgetKind::GameReminders,
    WidgetKind::Agents,
    WidgetKind::Github,
    WidgetKind::Media,
    WidgetKind::ZunoActions,
];

/// Resolves a saved dock well order to all 11 kinds: every saved kind (deduped) followed by any
/// missing kinds in [`DEFAULT_DOCK_ORDER`].
pub fn resolved_dock_order(saved: &[WidgetKind]) -> Vec<WidgetKind> {
    let mut out = Vec::with_capacity(DEFAULT_DOCK_ORDER.len());
    for &kind in saved.iter().chain(&DEFAULT_DOCK_ORDER) {
        if !out.contains(&kind) {
            out.push(kind);
        }
    }
    out
}

/// Reads a `Vec<WidgetKind>` leaving out unknown kinds, malformed items, and duplicates so an
/// entry from a newer build never resets the enclosing config section.
pub fn kind_list_lenient<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<WidgetKind>, D::Error> {
    let raw = serde_json::Value::deserialize(deserializer)?;
    let mut out = Vec::new();
    if let Some(items) = raw.as_array() {
        for item in items {
            if let Ok(kind) = serde_json::from_value::<WidgetKind>(item.clone())
                && !out.contains(&kind)
            {
                out.push(kind);
            }
        }
    }
    Ok(out)
}

impl Widget {
    pub fn kind(&self) -> WidgetKind {
        match self {
            Widget::Media(_) => WidgetKind::Media,
            Widget::RunningSets => WidgetKind::RunningSets,
            Widget::Subscriptions { .. } => WidgetKind::Subscriptions,
            Widget::AgentUsage(_) => WidgetKind::AgentUsage,
            Widget::OpenApps { .. } => WidgetKind::OpenApps,
            Widget::Focus(_) => WidgetKind::Focus,
            Widget::GameReminders(_) => WidgetKind::GameReminders,
            Widget::ZunoActions(_) => WidgetKind::ZunoActions,
            Widget::Agents(_) => WidgetKind::Agents,
            Widget::Discord(_) => WidgetKind::Discord,
            Widget::Github(_) => WidgetKind::Github,
        }
    }
}

fn yes() -> bool {
    true
}

fn is_medium(size: &WidgetSize) -> bool {
    *size == WidgetSize::Medium
}

/// Which portable surfaces (hub panel, dock) show a configured widget.
/// Desktop placement stays PC-local in `Config::desktop_widgets`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSurfaces {
    #[serde(default = "yes")]
    pub panel: bool,
    #[serde(default = "yes")]
    pub dock: bool,
    /// Size of its card in the expanded hub panel.
    #[serde(default, skip_serializing_if = "is_medium")]
    pub size: WidgetSize,
}

impl Default for WidgetSurfaces {
    fn default() -> Self {
        Self { panel: true, dock: true, size: WidgetSize::Medium }
    }
}

/// Reads the surface map leaving out unknown widget kinds and malformed entries.
pub(crate) fn surfaces_lenient<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<std::collections::BTreeMap<WidgetKind, WidgetSurfaces>, D::Error> {
    let raw = serde_json::Value::deserialize(deserializer)?;
    let mut out = std::collections::BTreeMap::new();
    if let Some(map) = raw.as_object() {
        for (key, value) in map {
            if let Ok(kind) = serde_json::from_value::<WidgetKind>(serde_json::Value::String(key.clone()))
                && let Some(mut surfaces) = crate::config::lenient::repair::<WidgetSurfaces>(value, &[])
            {
                // Before the panel had sizes a card was either whole or `compact`.
                if value.get("size").is_none() && value.get("compact") == Some(&serde_json::Value::Bool(true)) {
                    surfaces.size = WidgetSize::Small;
                }
                out.insert(kind, surfaces);
            }
        }
    }
    Ok(out)
}

/// The panel shows a widget of `kind` (surfaces like the dock mirror only the widgets it shows).
pub fn shows(widgets: &[Widget], kind: WidgetKind) -> bool {
    widgets.iter().any(|w| w.kind() == kind)
}

/// The default panel: Media, Running sets, Subscriptions.
pub fn defaults() -> Vec<Widget> {
    WidgetKind::DEFAULT.iter().map(|k| k.create()).collect()
}

/// A widget as stored. A bad scalar setting (an unknown option, a wrong type) falls back to its
/// default; anything else this build cannot read (a kind from a newer Zuno, a damaged list) is
/// `None`, and the config keeps the entry as raw JSON ([`crate::config::Unparsed`]).
pub(crate) fn parse_widget(value: &serde_json::Value) -> Option<Widget> {
    crate::config::lenient::repair(value, &["kind"])
}

/// Reads the widget list leaving out entries this build does not understand (a hand edit or a kind
/// from a newer Zuno) and duplicates of a kind, so one bad entry never makes the whole config
/// unreadable. The unreadable ones are kept raw by [`crate::config::Unparsed`], not dropped.
pub(crate) fn lenient<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Widget>, D::Error> {
    let mut widgets: Vec<Widget> = Vec::new();
    for widget in crate::config::lenient::list(deserializer, parse_widget)? {
        if widgets.iter().all(|w| w.kind() != widget.kind()) {
            widgets.push(widget);
        }
    }
    Ok(widgets)
}

/// A calendar date, serialized as `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        ((1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)).then_some(Self {
            year,
            month,
            day,
        })
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().splitn(3, '-');
        let year = parts.next()?.parse().ok()?;
        let month = parts.next()?.parse().ok()?;
        let day = parts.next()?.parse().ok()?;
        Self::new(year, month, day)
    }

    /// Days since 1970-01-01 (proleptic Gregorian), for date differences.
    pub fn ordinal(self) -> i64 {
        // Howard Hinnant's days_from_civil.
        let y = i64::from(self.year) - i64::from(self.month <= 2);
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = i64::from(self.month);
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(self.day) - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// The date `days` after this one (before it when negative).
    pub fn add_days(self, days: i64) -> Self {
        // Howard Hinnant's civil_from_days.
        let z = self.ordinal() + days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400 + i64::from(month <= 2)) as i32;
        Self { year, month, day }
    }

    /// Day of the week, 0 is Monday.
    pub fn weekday(self) -> u32 {
        // 1970-01-01 was a Thursday.
        (self.ordinal() + 3).rem_euclid(7) as u32
    }

    /// The same day `months` later, clamped to the length of the target month (Jan 31 → Feb 28).
    pub fn add_months(self, months: i64, anchor_day: u32) -> Self {
        let index = i64::from(self.year) * 12 + i64::from(self.month) - 1 + months;
        let year = index.div_euclid(12) as i32;
        let month = (index.rem_euclid(12) + 1) as u32;
        Self { year, month, day: anchor_day.min(days_in_month(year, month)) }
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl Serialize for Date {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Date::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("invalid date {text}")))
    }
}

fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Today's local date.
#[cfg(windows)]
pub fn today() -> Date {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Date { year: i32::from(now.wYear), month: u32::from(now.wMonth), day: u32::from(now.wDay) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    #[test]
    fn dates_parse_validate_and_print() {
        assert_eq!(d("2026-02-28").to_string(), "2026-02-28");
        assert!(Date::parse("2026-02-29").is_none());
        assert!(Date::parse("2028-02-29").is_some());
        assert!(Date::parse("2026-13-01").is_none());
        assert!(Date::parse("soon").is_none());
        assert_eq!(d("1970-01-01").ordinal(), 0);
        assert_eq!(d("2026-12-07").ordinal() - d("2026-11-07").ordinal(), 30);
    }

    #[test]
    fn days_are_added_across_months_years_and_leap_days() {
        assert_eq!(d("2026-12-31").add_days(1), d("2027-01-01"));
        assert_eq!(d("2028-02-28").add_days(1), d("2028-02-29"));
        assert_eq!(d("2026-03-01").add_days(-1), d("2026-02-28"));
        assert_eq!(d("2026-12-10").add_days(29), d("2027-01-08"));
        assert_eq!(d("1970-01-01").add_days(0), d("1970-01-01"));
        // December 2026 starts on a Tuesday; 2026-12-13 is a Sunday.
        assert_eq!(d("2026-12-01").weekday(), 1);
        assert_eq!(d("2026-12-13").weekday(), 6);
    }

    #[test]
    fn unknown_or_duplicate_widgets_are_skipped() {
        #[derive(Deserialize)]
        struct Holder {
            #[serde(deserialize_with = "lenient")]
            widgets: Vec<Widget>,
        }
        let json = r#"{ "widgets": [
            { "kind": "media" }, { "kind": "weather" }, { "kind": "media" },
            { "kind": "subscriptions", "entries": [ { "id": "a", "name": "A", "date": "2026-01-05" } ] }
        ] }"#;
        let holder: Holder = serde_json::from_str(json).unwrap();
        assert_eq!(holder.widgets.len(), 2);
        let Widget::Subscriptions { entries, .. } = &holder.widgets[1] else { panic!("subscriptions") };
        assert_eq!(entries[0].repeat, Repeat::Monthly);
    }

    #[test]
    fn surfaces_lenient_skips_unknown_kinds_and_repairs_bad_fields() {
        #[derive(Deserialize)]
        struct Holder {
            #[serde(default, deserialize_with = "surfaces_lenient")]
            surfaces: std::collections::BTreeMap<WidgetKind, WidgetSurfaces>,
        }
        let json = r#"{ "surfaces": {
            "media": { "panel": false, "dock": true },
            "weather": { "panel": true, "dock": false },
            "focus": { "panel": "nope", "dock": false },
            "github": "broken"
        } }"#;
        let holder: Holder = serde_json::from_str(json).unwrap();
        assert_eq!(holder.surfaces.len(), 2);
        assert_eq!(holder.surfaces[&WidgetKind::Media], WidgetSurfaces { panel: false, ..Default::default() });
        assert_eq!(holder.surfaces[&WidgetKind::Focus], WidgetSurfaces { dock: false, ..Default::default() });

        let broken: Holder = serde_json::from_str(r#"{ "surfaces": "not-an-object" }"#).unwrap();
        assert!(broken.surfaces.is_empty());
    }

    #[test]
    fn kind_list_lenient_skips_unknown_invalid_and_duplicate_entries() {
        #[derive(Deserialize)]
        struct Holder {
            #[serde(default, deserialize_with = "kind_list_lenient")]
            order: Vec<WidgetKind>,
        }
        let json = r#"{ "order": ["media", "weather", 42, null, "media", "focus", "github"] }"#;
        let holder: Holder = serde_json::from_str(json).unwrap();
        assert_eq!(holder.order, [WidgetKind::Media, WidgetKind::Focus, WidgetKind::Github]);

        let non_array: Holder = serde_json::from_str(r#"{ "order": "media" }"#).unwrap();
        assert!(non_array.order.is_empty());

        let resolved = resolved_dock_order(&[WidgetKind::Media, WidgetKind::Focus, WidgetKind::Media]);
        assert_eq!(resolved.len(), DEFAULT_DOCK_ORDER.len());
        assert_eq!(resolved[0], WidgetKind::Media);
        assert_eq!(resolved[1], WidgetKind::Focus);
        assert_eq!(resolved[2], WidgetKind::Subscriptions);
    }
}
