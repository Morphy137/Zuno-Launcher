//! Numbers as the cards print them. Amounts come in USD, the currency of the price table, and are
//! printed in the one chosen in the settings.

use zuno_core::{
    agent_usage::report::Totals,
    money::{decimals, symbol, with_places},
};

use super::currency::{self, Shown};

/// A partial sum is a lower bound, not the cost of the unpriced tokens.
pub fn cost(totals: &Totals) -> String {
    cost_in(totals, &currency::shown())
}

/// [`cost`] for narrow places: hundreds of thousands go in short, `CL$287K`.
pub fn cost_short(totals: &Totals) -> String {
    cost_short_in(totals, &currency::shown())
}

fn cost_short_in(totals: &Totals, shown: &Shown) -> String {
    let value = totals.cost * shown.rate;
    if !(100_000.0..999_999.5).contains(&value) {
        return cost_in(totals, shown);
    }
    let (sign, thousands) =
        if totals.unpriced_tokens == 0 { ("", (value / 1e3).round()) } else { ("≥", (value / 1e3).floor()) };
    format!("{sign}{}{thousands}K", symbol(&shown.code))
}

fn cost_in(totals: &Totals, shown: &Shown) -> String {
    if totals.unpriced_tokens == 0 {
        return money_in(totals.cost, shown);
    }
    if totals.cost <= 0.0 {
        return "—".into();
    }
    let value = totals.cost * shown.rate;
    let least = least(&shown.code);
    if value < least {
        return format!("> {}0", symbol(&shown.code));
    }
    // Down to the last digit that is printed.
    let unit = match value {
        _ if value >= 1e6 => 10f64.powf(value.log10().floor() - 2.0),
        _ if value >= 100.0 => 1.0,
        _ => least,
    };
    // Dividing alone can undercount exact cents, e.g. 1.15 / 0.01 is slightly below 115.
    let nearest = (value / unit).round();
    let steps = if nearest * unit > value * (1.0 + 1e-12) { nearest - 1.0 } else { nearest };
    format!("≥{}", amount(steps * unit, &shown.code))
}

pub fn percent(value: f64) -> String {
    let value = value.clamp(0.0, 100.0);
    if value > 0.0 && value < 1.0 {
        "<1%".into()
    } else if value > 99.0 && value < 100.0 {
        ">99%".into()
    } else {
        format!("{value:.0}%")
    }
}

pub fn duration(seconds: i64) -> String {
    let minutes = seconds.max(0) / 60;
    match minutes {
        0 => "<1m".into(),
        1..60 => format!("{minutes}m"),
        60..1440 if minutes % 60 == 0 => format!("{}h", minutes / 60),
        60..1440 => format!("{}h {}m", minutes / 60, minutes % 60),
        _ if minutes / 60 % 24 == 0 => format!("{}d", minutes / 1440),
        _ => format!("{}d {}h", minutes / 1440, minutes / 60 % 24),
    }
}

/// Dollars in the currency shown: `$4.20`, `$318`, `$1,204`, `CL$59,498`, `AR$1.96M`.
pub fn money(dollars: f64) -> String {
    money_in(dollars, &currency::shown())
}

fn money_in(dollars: f64, shown: &Shown) -> String {
    // An empty sum of floats is -0.0, which would print as `$-0.00`.
    let value = (dollars * shown.rate).max(0.0) + 0.0;
    let least = least(&shown.code);
    if value > 0.0 && value < least / 2.0 {
        return format!("<{}{least}", symbol(&shown.code));
    }
    amount(value, &shown.code)
}

/// The smallest amount printed of a currency.
fn least(code: &str) -> f64 {
    if decimals(code) == 0 { 1.0 } else { 0.01 }
}

fn amount(value: f64, code: &str) -> String {
    if value >= 999_999.5 {
        format!("{}{}", symbol(code), tokens(value.round() as u64))
    } else {
        with_places(value, code, if value < 100.0 { decimals(code) } else { 0 })
    }
}

/// An amount of the currency shown on an axis whose lines are `step` apart; the country is left
/// out: `$40`, `$2.50`, `$50K`.
pub fn money_axis(value: f64, step: f64) -> String {
    let symbol = symbol(&currency::shown().code);
    let symbol = symbol.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    if step.fract() > 0.0 { format!("{symbol}{value:.2}") } else { format!("{symbol}{}", axis(value)) }
}

/// `950`, `156K`, `1.24M`, `71.9M`, `1.44B`.
pub fn tokens(count: u64) -> String {
    let value = count as f64;
    let scaled = |unit: f64, suffix: &str| {
        let v = value / unit;
        let digits = if v < 10.0 {
            2
        } else if v < 100.0 {
            1
        } else {
            0
        };
        format!("{v:.digits$}{suffix}")
    };
    match count {
        0..1_000 => count.to_string(),
        1_000..999_500 => format!("{:.0}K", value / 1e3),
        999_500..999_500_000 => scaled(1e6, "M"),
        _ => scaled(1e9, "B"),
    }
}

/// A round token count for an axis: `50M`, `2.5M`, `800K`.
pub fn axis(value: f64) -> String {
    let (unit, suffix) = match value {
        _ if value >= 1e9 => (1e9, "B"),
        _ if value >= 1e6 => (1e6, "M"),
        _ if value >= 1e3 => (1e3, "K"),
        _ => (1.0, ""),
    };
    let text = format!("{:.2}", value / unit);
    format!("{}{suffix}", text.trim_end_matches('0').trim_end_matches('.'))
}

/// Change against the previous period in whole percent; `None` without one to compare to.
pub fn delta(now: f64, previous: f64) -> Option<i64> {
    (previous > 0.0).then(|| ((now - previous) / previous * 100.0).round() as i64)
}

/// Day of the month of a day counted from 1970-01-01.
pub fn day_of_month(ordinal: i64) -> u32 {
    let doe = (ordinal + 719_468).rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    (doy - (153 * mp + 2) / 5 + 1) as u32
}

/// A round gridline step so that four of them reach past `max`.
pub fn grid_step(max: f64) -> f64 {
    let raw = (max / 4.0).max(0.25);
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(|m| m * magnitude >= raw).unwrap_or(10.0);
    step * magnitude
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_and_partial_cost_labels() {
        let mut totals = Totals { unpriced_tokens: 42, ..Totals::default() };
        assert_eq!(cost(&totals), "—");
        totals.cost = 1.50;
        assert_eq!(cost(&totals), "≥$1.50");
        assert_eq!(money(0.001), "<$0.01");
        assert_eq!(duration(3600), "1h");
        assert_eq!(duration(59), "<1m");
        assert_eq!(duration(86400 + 3600), "1d 1h");
        assert_eq!(percent(99.7), ">99%");
        assert_eq!(percent(100.0), "100%");
    }

    #[test]
    fn partial_cost_never_rounds_up() {
        for (amount, expected) in [
            (0.009, "> $0"),
            (0.01, "≥$0.01"),
            (1.15, "≥$1.15"),
            (1.159, "≥$1.15"),
            (99.999, "≥$99.99"),
            (100.99, "≥$100"),
            (1234.99, "≥$1,234"),
        ] {
            assert_eq!(cost(&Totals { unpriced_tokens: 1, cost: amount, ..Default::default() }), expected);
        }
        assert_eq!(cost(&Totals { cost: 1.159, ..Default::default() }), "$1.16");
    }

    #[test]
    fn amounts_in_another_currency_are_converted_and_stay_short() {
        let clp = Shown { code: "CLP".into(), rate: 1000.0 };
        let ars = Shown { code: "ARS".into(), rate: 1630.0 };
        let eur = Shown { code: "EUR".into(), rate: 0.93 };
        assert_eq!(money_in(82.42, &clp), "CL$82,420");
        assert_eq!(money_in(0.0, &clp), "CL$0");
        assert_eq!(money_in(0.0004, &clp), "<CL$1");
        assert_eq!(money_in(0.05, &ars), "AR$81.50");
        assert_eq!(money_in(1204.0, &ars), "AR$1.96M");
        assert_eq!(money_in(4.0, &eur), "€3.72");
        let partial = |cost, shown| cost_in(&Totals { unpriced_tokens: 1, cost, ..Default::default() }, shown);
        let short = |cost| cost_short_in(&Totals { cost, ..Default::default() }, &clp);
        assert_eq!([82.42, 287.079, 1204.0].map(short), ["CL$82,420", "CL$287K", "CL$1.20M"]);
        assert_eq!(partial(0.0154, &clp), "≥CL$15");
        assert_eq!(partial(0.0004, &clp), "> CL$0");
        assert_eq!(partial(1204.0, &ars), "≥AR$1.96M");
        assert_eq!(partial(1209.0, &ars), "≥AR$1.97M");
    }

    #[test]
    fn money_and_tokens_stay_short() {
        assert_eq!(money(4.2), "$4.20");
        assert_eq!(money(std::iter::empty::<f64>().sum()), "$0.00");
        assert_eq!(money(318.4), "$318");
        assert_eq!(money(12_040.0), "$12,040");
        assert_eq!(tokens(950), "950");
        assert_eq!(tokens(156_200), "156K");
        assert_eq!(tokens(1_240_000), "1.24M");
        assert_eq!(tokens(71_900_000), "71.9M");
        assert_eq!(tokens(1_435_000_000), "1.44B");
        assert_eq!([50e6, 2.5e6, 8e5, 1e9, 40.0].map(axis), ["50M", "2.5M", "800K", "1B", "40"]);
        assert_eq!(delta(112.0, 100.0), Some(12));
        assert_eq!(delta(1.0, 0.0), None);
        // 2026-12-11 and 2028-02-29.
        assert_eq!(day_of_month(20_798), 11);
        assert_eq!(day_of_month(21_243), 29);
        assert_eq!(grid_step(18.4), 5.0);
        assert_eq!(grid_step(0.0), 0.25);
        assert_eq!(grid_step(310.0), 100.0);
    }
}
