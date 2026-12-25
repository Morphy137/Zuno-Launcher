//! The day's exchange rates, shared by the widgets that show amounts. Nothing is read or asked until
//! one of them has something to convert.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use zuno_core::{money, rates::Rates};
use zuno_shell::gpui::{App, AppContext as _, Global};

/// Between two tries when the rates could not be had.
pub const RETRY: Duration = Duration::from_secs(1800);

#[derive(Default)]
struct Exchange {
    rates: Option<Rates>,
    /// The file of the last run was looked for.
    loaded: bool,
    asking: bool,
    tried: Option<Instant>,
    failed: bool,
}

impl Global for Exchange {}

/// Unix seconds.
fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub fn rates(cx: &App) -> Option<&Rates> {
    cx.try_global::<Exchange>()?.rates.as_ref()
}

pub fn asking(cx: &App) -> bool {
    cx.try_global::<Exchange>().is_some_and(|e| e.asking)
}

/// The last try got nothing.
#[cfg_attr(not(feature = "agent-usage"), allow(dead_code))]
pub fn failed(cx: &App) -> bool {
    cx.try_global::<Exchange>().is_some_and(|e| e.failed)
}

/// Reads the rates kept by the last run, once.
pub fn load(cx: &mut App) {
    let exchange = cx.default_global::<Exchange>();
    if !std::mem::replace(&mut exchange.loaded, true) && exchange.rates.is_none() {
        exchange.rates = Rates::file().and_then(|file| Rates::load(&file));
    }
}

/// Asks for the day's rates when the ones at hand are old.
pub fn keep_fresh(cx: &mut App) {
    let exchange = cx.default_global::<Exchange>();
    let old = exchange.rates.as_ref().is_none_or(|r| r.is_stale(now()));
    if old && exchange.tried.is_none_or(|at| at.elapsed() >= RETRY) {
        ask(cx);
    }
}

pub fn ask(cx: &mut App) {
    let exchange = cx.default_global::<Exchange>();
    if std::mem::replace(&mut exchange.asking, true) {
        return;
    }
    exchange.tried = Some(Instant::now());
    exchange.failed = false;
    changed(false, cx);
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async {
            let rates = Rates::fetch(now())?;
            if let Some(file) = Rates::file() {
                rates.save(&file);
            }
            Some(rates)
        });
        let rates = read.await;
        cx.update(|cx| {
            let exchange = cx.default_global::<Exchange>();
            exchange.asking = false;
            exchange.failed = rates.is_none();
            if rates.is_some() {
                exchange.rates = rates;
            }
            changed(true, cx);
        });
    })
    .detach();
}

/// Tells the widgets that the rates are being asked for, or that the answer (or none) is in.
fn changed(answered: bool, cx: &mut App) {
    #[cfg(feature = "agent-usage")]
    super::kinds::agent_usage::currency::rates_changed(answered, cx);
    super::kinds::subscriptions::rates::changed(answered, cx);
}

/// "1 USD = CL$1,014": what one unit of `from` is worth in `to`.
pub fn pair(from: &str, to: &str, rate: f64) -> String {
    let places = if rate >= 100.0 {
        money::decimals(to)
    } else if rate >= 1.0 || rate <= 0.0 {
        2
    } else {
        // Two digits that say something: one Chilean peso is $0.00099.
        (-rate.log10()).ceil() as usize + 1
    };
    format!("1 {from} = {}", money::with_places(rate, to, places))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_keeps_the_digits_that_matter() {
        assert_eq!(pair("USD", "CLP", 1013.6), "1 USD = CL$1,014");
        assert_eq!(pair("USD", "MXN", 19.845), "1 USD = MX$19.85");
        assert_eq!(pair("USD", "EUR", 0.934), "1 USD = \u{20ac}0.93");
        assert_eq!(pair("ARS", "CLP", 0.6218), "1 ARS = CL$0.62");
        assert_eq!(pair("CLP", "USD", 0.000_986_6), "1 CLP = $0.00099");
    }
}
