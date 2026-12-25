//! The exchange rates behind the totals. They are kept fresh only while the widget is in use and an
//! active subscription is paid in another currency than the one of the totals.

use zuno_core::widgets::{
    WidgetKind,
    subs::{Options, Subscription},
};
use zuno_shell::gpui::{App, Global, SharedString, Task};
use zuno_ui::i18n::t;

use crate::{
    app::{Input, Inputs},
    state::{Changes, Store},
    widgets::{exchange, live},
};

#[derive(Default)]
struct Watch(Option<Task<()>>);

impl Global for Watch {}

/// Something to convert, whether or not the widget is placed.
fn mixed(cx: &App) -> bool {
    Store::of(cx).config.subscriptions().is_some_and(|(entries, options)| !options.foreign(entries).is_empty())
}

/// Called at start and after every config change, before the surfaces count again.
pub fn sync(cx: &mut App) {
    if !(Store::of(cx).config.widget_active(WidgetKind::Subscriptions) && mixed(cx)) {
        if cx.has_global::<Watch>() {
            cx.set_global(Watch(None));
        }
        return;
    }
    look(cx);
    if cx.default_global::<Watch>().0.is_none() {
        // Reads a clock twice an hour: a card can stay on the desktop for days.
        let task = cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(exchange::RETRY).await;
                cx.update(exchange::keep_fresh);
            }
        });
        cx.set_global(Watch(Some(task)));
    }
}

/// Gets the rates if there is something to convert (the settings also show totals without a widget).
pub fn look(cx: &mut App) {
    if mixed(cx) {
        exchange::load(cx);
        exchange::keep_fresh(cx);
    }
}

/// The rates are being asked for, or the answer is in and the totals are counted again.
pub fn changed(answered: bool, cx: &mut App) {
    if !mixed(cx) {
        return;
    }
    if answered {
        cx.global::<Inputs>().send(Input::StoreEdited(Changes { catalog: true, ..Changes::default() }));
    } else {
        live::changed(WidgetKind::Subscriptions, cx);
    }
}

/// The rates the totals use, or why some prices are left out; `None` when nothing is converted.
/// The flag is true for a problem.
pub fn note(entries: &[Subscription], options: &Options, cx: &App) -> Option<(SharedString, bool)> {
    let foreign = options.foreign(entries);
    if foreign.is_empty() {
        return None;
    }
    let to = &options.currency;
    let text = exchange::rates(cx).and_then(|rates| {
        let pairs = pairs(&foreign, to, |from| rates.convert(1.0, from, to))?;
        Some(format!("{pairs} \u{b7} {}", rates.date))
    });
    match text {
        Some(text) => Some((text.into(), false)),
        None if exchange::asking(cx) => Some((t(cx, "exchange.loading"), false)),
        None => Some((t(cx, "subs.rates.missing"), true)),
    }
}

/// "1 USD = CL$1,014 · 1 EUR = CL$1,190", `one` being the worth of one unit; `None` when a
/// currency has none.
fn pairs(foreign: &[String], to: &str, one: impl Fn(&str) -> Option<f64>) -> Option<String> {
    let pairs: Option<Vec<String>> = foreign.iter().map(|from| Some(exchange::pair(from, to, one(from)?))).collect();
    Some(pairs?.join(" \u{b7} "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_converted_currency_is_named() {
        let one = |code: &str| [("ARS", 0.625), ("USD", 1000.0)].iter().find(|(c, _)| *c == code).map(|(_, v)| *v);
        let codes = |list: [&str; 2]| list.map(String::from);
        assert_eq!(pairs(&codes(["ARS", "USD"]), "CLP", one).unwrap(), "1 ARS = CL$0.63 \u{b7} 1 USD = CL$1,000");
        assert_eq!(pairs(&codes(["EUR", "USD"]), "CLP", one), None);
    }
}
