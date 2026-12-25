//! Subscriptions: upcoming charges first. The pieces every surface shares live here (logo tile,
//! the month as a bar, texts); the panel card is in [`panel`], the desktop card in [`card`], the folded
//! panel's icon in [`rail`], the dock well and calendar in [`dock`], reminders in [`alerts`].
//! Days are counted when a surface builds its view, so nothing ticks while hidden.

pub mod alerts;
pub mod card;
pub mod dock;
pub mod panel;
pub mod rail;
pub mod rates;

use std::path::{Path, PathBuf};

use crate::picture::{self, Fit};
use zuno_core::widgets::{
    Date,
    subs::{
        Data, Row, money,
        presets::{self, Mark},
    },
};
use zuno_shell::gpui::{
    self, AnyElement, App, ElementId, FontWeight, Hsla, IntoElement, ObjectFit, ParentElement as _, SharedString,
    Styled as _, StyledImage as _, Window, div, img, prelude::FluentBuilder as _, relative, rgb,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, ItemKind},
    i18n::{plural, t, t_with},
    motion::{Swap, Transition, animate, rows},
    theme::hsla,
};

use super::super::Spec;
#[cfg(feature = "agent-usage")]
pub use super::gauge::ring;
use crate::app::{HubRequest, Input, Inputs};

pub const SPEC: Spec = Spec { key: "subscriptions", label: "widgets.kind.subscriptions", glyph: "calendar" };

/// "Today", "Tomorrow" or "in N days".
pub fn renewal(days: i64, cx: &App) -> SharedString {
    let (key, count) = zuno_core::hub::renewal_label(days);
    plural(cx, key, count, &[])
}

/// "5d"; "Today" on the day itself.
pub fn short_days(days: i64, cx: &App) -> SharedString {
    if days <= 0 {
        t(cx, "widgets.subscriptions.today")
    } else {
        plural(cx, "widgets.subscriptions.short", days as u64, &[])
    }
}

/// Opens the widget's settings on a subscription (`Some`) or on a new one (`None`).
pub fn open_editor(cx: &App, id: Option<String>) {
    cx.global::<Inputs>().send(Input::Hub(HubRequest::EditSubscription(id)));
}

pub fn price(row: &Row) -> String {
    money::format(row.price, &row.currency)
}

/// Prices or totals longer than `$999.99`, which need wider columns.
pub fn has_long_amounts(data: &Data) -> bool {
    let long = |text: String| text.chars().count() > 7;
    data.rows.iter().any(|row| long(price(row))) || long(monthly(data, data.monthly))
}

/// A total in the totals currency.
pub fn total(data: &Data, amount: f64) -> String {
    money::format(amount, &data.options.currency)
}

/// The monthly total, "≈" telling that it holds converted prices.
pub fn monthly(data: &Data, amount: f64) -> String {
    approximate(total(data, amount), data.converted)
}

pub fn approximate(amount: String, converted: bool) -> String {
    if converted { format!("\u{2248}\u{202f}{amount}") } else { amount }
}

pub fn month_long(cx: &App, month: u32) -> SharedString {
    t(cx, &format!("subs.month.{month}"))
}

pub fn month_short(cx: &App, month: u32) -> SharedString {
    t(cx, &format!("games.month.{month}"))
}

/// "Sun, Dec 13".
pub fn date_text(cx: &App, date: Date) -> SharedString {
    let weekday = t(cx, &format!("games.weekday.{}", date.weekday()));
    t_with(cx, "subs.dateLong", &[("weekday", &weekday), ("month", &month_short(cx, date.month)), ("day", &date.day)])
}

/// "Tue, Dec 15 · Pro", the plan left out when it is empty.
pub fn detail(cx: &App, row: &Row) -> SharedString {
    let date = date_text(cx, row.next);
    let mut text = date.to_string();
    if !row.plan.is_empty() {
        text = format!("{text} · {}", row.plan);
    }
    if row.trial {
        text = format!("{text} · {}", t(cx, "subs.trial"));
    }
    text.into()
}

/// The amber of a charge within the highlight window.
pub fn amber(theme: &Theme) -> Hsla {
    hsla(theme.tokens().colors.warning)
}

fn initial(name: &str) -> String {
    name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

/// A subscription's logo on its circular tile: the catalog's, the picked image, an installed app's
/// icon or the first letter.
pub fn logo(theme: &Theme, row: &Row, size: f32) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let tile =
        || div().flex_none().size(s(size)).rounded_full().overflow_hidden().flex().items_center().justify_center();
    if let Some(preset) = Data::preset(row) {
        let tile = tile().bg(rgb(preset.tile)).shadow(vec![theme.ring(c.card_stroke)]);
        return match preset.mark {
            Mark::Svg(file) => {
                let mark = s(size * 0.62);
                let path = presets::asset_path(file);
                let source = match presets::asset(&path) {
                    Some(svg) => picture::embedded(path, svg, gpui::size(mark, mark), Fit::Contain),
                    None => path.into(),
                };
                tile.child(img(source).size(mark).object_fit(ObjectFit::Contain)).into_any_element()
            }
            Mark::Text(text) => tile
                .text_size(s(size * if text.len() > 2 { 0.26 } else { 0.38 }))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(preset.ink))
                .child(text)
                .into_any_element(),
        };
    }
    if let Some(path) = row.logo.as_ref().map(PathBuf::from).filter(|p| picture::is_file(p)) {
        return tile()
            .bg(hsla(c.card_solid))
            .shadow(vec![theme.ring(c.card_stroke)])
            // Rounded itself: the tile's `overflow_hidden` clips to a rectangle, not its corners.
            .child(
                img(picture::file(&path, gpui::size(s(size), s(size)), Fit::Cover))
                    .size(s(size))
                    .rounded_full()
                    .object_fit(ObjectFit::Cover),
            )
            .into_any_element();
    }
    if let Some(icon) = &row.icon {
        return div()
            .flex_none()
            .size(s(size))
            .rounded_full()
            .child(AppIcon::new(ItemKind::App, Some(icon.clone().into())).size(size).circular(true))
            .into_any_element();
    }
    tile()
        .bg(theme.gradient(&theme.tokens().gradients.accent))
        .text_size(s(size * 0.42))
        .font_weight(theme.semibold())
        .text_color(hsla(c.text_on_accent))
        .child(initial(&row.name))
        .into_any_element()
}

/// `amount` as it is written while it counts to a new value; `id` names its place.
pub fn counting(
    id: impl Into<ElementId>,
    amount: f64,
    write: impl Fn(f64) -> String,
    window: &mut Window,
    cx: &mut App,
) -> SharedString {
    let shown = f64::from(animate(id, amount as f32, Transition::data(cx), window, cx));
    // At rest the exact amount, which an `f32` rounds.
    write(if shown as f32 == amount as f32 { amount } else { shown }).into()
}

/// Moves `content` with a [`Swap`]: the old one leaves upwards, the new one comes from below.
fn rising<T>(swap: &Swap<T>, theme: &Theme, content: AnyElement) -> AnyElement {
    let way = if swap.leaving { -6.0 } else { 8.0 };
    div()
        .relative()
        .top(theme.px(way * (1.0 - swap.opacity)))
        .w_full()
        .when(swap.opacity < 1.0, |el| el.opacity(swap.opacity))
        .child(content)
        .into_any_element()
}

/// The colour a service is told by: its brand's, or one of the theme's accent hues for the ones
/// without; readable on the card either way.
fn brand(theme: &Theme, row: &Row) -> Hsla {
    let c = &theme.tokens().colors;
    let card = hsla(c.card_solid);
    match Data::preset(row) {
        Some(preset) => match preset.brand().map(|color| Hsla::from(rgb(color))) {
            Some(color) if (color.l - card.l).abs() > 0.12 => color,
            _ => hsla(c.text_secondary),
        },
        // Its tile is the letter on the accent.
        None if row.icon.is_none() && !row.logo.as_ref().is_some_and(|l| picture::is_file(Path::new(l))) => {
            hsla(c.accent)
        }
        None => {
            let turn = row.name.bytes().fold(0u32, |sum, b| sum.wrapping_mul(31).wrapping_add(u32::from(b))) % 6;
            let accent = hsla(c.accent);
            Hsla { h: (accent.h + turn as f32 / 6.0).fract(), ..accent }
        }
    }
}

/// A charge of the month bar: whose it is and the part of the bar it takes.
#[derive(Clone)]
struct Part {
    row: Row,
    day: Date,
    paid: bool,
    from: f32,
    to: f32,
}

/// Narrowest part of the month bar, so a cheap service is still seen.
const NARROWEST: f32 = 0.035;

/// Where each of `prices` stands in a bar from 0 to 1.
fn shares(prices: &[f64]) -> Vec<(f32, f32)> {
    let total: f64 = prices.iter().sum();
    let widths: Vec<f32> =
        prices.iter().map(|p| if total > 0.0 { (p / total) as f32 } else { 0.0 }.max(NARROWEST)).collect();
    let all: f32 = widths.iter().sum();
    let mut at = 0.0;
    widths
        .iter()
        .map(|w| {
            let from = at;
            at += w / all;
            (from, at)
        })
        .collect()
}

/// The month as a bar in the order of its charges, each as wide as its price and in its service's
/// colour; the ones already paid fade back. `logo_size` puts the logos inside where they fit in a
/// bar `width` logical px long (0 leaves them out).
#[allow(clippy::too_many_arguments)]
pub fn month_bar(
    theme: &Theme,
    key: &str,
    data: &Data,
    (width, height): (f32, f32),
    logo_size: f32,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let charges: Vec<_> = data
        .month
        .iter()
        .filter(|charge| data.rows[charge.row].worth.is_some())
        .filter(|charge| data.options.show_paid || charge.date >= data.today)
        .collect();
    let prices: Vec<f64> = charges.iter().filter_map(|charge| data.rows[charge.row].worth).collect();
    let parts = charges
        .iter()
        .zip(shares(&prices))
        .map(|(charge, (from, to))| {
            let row = data.rows[charge.row].clone();
            let part = Part { day: charge.date, paid: charge.date < data.today, from, to, row };
            ((part.row.id.clone(), charge.date), part)
        })
        .collect();
    let drawn = rows(SharedString::from(format!("subs-month:{key}")), parts, window, cx);
    let move_to = Transition::data(cx);
    let c = &theme.tokens().colors;
    let empty = drawn.is_empty();
    let radius = theme.px((height / 2.0).min(6.0));
    let segments: Vec<AnyElement> = drawn
        .into_iter()
        .map(|part| {
            let Part { row, day, paid, from, to } = &part.item;
            let id = |what: &str| SharedString::from(format!("subs-month:{key}:{what}:{}:{}", row.id, day.ordinal()));
            let from = animate(id("from"), *from, move_to, window, cx);
            let to = animate(id("to"), *to, move_to, window, cx);
            let live = animate(id("live"), if *paid { 0.0 } else { 1.0 }, move_to, window, cx);
            let fits = logo_size > 0.0 && (to - from) * width >= logo_size + 6.0;
            div()
                .absolute()
                .top_0()
                .left(relative(from))
                .w(relative(to - from))
                .h_full()
                .px(theme.px(1.0))
                .opacity(part.opacity)
                .child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(radius)
                        .bg(brand(theme, row).opacity(0.28 + 0.72 * live))
                        .children(fits.then(|| div().opacity(0.55 + 0.45 * live).child(logo(theme, row, logo_size)))),
                )
                .into_any_element()
        })
        .collect();
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(theme.px(height))
        .rounded(radius)
        .when(empty, |el| el.bg(hsla(c.track)))
        .children(segments)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_fills_its_bar_and_no_charge_disappears() {
        let parts = shares(&[1.0, 98.0, 1.0]);
        assert_eq!(parts[0].0, 0.0);
        assert!((parts[2].1 - 1.0).abs() < 1e-5);
        assert!(parts.iter().all(|(from, to)| to - from > 0.03));
        assert!(parts.windows(2).all(|w| w[0].1 == w[1].0));
        // Free trials only: equal parts instead of a division by zero.
        let free = shares(&[0.0, 0.0]);
        assert_eq!(free[0], (0.0, 0.5));
        assert!(shares(&[]).is_empty());
    }
}
