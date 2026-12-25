//! The currency the amounts are shown in. Everything is summed in US dollars, the currency of the
//! price table, and converted only when it is printed, with the day's exchange rate.

use std::{
    sync::RwLock,
    time::{Duration, Instant},
};

use zuno_core::{
    agent_usage::store::unix_now,
    money,
    rates::Rates,
    widgets::{AgentUsageSettings, WidgetKind},
};
use zuno_shell::gpui::{App, AppContext as _, Global};

use crate::{hub, state::Store, widgets::live};

/// Between two tries when the rates could not be had.
const RETRY: Duration = Duration::from_secs(1800);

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

#[derive(Default)]
struct Exchange {
    rates: Option<Rates>,
    /// The file of the last run was looked for.
    loaded: bool,
    asking: bool,
    tried: Option<Instant>,
    failed: bool,
    /// Chosen in the settings, waiting for its rate.
    wanted: Option<String>,
}

impl Global for Exchange {}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Dollars,
    Loading,
    Failed,
    Rate { shown: Shown, date: String },
}

pub fn status(cx: &App) -> Status {
    let Some(exchange) = cx.try_global::<Exchange>() else { return Status::Dollars };
    let shown = shown();
    match &exchange.rates {
        _ if exchange.asking && (exchange.wanted.is_some() || exchange.rates.is_none()) => Status::Loading,
        _ if exchange.failed && (exchange.wanted.is_some() || exchange.rates.is_none()) => Status::Failed,
        Some(rates) if shown.code != "USD" => Status::Rate { shown, date: rates.date.clone() },
        _ => Status::Dollars,
    }
}

/// The currency to show as chosen: the one waiting for its rate, or the one in the settings.
pub fn chosen(settings: &AgentUsageSettings, cx: &App) -> String {
    let wanted = cx.try_global::<Exchange>().filter(|e| e.asking).and_then(|e| e.wanted.clone());
    wanted.unwrap_or_else(|| settings.currency.clone())
}

fn rate(code: &str, cx: &App) -> Option<f64> {
    if code == "USD" { Some(1.0) } else { cx.try_global::<Exchange>()?.rates.as_ref()?.of(code) }
}

/// `amount` of `code` in dollars; `None` while its rate is unknown.
pub fn in_dollars(amount: f64, code: &str, cx: &App) -> Option<f64> {
    rate(code, cx).map(|rate| amount / rate)
}

/// Follows the settings; nothing is read or asked while amounts are in dollars.
pub fn sync(code: &str, cx: &mut App) {
    if code != "USD" {
        load(cx);
        keep_fresh(code, cx);
    }
    // Without a rate the dollars stay: a wrong figure would be worse.
    let next = rate(code, cx).map_or_else(Shown::dollars, |rate| Shown { code: code.to_string(), rate });
    if next != shown() {
        *SHOWN.write().unwrap_or_else(|e| e.into_inner()) = Some(next);
        live::changed(WidgetKind::AgentUsage, cx);
    }
}

fn load(cx: &mut App) {
    let exchange = cx.default_global::<Exchange>();
    if !std::mem::replace(&mut exchange.loaded, true) && exchange.rates.is_none() {
        exchange.rates = Rates::file().and_then(|file| Rates::load(&file));
    }
}

/// Asks for the day's rates when the ones at hand are old.
pub fn keep_fresh(code: &str, cx: &mut App) {
    let exchange = cx.default_global::<Exchange>();
    let old = exchange.rates.as_ref().is_none_or(|r| r.is_stale(unix_now()));
    if code != "USD" && old && exchange.tried.is_none_or(|at| at.elapsed() >= RETRY) {
        ask(cx);
    }
}

fn ask(cx: &mut App) {
    let exchange = cx.default_global::<Exchange>();
    if std::mem::replace(&mut exchange.asking, true) {
        return;
    }
    exchange.tried = Some(Instant::now());
    exchange.failed = false;
    live::changed(WidgetKind::AgentUsage, cx);
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async {
            let rates = Rates::fetch(unix_now())?;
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
            match exchange.wanted.clone() {
                Some(code) if rate(&code, cx).is_some() => choose(code, cx),
                _ => {
                    if let Some(settings) = Store::of(cx).config.agent_usage().cloned() {
                        sync(&settings.currency, cx);
                    }
                }
            }
            live::changed(WidgetKind::AgentUsage, cx);
        });
    })
    .detach();
}

/// Shows amounts in `code`, once its rate is known. The daily limit follows, rounded.
pub fn choose(code: String, cx: &mut App) {
    load(cx);
    cx.default_global::<Exchange>().wanted = None;
    let Some(new) = rate(&code, cx) else {
        cx.default_global::<Exchange>().wanted = Some(code);
        ask(cx);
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
    let places = if shown.rate < 100.0 { 2 } else { money::decimals(&shown.code) };
    format!("1 USD = {}", money::with_places(shown.rate, &shown.code, places))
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

    #[test]
    fn the_rate_reads_as_an_amount() {
        let text = |code: &str, rate| rate_text(&Shown { code: code.into(), rate });
        assert_eq!(text("CLP", 1013.6), "1 USD = CL$1,014");
        assert_eq!(text("MXN", 19.845), "1 USD = MX$19.85");
        assert_eq!(text("EUR", 0.934), "1 USD = \u{20ac}0.93");
    }
}
