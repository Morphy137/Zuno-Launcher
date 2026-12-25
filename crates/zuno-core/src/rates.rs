//! Exchange rates from US dollars: one small public file a day (a CC0 dataset served by a CDN, no
//! key and nothing about the user in the request), kept on disk so a restart needs no network.
//! Nothing here runs by itself: a widget asks only while it shows another currency.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::{
    money::{CURRENCIES, RETIRED},
    net::http::{self, Request},
};

/// The second address serves the same file when the first one is down.
const SOURCES: [&str; 2] = [
    "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/usd.min.json",
    "https://latest.currency-api.pages.dev/v1/currencies/usd.min.json",
];
/// The dataset changes once a day.
const FRESH: i64 = 24 * 3600;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rates {
    /// The day they are of, `YYYY-MM-DD`.
    pub date: String,
    /// Units of each currency for one dollar.
    per_usd: BTreeMap<String, f64>,
    /// Unix seconds.
    fetched: i64,
}

impl Rates {
    /// Units of `code` for one dollar.
    pub fn of(&self, code: &str) -> Option<f64> {
        if code == "USD" { Some(1.0) } else { self.per_usd.get(code).copied().filter(|r| r.is_finite() && *r > 0.0) }
    }

    /// `amount` of `from` in `to`; `None` when a rate is missing.
    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<f64> {
        if from == to { Some(amount) } else { Some(amount / self.of(from)? * self.of(to)?) }
    }

    pub fn is_stale(&self, now: i64) -> bool {
        !(0..FRESH).contains(&(now - self.fetched))
    }

    fn parse(body: &[u8], now: i64) -> Option<Self> {
        #[derive(Deserialize)]
        struct Answer {
            date: String,
            usd: BTreeMap<String, f64>,
        }
        let answer: Answer = serde_json::from_slice(body).ok()?;
        let per_usd: BTreeMap<_, _> = CURRENCIES
            .iter()
            .chain(&RETIRED)
            .filter_map(|code| Some((code.to_string(), *answer.usd.get(&code.to_lowercase())?)))
            .filter(|(_, rate)| rate.is_finite() && *rate > 0.0)
            .collect();
        (!per_usd.is_empty()).then_some(Self { date: answer.date, per_usd, fetched: now })
    }

    /// Asks for today's rates. Blocks.
    pub fn fetch(now: i64) -> Option<Self> {
        SOURCES.iter().find_map(|url| {
            let answer = http::send(&Request::get(*url).timeout(Duration::from_secs(8))).ok()?;
            answer.is_success().then(|| Self::parse(&answer.body, now)).flatten()
        })
    }

    pub fn file() -> Option<PathBuf> {
        crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("exchange-rates.json"))
    }

    pub fn load(file: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    pub fn save(&self, file: &Path) {
        let Ok(json) = serde_json::to_vec(self) else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::fsutil::write_atomic(file, &json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_offered_currencies_are_kept() {
        let body = br#"{"date":"2026-12-25","usd":{"clp":1013.6,"ars":1630.1,"btc":0.00001,"eur":0,"usd":1}}"#;
        let rates = Rates::parse(body, 1_000).unwrap();
        assert_eq!((rates.date.as_str(), rates.of("CLP"), rates.of("ARS")), ("2026-12-25", Some(1013.6), Some(1630.1)));
        assert_eq!((rates.of("USD"), rates.of("EUR"), rates.of("BTC")), (Some(1.0), None, None));
        for body in [&b"<html>"[..], br#"{"date":"2026-12-25","usd":{}}"#, br#"{"date":"2026-12-25"}"#] {
            assert_eq!(Rates::parse(body, 0), None);
        }
    }

    #[test]
    fn amounts_go_through_the_dollar() {
        let rates = Rates::parse(br#"{"date":"2026-12-25","usd":{"clp":1000,"ars":1600,"aud":1.5}}"#, 0).unwrap();
        assert_eq!(rates.convert(10.0, "USD", "CLP"), Some(10_000.0));
        assert_eq!(rates.convert(8_000.0, "ARS", "CLP"), Some(5_000.0));
        assert_eq!(rates.convert(3.0, "AUD", "USD"), Some(2.0), "no longer offered, still converted");
        assert_eq!(rates.convert(3.0, "EUR", "EUR"), Some(3.0), "needs no rate");
        assert_eq!(rates.convert(3.0, "EUR", "USD"), None);
    }

    #[test]
    fn rates_last_a_day_and_survive_a_restart() {
        let rates = Rates::parse(br#"{"date":"2026-12-25","usd":{"mxn":19.8}}"#, 1_000).unwrap();
        assert!(!rates.is_stale(1_000 + FRESH - 1));
        assert!(rates.is_stale(1_000 + FRESH));
        assert!(rates.is_stale(999), "a clock set back");
        let file = std::env::temp_dir().join(format!("zuno-rates-{}.json", std::process::id()));
        rates.save(&file);
        assert_eq!(Rates::load(&file), Some(rates));
        let _ = std::fs::remove_file(&file);
        assert_eq!(Rates::load(&file), None);
    }
}
