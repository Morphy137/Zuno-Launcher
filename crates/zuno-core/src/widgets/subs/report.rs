//! What the surfaces draw: the shown subscriptions with their next charge, this month's charges
//! (the calendar, paid and left) and the next 30 days (the runway). Built when a surface shows, from
//! the stored entries and today's date; nothing here ticks.

use serde::Serialize;

use super::{Category, Options, Subscription, presets};
use crate::{
    catalog::CatalogApp,
    rates::Rates,
    widgets::{Date, days_in_month},
};

/// Days the runway looks ahead, today included.
pub const RUNWAY_DAYS: i64 = 30;

/// One subscription as a surface shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub name: String,
    pub plan: String,
    /// `preset:<id>` or an image path.
    pub logo: Option<String>,
    /// The icon of the catalog app it borrows, when it has no logo.
    pub icon: Option<String>,
    pub price: f64,
    pub currency: String,
    /// The price in the totals currency; `None` leaves it out of the totals (no exchange rate).
    pub worth: Option<f64>,
    pub next: Date,
    /// Days until the next charge (0: today).
    pub days: i64,
    /// Elapsed part of the current cycle, 0..1.
    pub progress: f32,
    pub trial: bool,
    pub category: Category,
}

/// A charge on a day, naming its [`Row`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Charge {
    pub date: Date,
    pub row: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Data {
    pub today: Date,
    pub options: Options,
    /// Active, shown subscriptions, nearest charge first.
    pub rows: Vec<Row>,
    /// This calendar month's charges, by day.
    pub month: Vec<Charge>,
    /// The charges of the next [`RUNWAY_DAYS`] days, by day.
    pub runway: Vec<Charge>,
    /// What the runway's charges add up to, in the totals currency.
    pub upcoming: f64,
    /// Charged this month before today, in the totals currency.
    pub paid: f64,
    /// Still to charge this month (today included), in the totals currency.
    pub left: f64,
    /// The monthly total, in the totals currency.
    pub monthly: f64,
    /// A year's cost, in the totals currency.
    pub yearly: f64,
    /// The totals hold converted prices, so they are approximate.
    pub converted: bool,
}

impl Data {
    pub fn build(
        entries: &[Subscription],
        options: &Options,
        apps: &[CatalogApp],
        today: Date,
        rates: Option<&Rates>,
    ) -> Self {
        let mut shown: Vec<(&Subscription, Date)> =
            entries.iter().filter(|e| e.active() && e.show).map(|e| (e, e.next_renewal(today))).collect();
        shown.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase())));
        let rows: Vec<Row> = shown
            .iter()
            .map(|(e, next)| {
                let icon = e.app.as_ref().and_then(|id| apps.iter().find(|a| &a.id == id)).and_then(|a| a.icon.clone());
                Row {
                    id: e.id.clone(),
                    name: e.name.clone(),
                    plan: e.plan.clone(),
                    logo: e.logo.clone(),
                    icon,
                    price: e.price,
                    currency: e.currency.clone(),
                    worth: options.in_totals(e.price, &e.currency, rates),
                    next: *next,
                    days: next.ordinal() - today.ordinal(),
                    progress: e.cycle_progress(today),
                    trial: e.trial,
                    category: e.category,
                }
            })
            .collect();
        let first = Date { day: 1, ..today };
        let last = Date { day: days_in_month(today.year, today.month), ..today };
        let horizon = today.add_days(RUNWAY_DAYS - 1);
        let (mut month, mut runway) = (Vec::new(), Vec::new());
        for (row, (entry, _)) in shown.iter().enumerate() {
            month.extend(entry.occurrences(first, last).into_iter().map(|date| Charge { date, row }));
            runway.extend(entry.occurrences(today, horizon).into_iter().map(|date| Charge { date, row }));
        }
        month.sort_by_key(|c| (c.date, c.row));
        runway.sort_by_key(|c| (c.date, c.row));
        let sum = |charges: &[Charge], keep: &dyn Fn(&Charge) -> bool| -> f64 {
            charges.iter().filter(|c| keep(c)).filter_map(|c| rows[c.row].worth).sum()
        };
        let upcoming = sum(&runway, &|_| true);
        let paid = sum(&month, &|c| c.date < today);
        let left = sum(&month, &|c| c.date >= today);
        let cost = |of: fn(&Subscription) -> f64| -> f64 {
            shown.iter().filter_map(|(e, _)| options.in_totals(of(e), &e.currency, rates)).sum()
        };
        let monthly = if options.yearly_as_monthly { cost(Subscription::monthly_cost) } else { paid + left };
        let yearly = cost(Subscription::yearly_cost);
        let converted = rows.iter().any(|r| r.worth.is_some() && r.currency != options.currency);
        Self { today, options: options.clone(), rows, month, runway, upcoming, paid, left, monthly, yearly, converted }
    }

    /// The nearest charge.
    pub fn next(&self) -> Option<&Row> {
        self.rows.first()
    }

    /// A charge `days` away is marked amber.
    pub fn soon(&self, days: i64) -> bool {
        days <= i64::from(self.options.highlight)
    }

    /// The charges of one day of this month.
    pub fn on(&self, date: Date) -> impl Iterator<Item = &Charge> {
        self.month.iter().filter(move |c| c.date == date)
    }

    /// The first day of the month in a Monday-first grid: weekday of the 1st, 0 is Monday.
    pub fn month_offset(&self) -> usize {
        Date { day: 1, ..self.today }.weekday() as usize
    }

    pub fn month_days(&self) -> u32 {
        days_in_month(self.today.year, self.today.month)
    }

    /// The preset a row's logo names.
    pub fn preset(row: &Row) -> Option<&'static presets::Preset> {
        row.logo.as_deref().and_then(presets::of_logo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::subs::Repeat;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn sub(id: &str, date: &str, price: f64) -> Subscription {
        Subscription { id: id.into(), name: id.into(), price, ..Subscription::blank(d(date)) }
    }

    /// The designed December: seven monthly subscriptions, $88.46 in all, $22.99 paid by the 10th.
    fn december() -> Data {
        let entries = [
            sub("icloud", "2026-01-01", 2.99),
            sub("chatgpt", "2026-01-05", 20.0),
            sub("netflix", "2026-01-13", 15.49),
            sub("claude", "2026-01-15", 20.0),
            sub("youtube", "2026-01-18", 13.99),
            sub("spotify", "2026-01-22", 11.99),
            sub("github", "2026-01-28", 4.0),
        ];
        Data::build(&entries, &Options::default(), &[], d("2026-12-10"), None)
    }

    #[test]
    fn the_month_adds_up_as_designed() {
        let data = december();
        assert_eq!(data.next().map(|r| (r.id.as_str(), r.days)), Some(("netflix", 3)));
        assert!((data.paid - 22.99).abs() < 1e-9, "{}", data.paid);
        assert!((data.left - 65.47).abs() < 1e-9, "{}", data.left);
        assert!((data.monthly - 88.46).abs() < 1e-9);
        assert!((data.yearly - 1061.52).abs() < 1e-6);
        assert_eq!(data.month.len(), 7);
        // December 2026 starts on a Tuesday.
        assert_eq!(data.month_offset(), 1);
        assert_eq!(data.month_days(), 31);
    }

    #[test]
    fn the_runway_covers_thirty_days_from_today() {
        let data = december();
        let days: Vec<i64> = data.runway.iter().map(|c| c.date.ordinal() - data.today.ordinal()).collect();
        // Netflix, Claude, YouTube, Spotify, GitHub in December and iCloud on Jan 1; ChatGPT (Jan 5) is day 26.
        assert_eq!(days, [3, 5, 8, 12, 18, 22, 26]);
        assert!(data.runway.iter().all(|c| c.date <= d("2027-01-08")));
        assert!((data.upcoming - 88.46).abs() < 1e-9, "{}", data.upcoming);
    }

    #[test]
    fn paused_hidden_and_entries_without_a_rate_stay_out() {
        let mut paused = sub("a", "2026-01-12", 10.0);
        paused.paused = true;
        let mut hidden = sub("b", "2026-01-12", 10.0);
        hidden.show = false;
        let mut euro = sub("c", "2026-01-12", 10.0);
        euro.currency = "EUR".into();
        let data = Data::build(&[paused, hidden, euro], &Options::default(), &[], d("2026-12-10"), None);
        assert_eq!(data.rows.len(), 1);
        assert_eq!((data.paid, data.left, data.monthly, data.converted), (0.0, 0.0, 0.0, false));
    }

    #[test]
    fn totals_convert_the_other_currencies() {
        let rates =
            serde_json::from_str(r#"{"date":"2026-12-10","perUsd":{"CLP":1000,"ARS":1600},"fetched":0}"#).unwrap();
        let with = |id: &str, date: &str, price: f64, currency: &str| Subscription {
            currency: currency.into(),
            ..sub(id, date, price)
        };
        let entries = [
            with("a", "2026-01-05", 5_000.0, "CLP"),
            with("b", "2026-01-15", 10.0, "USD"),
            with("c", "2026-01-20", 1_600.0, "ARS"),
            with("d", "2026-01-21", 9.0, "EUR"),
        ];
        let options = Options { currency: "CLP".into(), ..Options::default() };
        let data = Data::build(&entries, &options, &[], d("2026-12-10"), Some(&rates));
        assert_eq!((data.paid, data.left, data.monthly), (5_000.0, 11_000.0, 16_000.0));
        assert_eq!((data.yearly, data.upcoming, data.converted), (192_000.0, 16_000.0, true));
        let worth: Vec<_> = data.rows.iter().map(|r| r.worth).collect();
        assert_eq!(worth, [Some(10_000.0), Some(1_000.0), None, Some(5_000.0)]);
        assert_eq!(options.foreign(&entries), ["ARS", "EUR", "USD"]);
        assert_eq!(options.monthly_total(&entries, Some(&rates)), 16_000.0);
    }

    #[test]
    fn yearly_plans_follow_the_option() {
        let mut yearly = sub("y", "2026-12-20", 120.0);
        yearly.repeat = Repeat::Yearly;
        let mut options = Options::default();
        let spread = Data::build(std::slice::from_ref(&yearly), &options, &[], d("2026-12-10"), None);
        assert!((spread.monthly - 10.0).abs() < 1e-9);
        options.yearly_as_monthly = false;
        let real = Data::build(&[yearly], &options, &[], d("2026-12-10"), None);
        assert!((real.monthly - 120.0).abs() < 1e-9, "the month's real charges");
    }
}
