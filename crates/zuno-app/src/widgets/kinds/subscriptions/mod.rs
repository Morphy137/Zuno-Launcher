//! Subscriptions: upcoming charges first. The pieces every surface shares live here (logo tile,
//! ring, bars, texts); the panel card is in [`panel`], the desktop card in [`card`], the folded
//! panel's icon in [`rail`], the dock well and calendar in [`dock`], reminders in [`alerts`].
//! Days are counted when a surface builds its view, so nothing ticks while hidden.

pub mod alerts;
pub mod card;
pub mod dock;
pub mod panel;
pub mod rail;

use std::path::PathBuf;

use crate::picture::{self, Fit};
use zuno_core::widgets::{
    Date,
    subs::{
        Data, Row, money,
        presets::{self, Mark},
    },
};
use zuno_shell::gpui::{
    self, AnyElement, App, FontWeight, Hsla, IntoElement, ObjectFit, ParentElement as _, PathBuilder, PathStyle,
    Pixels, Point, SharedString, StrokeOptions, Styled as _, StyledImage as _, canvas, div, img, point, px, relative,
    rgb,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, ItemKind},
    i18n::{plural, t, t_with},
    theme::hsla,
};

use super::super::Spec;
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

/// A total in the totals currency.
pub fn total(data: &Data, amount: f64) -> String {
    money::format(amount, &data.options.currency)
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

/// A subscription's logo on its tile: the catalog's, the picked image, an installed app's icon or
/// the first letter.
pub fn logo(theme: &Theme, row: &Row, size: f32, radius: f32) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let tile =
        || div().flex_none().size(s(size)).rounded(s(radius)).overflow_hidden().flex().items_center().justify_center();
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
    if let Some(path) = row.logo.as_ref().map(PathBuf::from).filter(|p| p.is_file()) {
        return tile()
            .bg(hsla(c.card_solid))
            .shadow(vec![theme.ring(c.card_stroke)])
            // Rounded itself: the tile's `overflow_hidden` clips to a rectangle, not its corners.
            .child(
                img(picture::file(&path, gpui::size(s(size), s(size)), Fit::Cover))
                    .size(s(size))
                    .rounded(s(radius))
                    .object_fit(ObjectFit::Cover),
            )
            .into_any_element();
    }
    if let Some(icon) = &row.icon {
        return div()
            .flex_none()
            .size(s(size))
            .child(AppIcon::new(ItemKind::App, Some(icon.clone().into())).size(size))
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

fn arc(center: Point<Pixels>, radius: f32, sweep: f32) -> Vec<Point<Pixels>> {
    let (x, y) = (f32::from(center.x), f32::from(center.y));
    (0..=64)
        .map(|i| {
            let a = (-90.0 + sweep * i as f32 / 64.0).to_radians();
            point(px(x + radius * a.cos()), px(y + radius * a.sin()))
        })
        .collect()
}

/// A ring filling its box: the track all round and `fraction` of it in `color` from the top.
pub fn ring(theme: &Theme, outer: f32, stroke: f32, fraction: f32, color: Hsla, track: Hsla) -> AnyElement {
    let (width, radius) = (theme.px(stroke), theme.px((outer - stroke) / 2.0));
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (sweep, color) in [(360.0, track), (360.0 * fraction.clamp(0.0, 1.0), color)] {
                if sweep <= 0.0 {
                    continue;
                }
                let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: f32::from(width),
                    ..Default::default()
                }));
                path.add_polygon(&arc(bounds.center(), f32::from(radius), sweep), sweep >= 360.0);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

/// The next charge's logo inside its cycle ring, amber while the charge is within the highlight.
pub fn logo_ring(theme: &Theme, data: &Data, row: &Row, outer: f32, stroke: f32, scale: f32) -> AnyElement {
    let c = &theme.tokens().colors;
    let color = if data.soon(row.days) { amber(theme) } else { hsla(c.accent) };
    let inner = outer - 2.0 * stroke - 4.0 * scale;
    div()
        .relative()
        .flex_none()
        .size(theme.px(outer))
        .flex()
        .items_center()
        .justify_center()
        .child(ring(theme, outer, stroke, row.progress, color, hsla(c.track)))
        .child(logo(theme, row, inner, inner * 0.26))
        .into_any_element()
}

/// Paid part grey, the part still to charge in the accent colour.
pub fn paid_bar(theme: &Theme, data: &Data, height: f32) -> AnyElement {
    let c = &theme.tokens().colors;
    let total = data.paid + data.left;
    let paid = if total > 0.0 && data.options.show_paid { (data.paid / total) as f32 } else { 0.0 };
    div()
        .w_full()
        .h(theme.px(height))
        .flex_none()
        .flex()
        .bg(hsla(c.track))
        .child(div().h_full().w(relative(paid)).bg(hsla(c.stroke_strong)))
        .child(div().h_full().flex_1().bg(hsla(c.accent)))
        .into_any_element()
}
