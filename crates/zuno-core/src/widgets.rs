//! Widgets panel: the registry of widget kinds, per-widget settings as stored in the config, and
//! the calendar math of the Subscriptions widget (local dates, no time zone handling needed).

use serde::{Deserialize, Deserializer, Serialize};

use crate::focus::FocusSettings;

pub mod agent_usage;
pub mod desktop;
pub mod games;
pub mod github;
pub mod media;
pub mod quiet;
pub mod service_status;
pub mod zuno_actions;

pub use agent_usage::AgentUsageSettings;
pub use desktop::{DesktopWidget, WidgetSize};
pub use github::GithubSettings;
pub use media::MediaSettings;
pub use quiet::QuietHours;
pub use service_status::ServiceStatusSettings;

/// One widget of the panel with its settings. A kind appears at most once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Widget {
    /// Music: the Windows media sessions (SMTC).
    Media(MediaSettings),
    /// Sets with open windows.
    RunningSets,
    /// Manual renewals, local only.
    Subscriptions {
        #[serde(default, deserialize_with = "crate::config::lenient::strict_list")]
        entries: Vec<Subscription>,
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
    /// Pull requests, CI and the contribution graph of the user's GitHub account.
    Github(GithubSettings),
    /// Official status pages and the user's own URLs.
    ServiceStatus(ServiceStatusSettings),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    Github,
    ServiceStatus,
}

impl WidgetKind {
    /// The registry, in the order the add-widget picker lists it.
    pub const ALL: [WidgetKind; 10] = [
        WidgetKind::Media,
        WidgetKind::RunningSets,
        WidgetKind::Subscriptions,
        WidgetKind::AgentUsage,
        WidgetKind::OpenApps,
        WidgetKind::Focus,
        WidgetKind::GameReminders,
        WidgetKind::ZunoActions,
        WidgetKind::Github,
        WidgetKind::ServiceStatus,
    ];
    /// The panel of a new install, in order; the other kinds are added from the picker.
    pub const DEFAULT: [WidgetKind; 3] = [WidgetKind::Media, WidgetKind::RunningSets, WidgetKind::Subscriptions];

    pub fn create(self) -> Widget {
        match self {
            WidgetKind::Media => Widget::Media(MediaSettings::default()),
            WidgetKind::RunningSets => Widget::RunningSets,
            WidgetKind::Subscriptions => Widget::Subscriptions { entries: Vec::new() },
            WidgetKind::AgentUsage => Widget::AgentUsage(AgentUsageSettings::default()),
            WidgetKind::OpenApps => Widget::OpenApps { options: Default::default() },
            WidgetKind::Focus => Widget::Focus(FocusSettings::default()),
            WidgetKind::GameReminders => Widget::GameReminders(Default::default()),
            WidgetKind::ZunoActions => Widget::ZunoActions(Default::default()),
            WidgetKind::Github => Widget::Github(Default::default()),
            WidgetKind::ServiceStatus => Widget::ServiceStatus(Default::default()),
        }
    }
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
            Widget::Github(_) => WidgetKind::Github,
            Widget::ServiceStatus(_) => WidgetKind::ServiceStatus,
        }
    }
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    #[default]
    Monthly,
    Yearly,
}

/// A renewal the user tracks by hand.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub name: String,
    /// Catalog app id whose icon the entry shows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// A renewal date (`YYYY-MM-DD`); later renewals repeat from it.
    pub date: Date,
    #[serde(default)]
    pub repeat: Repeat,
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

    /// The same day `months` later, clamped to the length of the target month (Jan 31 → Feb 28).
    fn add_months(self, months: i64, anchor_day: u32) -> Self {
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

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Subscription {
    /// First renewal on or after `today`.
    pub fn next_renewal(&self, today: Date) -> Date {
        if self.date >= today {
            return self.date;
        }
        let step = match self.repeat {
            Repeat::Monthly => 1,
            Repeat::Yearly => 12,
        };
        let months = (i64::from(today.year) - i64::from(self.date.year)) * 12 + i64::from(today.month)
            - i64::from(self.date.month);
        // Start one period before the estimate: the clamped day of that month may still be ahead.
        let mut periods = (months / step - 1).max(0);
        loop {
            let candidate = self.date.add_months(periods * step, self.date.day);
            if candidate >= today {
                return candidate;
            }
            periods += 1;
        }
    }

    /// Whole days from `today` to the next renewal (0: today).
    pub fn days_until(&self, today: Date) -> i64 {
        self.next_renewal(today).ordinal() - today.ordinal()
    }

    /// How much of the current cycle (previous renewal → next) has passed, 0..=1.
    pub fn cycle_progress(&self, today: Date) -> f32 {
        let step = match self.repeat {
            Repeat::Monthly => 1,
            Repeat::Yearly => 12,
        };
        let next = self.next_renewal(today);
        let length = next.ordinal() - next.add_months(-step, self.date.day).ordinal();
        let elapsed = length - (next.ordinal() - today.ordinal());
        (elapsed as f32 / length.max(1) as f32).clamp(0.0, 1.0)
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

    fn sub(date: &str, repeat: Repeat) -> Subscription {
        Subscription { id: "s".into(), name: "S".into(), app: None, date: d(date), repeat }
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
    fn cycle_progress_is_the_elapsed_part_of_the_cycle() {
        let monthly = sub("2026-01-10", Repeat::Monthly);
        // The renewal day closes the cycle.
        assert_eq!(monthly.cycle_progress(d("2026-12-10")), 1.0);
        let part = monthly.cycle_progress(d("2026-12-25"));
        assert!((part - 15.0 / 31.0).abs() < 1e-6);
        // A first renewal still ahead stays within 0..=1.
        assert!((0.0..=1.0).contains(&sub("2027-03-01", Repeat::Yearly).cycle_progress(d("2026-12-07"))));
    }

    #[test]
    fn monthly_renewals_roll_forward_and_clamp_the_day() {
        let netflix = sub("2026-01-31", Repeat::Monthly);
        assert_eq!(netflix.next_renewal(d("2026-01-10")), d("2026-01-31"));
        assert_eq!(netflix.next_renewal(d("2026-02-01")), d("2026-02-28"));
        // The anchor day comes back in longer months.
        assert_eq!(netflix.next_renewal(d("2026-03-01")), d("2026-03-31"));
        assert_eq!(netflix.next_renewal(d("2026-12-07")), d("2026-12-31"));
        assert_eq!(netflix.days_until(d("2026-12-07")), 24);
        assert_eq!(sub("2026-12-07", Repeat::Monthly).days_until(d("2026-12-07")), 0);
    }

    #[test]
    fn yearly_renewals_keep_the_month() {
        let domain = sub("2024-02-29", Repeat::Yearly);
        assert_eq!(domain.next_renewal(d("2026-12-07")), d("2027-02-28"));
        assert_eq!(domain.next_renewal(d("2027-03-01")), d("2028-02-29"));
        assert_eq!(sub("2020-06-15", Repeat::Yearly).next_renewal(d("2026-06-15")), d("2026-06-15"));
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
        let Widget::Subscriptions { entries } = &holder.widgets[1] else { panic!("subscriptions") };
        assert_eq!(entries[0].repeat, Repeat::Monthly);
    }
}
