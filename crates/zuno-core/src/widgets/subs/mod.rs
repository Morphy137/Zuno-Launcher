//! The Subscriptions widget: what a person pays for, entered by hand and kept local. This module is
//! the stored model and its calendar math; [`report`] turns it into what the surfaces draw,
//! [`presets`] is the catalog of common services and [`money`] formats prices.
//!
//! A renewal repeats from its stored date (the anchor): the day is clamped to short months and
//! comes back in longer ones, so editing without touching the date never moves it.

pub mod presets;
pub mod remind;
pub mod report;

use serde::{Deserialize, Serialize};

pub use self::report::{Charge, Data, Row};
use super::Date;
pub use crate::money;
use crate::rates::Rates;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    Weekly,
    #[default]
    Monthly,
    Yearly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Entertainment,
    Music,
    Gaming,
    Productivity,
    Cloud,
    Ai,
    Shopping,
    Utilities,
    #[default]
    Other,
}

impl Category {
    pub const ALL: [Category; 9] = [
        Category::Entertainment,
        Category::Music,
        Category::Gaming,
        Category::Productivity,
        Category::Cloud,
        Category::Ai,
        Category::Shopping,
        Category::Utilities,
        Category::Other,
    ];

    /// The i18n key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Category::Entertainment => "subs.category.entertainment",
            Category::Music => "subs.category.music",
            Category::Gaming => "subs.category.gaming",
            Category::Productivity => "subs.category.productivity",
            Category::Cloud => "subs.category.cloud",
            Category::Ai => "subs.category.ai",
            Category::Shopping => "subs.category.shopping",
            Category::Utilities => "subs.category.utilities",
            Category::Other => "subs.category.other",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PaidWith {
    #[default]
    Card,
    Paypal,
    Bank,
    Apple,
    Google,
    Other,
}

impl PaidWith {
    pub const ALL: [PaidWith; 6] =
        [PaidWith::Card, PaidWith::Paypal, PaidWith::Bank, PaidWith::Apple, PaidWith::Google, PaidWith::Other];

    pub fn key(self) -> &'static str {
        match self {
            PaidWith::Card => "subs.paid.card",
            PaidWith::Paypal => "subs.paid.paypal",
            PaidWith::Bank => "subs.paid.bank",
            PaidWith::Apple => "subs.paid.apple",
            PaidWith::Google => "subs.paid.google",
            PaidWith::Other => "subs.paid.other",
        }
    }
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

fn usd() -> String {
    "USD".into()
}

fn is_usd(code: &String) -> bool {
    code == "USD"
}

fn is_zero(price: &f64) -> bool {
    *price == 0.0
}

fn yes() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// A renewal the user tracks by hand. Everything past `repeat` is additive: an entry written by an
/// older build (name, app, date, repeat) still reads, with defaults for the rest.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub name: String,
    /// Catalog app id whose icon the entry shows when it has no logo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// A renewal date (`YYYY-MM-DD`); later renewals repeat from it.
    pub date: Date,
    #[serde(default)]
    pub repeat: Repeat,
    /// Renews every N weeks, months or years (per `repeat`).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub every: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub plan: String,
    /// Per renewal, in `currency`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub price: f64,
    #[serde(default = "usd", skip_serializing_if = "is_usd")]
    pub currency: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub category: Category,
    #[serde(default, skip_serializing_if = "is_default")]
    pub paid_with: PaidWith,
    #[serde(default, skip_serializing_if = "is_false")]
    pub trial: bool,
    /// Days before a charge to announce it; `None` is off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remind: Option<u32>,
    /// `preset:<id>` of the catalog, or the path of the image the person picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// A paused subscription is kept but charges nothing and shows nowhere.
    #[serde(default, skip_serializing_if = "is_false")]
    pub paused: bool,
    /// Shown in the widget (off: counted in the settings total only).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub show: bool,
}

/// Longest "every N" the editor accepts.
pub const MAX_EVERY: u32 = 52;

impl Subscription {
    /// An empty monthly entry renewing on `date` (the editor's starting point).
    pub fn blank(date: Date) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            app: None,
            date,
            repeat: Repeat::Monthly,
            every: 1,
            plan: String::new(),
            price: 0.0,
            currency: usd(),
            category: Category::Other,
            paid_with: PaidWith::Card,
            trial: false,
            remind: None,
            logo: None,
            paused: false,
            show: true,
        }
    }

    /// A catalog preset as an entry: name, logo, plan, price and cycle filled in.
    pub fn from_preset(preset: &presets::Preset, date: Date) -> Self {
        Self {
            name: preset.name.into(),
            plan: preset.plan.into(),
            price: preset.price,
            repeat: preset.repeat,
            category: preset.category,
            logo: Some(presets::logo_ref(preset.id)),
            ..Self::blank(date)
        }
    }

    /// Clamps what a hand edit or a text field can get wrong.
    pub fn normalized(mut self) -> Self {
        self.name = self.name.trim().to_string();
        self.plan = self.plan.trim().to_string();
        self.every = self.every.clamp(1, MAX_EVERY);
        self.price = if self.price.is_finite() { (self.price.max(0.0) * 100.0).round() / 100.0 } else { 0.0 };
        let code = self.currency.trim().to_uppercase();
        self.currency = if code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()) { code } else { usd() };
        self.remind = self.remind.map(|d| d.min(60));
        self
    }

    /// Whether the entry counts and shows (not paused).
    pub fn active(&self) -> bool {
        !self.paused
    }

    /// Months between two renewals, or `None` for a weekly entry (days then).
    fn step_months(&self) -> Option<i64> {
        let every = i64::from(self.every.max(1));
        match self.repeat {
            Repeat::Weekly => None,
            Repeat::Monthly => Some(every),
            Repeat::Yearly => Some(12 * every),
        }
    }

    fn step_days(&self) -> i64 {
        7 * i64::from(self.every.max(1))
    }

    /// The renewal `n` periods after the anchor (0: the stored date).
    pub fn occurrence(&self, n: i64) -> Date {
        match self.step_months() {
            Some(step) => self.date.add_months(n * step, self.date.day),
            None => self.date.add_days(n * self.step_days()),
        }
    }

    /// Index of the first renewal on or after `day`.
    fn index_from(&self, day: Date) -> i64 {
        if self.date >= day {
            return 0;
        }
        match self.step_months() {
            Some(step) => {
                let months = (i64::from(day.year) - i64::from(self.date.year)) * 12 + i64::from(day.month)
                    - i64::from(self.date.month);
                // Start one period before the estimate: the clamped day of that month may still be ahead.
                let mut n = (months / step - 1).max(0);
                while self.occurrence(n) < day {
                    n += 1;
                }
                n
            }
            None => {
                let step = self.step_days();
                (day.ordinal() - self.date.ordinal() + step - 1) / step
            }
        }
    }

    /// First renewal on or after `today`.
    pub fn next_renewal(&self, today: Date) -> Date {
        self.occurrence(self.index_from(today))
    }

    /// Whole days from `today` to the next renewal (0: today).
    pub fn days_until(&self, today: Date) -> i64 {
        self.next_renewal(today).ordinal() - today.ordinal()
    }

    /// The renewal before `next` (one period earlier).
    fn before(&self, next: Date) -> Date {
        match self.step_months() {
            Some(step) => next.add_months(-step, self.date.day),
            None => next.add_days(-self.step_days()),
        }
    }

    /// How much of the current cycle (previous renewal → next) has passed, 0..=1.
    pub fn cycle_progress(&self, today: Date) -> f32 {
        let next = self.next_renewal(today);
        let length = next.ordinal() - self.before(next).ordinal();
        let elapsed = length - (next.ordinal() - today.ordinal());
        (elapsed as f32 / length.max(1) as f32).clamp(0.0, 1.0)
    }

    /// Every renewal from `from` to `to`, both included (at most a year of weekly ones).
    pub fn occurrences(&self, from: Date, to: Date) -> Vec<Date> {
        let mut n = self.index_from(from);
        let mut out = Vec::new();
        loop {
            let date = self.occurrence(n);
            if date > to || out.len() >= 400 {
                return out;
            }
            out.push(date);
            n += 1;
        }
    }

    /// What it costs per month: weekly, yearly and "every N" entries are spread over a month.
    pub fn monthly_cost(&self) -> f64 {
        let every = f64::from(self.every.max(1));
        match self.repeat {
            Repeat::Weekly => self.price * 52.0 / 12.0 / every,
            Repeat::Monthly => self.price / every,
            Repeat::Yearly => self.price / 12.0 / every,
        }
    }

    /// What it costs per year.
    pub fn yearly_cost(&self) -> f64 {
        self.monthly_cost() * 12.0
    }
}

/// Options of the whole widget.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// A charge this many days away or fewer is marked amber.
    pub highlight: u32,
    /// The currency totals are in; entries in another one are left out of them.
    pub currency: String,
    /// Show what was paid this month next to what is left.
    pub show_paid: bool,
    /// Count a yearly plan as a twelfth of its price in the monthly total (off: the month's real charges).
    pub yearly_as_monthly: bool,
}

/// Choices of the "Highlight charges within" option.
pub const HIGHLIGHTS: [u32; 4] = [3, 5, 7, 14];

impl Default for Options {
    fn default() -> Self {
        Self { highlight: 7, currency: usd(), show_paid: true, yearly_as_monthly: true }
    }
}

impl Options {
    /// `amount` of `currency` in the totals currency; `None` while that needs a rate nobody has.
    pub fn in_totals(&self, amount: f64, currency: &str, rates: Option<&Rates>) -> Option<f64> {
        if currency == self.currency { Some(amount) } else { rates?.convert(amount, currency, &self.currency) }
    }

    /// The currencies of the active entries that the totals have to convert, by code.
    pub fn foreign(&self, entries: &[Subscription]) -> Vec<String> {
        let mut codes: Vec<String> =
            entries.iter().filter(|e| e.active() && e.currency != self.currency).map(|e| e.currency.clone()).collect();
        codes.sort();
        codes.dedup();
        codes
    }

    /// What every active entry costs a month, shown on the surfaces or not.
    pub fn monthly_total(&self, entries: &[Subscription], rates: Option<&Rates>) -> f64 {
        let active = entries.iter().filter(|e| e.active());
        active.filter_map(|e| self.in_totals(e.monthly_cost(), &e.currency, rates)).sum()
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn normalized(mut self) -> Self {
        self.highlight = self.highlight.clamp(1, 60);
        let code = self.currency.trim().to_uppercase();
        self.currency = if code.len() == 3 && code.chars().all(|c| c.is_ascii_alphabetic()) { code } else { usd() };
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn sub(date: &str, repeat: Repeat) -> Subscription {
        Subscription { id: "s".into(), name: "S".into(), repeat, ..Subscription::blank(d(date)) }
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
    fn weekly_and_every_n_entries_step_from_the_anchor() {
        let weekly = sub("2026-12-01", Repeat::Weekly);
        assert_eq!(weekly.next_renewal(d("2026-12-02")), d("2026-12-08"));
        assert_eq!(weekly.next_renewal(d("2026-12-08")), d("2026-12-08"));
        assert_eq!(weekly.occurrences(d("2026-12-01"), d("2026-12-31")).len(), 5);
        let mut biweekly = weekly.clone();
        biweekly.every = 2;
        assert_eq!(biweekly.next_renewal(d("2026-12-02")), d("2026-12-15"));
        let mut quarterly = sub("2026-01-31", Repeat::Monthly);
        quarterly.every = 3;
        assert_eq!(quarterly.next_renewal(d("2026-02-01")), d("2026-04-30"));
        assert_eq!(quarterly.next_renewal(d("2026-05-01")), d("2026-07-31"));
        let mut biennial = sub("2025-03-10", Repeat::Yearly);
        biennial.every = 2;
        assert_eq!(biennial.next_renewal(d("2026-12-07")), d("2027-03-10"));
    }

    #[test]
    fn occurrences_list_a_range() {
        let s = sub("2026-01-31", Repeat::Monthly);
        assert_eq!(
            s.occurrences(d("2026-02-01"), d("2026-04-30")),
            [d("2026-02-28"), d("2026-03-31"), d("2026-04-30")]
        );
        assert!(s.occurrences(d("2026-02-01"), d("2026-02-27")).is_empty());
        // Nothing before the first renewal.
        assert_eq!(sub("2027-01-05", Repeat::Monthly).occurrences(d("2026-12-01"), d("2026-12-31")), []);
    }

    #[test]
    fn costs_are_spread_over_a_month() {
        let mut s = sub("2026-01-01", Repeat::Yearly);
        s.price = 120.0;
        assert!((s.monthly_cost() - 10.0).abs() < 1e-9);
        assert!((s.yearly_cost() - 120.0).abs() < 1e-9);
        s.repeat = Repeat::Weekly;
        s.price = 3.0;
        assert!((s.monthly_cost() - 13.0).abs() < 1e-9);
    }

    #[test]
    fn an_entry_of_an_older_build_reads_and_keeps_its_anchor() {
        let old = r#"{ "id": "a", "name": "A", "app": "x", "date": "2026-01-31", "repeat": "monthly" }"#;
        let entry: Subscription = serde_json::from_str(old).unwrap();
        assert_eq!((entry.every, entry.price, entry.currency.as_str(), entry.show), (1, 0.0, "USD", true));
        // Writing it back adds nothing the old build did not know.
        assert_eq!(
            serde_json::to_value(&entry).unwrap(),
            serde_json::json!({ "id": "a", "name": "A", "app": "x", "date": "2026-01-31", "repeat": "monthly" })
        );
        assert_eq!(entry.next_renewal(d("2026-03-01")), d("2026-03-31"));
    }

    #[test]
    fn normalizing_clamps_what_a_field_can_get_wrong() {
        let mut s = sub("2026-01-01", Repeat::Monthly);
        s.every = 0;
        s.price = f64::NAN;
        s.currency = " eur ".into();
        s.remind = Some(900);
        let s = s.normalized();
        assert_eq!((s.every, s.price, s.currency.as_str(), s.remind), (1, 0.0, "EUR", Some(60)));
        let mut s = s;
        s.currency = "dollars".into();
        s.price = 15.499;
        let s = s.normalized();
        assert_eq!((s.currency.as_str(), s.price), ("USD", 15.5));
    }
}
