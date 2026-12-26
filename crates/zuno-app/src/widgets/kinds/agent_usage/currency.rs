//! The currency the amounts are shown in. Everything is summed in US dollars, the currency of the
//! price table, and converted only when it is printed, with the day's exchange rate.

use std::sync::RwLock;

use zuno_core::widgets::{AgentUsageSettings, WidgetKind};
use zuno_shell::gpui::{App, Global};

use crate::{
    hub,
    state::Store,
    widgets::{exchange, live},
};

/// What amounts are printed in now.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub code: String,
    /// Units for one dollar.
    pub rate: f64,
}

impl Shown {
    fn dollars() -> Self {
        Self { code: "USD".into(), rate: 1.0 }
    }
}

/// Global rather than handed around: every figure, tooltip and notification prints through it.
static SHOWN: RwLock<Option<Shown>> = RwLock::new(None);

pub fn shown() -> Shown {
    SHOWN.read().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(Shown::dollars)
}

/// Chosen in the settings, waiting for its rate.
#[derive(Default)]
struct Wanted(Option<String>);

impl Global for Wanted {}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Dollars,
    Loading,
    Failed,
    Rate { shown: Shown, date: String },
}

fn wanted(cx: &App) -> Option<String> {
    cx.try_global::<Wanted>().and_then(|w| w.0.clone())
}

pub fn status(cx: &App) -> Status {
    let shown = shown();
    let rates = exchange::rates(cx);
    let waiting = wanted(cx).is_some() || (rates.is_none() && uses_rates(cx));
    match rates {
        _ if waiting && exchange::asking(cx) => Status::Loading,
        _ if waiting && exchange::failed(cx) => Status::Failed,
        Some(rates) if shown.code != "USD" => Status::Rate { shown, date: rates.date.clone() },
        _ => Status::Dollars,
    }
}

/// Another widget may be the one asking for them.
fn uses_rates(cx: &App) -> bool {
    Store::of(cx).config.agent_usage().is_some_and(|settings| settings.currency != "USD")
}

/// The currency to show as chosen: the one waiting for its rate, or the one in the settings.
pub fn chosen(settings: &AgentUsageSettings, cx: &App) -> String {
    wanted(cx).filter(|_| exchange::asking(cx)).unwrap_or_else(|| settings.currency.clone())
}

fn rate(code: &str, cx: &App) -> Option<f64> {
    if code == "USD" { Some(1.0) } else { exchange::rates(cx)?.of(code) }
}

/// `amount` of `code` in dollars; `None` while its rate is unknown.
pub fn in_dollars(amount: f64, code: &str, cx: &App) -> Option<f64> {
    rate(code, cx).map(|rate| amount / rate)
}

/// Follows the settings; nothing is read or asked while amounts are in dollars.
pub fn sync(code: &str, cx: &mut App) {
    if code != "USD" {
        exchange::load(cx);
        exchange::keep_fresh(cx);
    }
    // Without a rate the dollars stay: a wrong figure would be worse.
    let next = rate(code, cx).map_or_else(Shown::dollars, |rate| Shown { code: code.to_string(), rate });
    if next != shown() {
        *SHOWN.write().unwrap_or_else(|e| e.into_inner()) = Some(next);
        live::changed(WidgetKind::AgentUsage, cx);
    }
}

/// Asks for the day's rates when the ones at hand are old.
pub fn keep_fresh(code: &str, cx: &mut App) {
    if code != "USD" {
        exchange::keep_fresh(cx);
    }
}

/// The rates are being asked for, or the answer (or none) is in.
pub fn rates_changed(answered: bool, cx: &mut App) {
    if answered {
        match wanted(cx) {
            Some(code) if rate(&code, cx).is_some() => choose(code, cx),
            _ => {
                if let Some(settings) = Store::of(cx).config.agent_usage().cloned() {
                    sync(&settings.currency, cx);
                }
            }
        }
    }
    live::changed(WidgetKind::AgentUsage, cx);
}

/// Shows amounts in `code`, once its rate is known. The daily limit follows, rounded.
pub fn choose(code: String, cx: &mut App) {
    exchange::load(cx);
    cx.set_global(Wanted(None));
    let Some(new) = rate(&code, cx) else {
        cx.set_global(Wanted(Some(code)));
        exchange::ask(cx);
        return;
    };
    let Some(settings) = Store::of(cx).config.agent_usage().cloned() else { return };
    if settings.currency == code {
        live::changed(WidgetKind::AgentUsage, cx);
        return;
    }
    // Its rate is unknown only in a config brought from another PC.
    let limit = in_dollars(settings.daily_limit, &settings.currency, cx).map(|dollars| rounded(dollars * new));
    hub::edit(cx, |config| {
        config.edit_agent_usage(|settings| {
            settings.daily_limit = limit.unwrap_or(settings.daily_limit);
            settings.currency = code;
        })
    });
}

/// Two significant digits: a limit of $10 becomes CL$10,000 and not CL$10,136.
fn rounded(value: f64) -> f64 {
    if value <= 0.0 {
        return value;
    }
    let unit = 10f64.powf(value.log10().floor() - 1.0);
    let whole = (value / unit).round() * unit;
    // Multiplying by a fraction leaves noise such as 9.900000000000002.
    (whole * 100.0).round() / 100.0
}

/// "1 USD = CL$1,014" as a line under the choice.
pub fn rate_text(shown: &Shown) -> String {
    exchange::pair("USD", &shown.code, shown.rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_converted_limit_is_a_round_amount() {
        assert_eq!(rounded(10_136.03), 10_000.0);
        assert_eq!(rounded(16_301.4), 16_000.0);
        assert_eq!(rounded(9.8657), 9.9);
        assert_eq!(rounded(198.45), 200.0);
        assert_eq!(rounded(0.0), 0.0);
    }
}
