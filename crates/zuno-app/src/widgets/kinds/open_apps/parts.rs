//! Pieces shared by the widget's surfaces (cards, rail, dock preview). They take the theme so the
//! dock can draw them with its own.

use std::{path::PathBuf, sync::Arc};

use zuno_core::{
    catalog::cache::IconScheme,
    open_apps::{MemoryAs, Options, Usage, format_bytes, percent},
    tokens::Rgba,
};
use zuno_shell::gpui::{
    AnyElement, App, Div, FontWeight, ImageSource, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, div, img,
    prelude::FluentBuilder as _, relative, size as gpui_size,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind, Label, Tooltip},
    i18n::{plural, t, t_with},
    style::{PRESSED_OPACITY, focus_ring},
    theme::hsla,
};

use super::monitor::Monitor;
use crate::{
    hub::ui::{self, handler, interactive},
    picture::{self, Bytes, Dress, Fit, Shape},
    state::Store,
};

/// One line of text at `size` design px.
pub fn text(theme: &Theme, content: impl Into<SharedString>, size: f32, color: Rgba, weight: FontWeight) -> Div {
    div()
        .flex_none()
        .whitespace_nowrap()
        .text_size(theme.px(size))
        .line_height(theme.px((size * 1.35).round()))
        .font_weight(weight)
        .text_color(hsla(color))
        .child(content.into())
}

/// A thin straight bar filled to `fraction`.
pub fn bar(theme: &Theme, fraction: f32, color: Rgba) -> Div {
    div()
        .flex_none()
        .w_full()
        .h(theme.px(2.0))
        .bg(hsla(theme.tokens().colors.track))
        .child(div().h_full().w(relative(fraction.clamp(0.0, 1.0))).bg(hsla(color)))
}

/// "CPU 41%" over its bar.
pub fn stat(theme: &Theme, label: SharedString, value: SharedString, fraction: f32, color: Rgba, size: f32) -> Div {
    let c = &theme.tokens().colors;
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(theme.px(4.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(theme.px(4.0))
                .child(text(theme, label, 11.0, c.text_secondary, FontWeight::BOLD))
                .child(text(theme, value, size, c.text_primary, FontWeight::BOLD)),
        )
        .child(bar(theme, fraction, color))
}

/// Bars of a history, oldest first, `slots` wide; `max` is the value of a full bar.
pub fn spark(theme: &Theme, values: &[f32], slots: usize, max: f32, color: Rgba, height: f32) -> Div {
    let missing = slots.saturating_sub(values.len());
    let recent = &values[values.len().saturating_sub(slots)..];
    let last = recent.len().saturating_sub(1);
    div().flex_none().h(theme.px(height)).flex().items_end().gap(theme.px(1.0)).children(
        std::iter::repeat_n(None, missing).chain(recent.iter().enumerate().map(Some)).map(move |slot| {
            let (alpha, value) = match slot {
                // The newest sample stands out.
                Some((i, v)) => (if i == last { 1.0 } else { 0.8 }, *v),
                None => (0.25, 0.0),
            };
            let tall = (value / max.max(1.0) * height).clamp(1.5, height);
            div().flex_1().h(theme.px(tall)).bg(hsla(color).opacity(alpha))
        }),
    )
}

pub fn percent_text(value: f32) -> SharedString {
    format!("{value:.1}%").into()
}

pub fn whole_percent(value: f32) -> SharedString {
    format!("{value:.0}%").into()
}

pub fn memory_text(bytes: u64, options: &Options, total: u64) -> SharedString {
    match options.memory_as {
        MemoryAs::Gigabytes => format_bytes(bytes).into(),
        MemoryAs::Percent => percent_text(percent(bytes, total)),
    }
}

/// The line under an app's name: process count and, when measured, disk.
pub fn detail(usage: &Usage, options: &Options, cx: &App) -> Option<SharedString> {
    let mut parts = Vec::new();
    if options.process_count {
        parts.push(plural(cx, "widgets.openApps.processes", usage.processes.len() as u64, &[]).to_string());
    }
    if options.disk {
        parts.push(format!("{:.1} MB/s", usage.disk / f64::from(1 << 20)));
    }
    (!parts.is_empty()).then(|| parts.join(" · ").into())
}

fn background_glyph(usage: &Usage) -> &'static str {
    let name = usage.name.to_ascii_lowercase();
    if name.starts_with("vmmem") {
        "server"
    } else if name == "windows search" {
        "search"
    } else if name.starts_with("antimalware") {
        "shield"
    } else {
        "cpu"
    }
}

fn fallback_glyph(usage: &Usage, size: f32, background: bool, theme: &Theme) -> AnyElement {
    let c = &theme.tokens().colors;
    if background {
        Glyph::new(background_glyph(usage)).size((size * 0.6).round()).color(hsla(c.text_secondary)).into_any_element()
    } else {
        AppIcon::new(ItemKind::App, None).size((size * 0.78).round()).into_any_element()
    }
}

fn tile_with(theme: &Theme, usage: &Usage, size: f32, background: bool, circular: bool) -> AnyElement {
    let c = &theme.tokens().colors;
    let base = div()
        .flex_none()
        .size(theme.px(size))
        .flex()
        .items_center()
        .justify_center()
        .map(|el| if circular { el.rounded_full() } else { el.rounded(theme.px((size / 4.0).round())) })
        .shadow(vec![theme.ring(c.stroke)]);
    let icon_size = (size * 0.78).round();
    let plate = hsla(if background { c.subtle } else { c.field_focus });
    if let Some(stem) = &usage.icon {
        return base
            .bg(plate)
            .child(AppIcon::new(ItemKind::App, Some(stem.clone().into())).size(icon_size).circular(circular))
            .into_any_element();
    }
    if let Some(path) = &usage.icon_path {
        let side = theme.px(icon_size);
        let shape = if circular { Shape::Circle } else { Shape::Plain };
        let source = picture::file_shaped(path, gpui_size(side, side), Fit::Contain, shape);
        let fallback_theme = theme.clone();
        let fallback_usage = usage.clone();
        return base
            .bg(plate)
            .child(
                img(source)
                    .size(side)
                    .object_fit(ObjectFit::Contain)
                    .when(circular, |el| el.rounded_full())
                    .with_fallback(move || fallback_glyph(&fallback_usage, size, background, &fallback_theme)),
            )
            .into_any_element();
    }
    base.bg(plate).child(fallback_glyph(usage, size, background, theme)).into_any_element()
}

/// The square tile with an app's icon, or a glyph for background programs.
pub fn tile(theme: &Theme, usage: &Usage, size: f32, background: bool) -> AnyElement {
    tile_with(theme, usage, size, background, false)
}

/// An app's icon for the dock well: filled icons draw bare at full `size` keeping their own
/// edge, while sparse bare-glyph silhouettes get an opaque rounded `cardSolid` backing plate.
pub fn dock_icon(theme: &Theme, usage: &Usage, size: f32) -> AnyElement {
    let side = theme.px(size);
    let c = theme.tokens().colors.card_solid;
    let plate = (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b);
    let radius = theme.px(theme.corners((size / 4.0).round()));
    let dress = Dress { shape: Shape::PlateRounded(radius), plate: Some(plate) };
    let source = if let Some(stem) = &usage.icon {
        let dark = theme.is_dark();
        let stem = stem.clone();
        let id: SharedString = format!("catalog:{stem}:{dark}").into();
        Some(ImageSource::Custom(Arc::new(move |window, cx| {
            let cache = Store::of(cx).cache();
            let order =
                if dark { [IconScheme::Dark, IconScheme::Light] } else { [IconScheme::Light, IconScheme::Dark] };
            let files: Arc<[PathBuf]> = Arc::new(order.map(|scheme| cache.icon_path(&stem, 64, scheme)));
            picture::load(&id, &Bytes::Files(files), gpui_size(side, side), Fit::Contain, dress, window, cx)
        })))
    } else {
        usage.icon_path.as_deref().map(|path| picture::file_dressed(path, gpui_size(side, side), Fit::Contain, dress))
    };
    let base = div().flex_none().size(side).flex().items_center().justify_center();
    let Some(source) = source else {
        return base.child(AppIcon::new(ItemKind::App, None).size(size)).into_any_element();
    };
    base.child(
        img(source)
            .size(side)
            .object_fit(ObjectFit::Contain)
            .with_fallback(move || AppIcon::new(ItemKind::App, None).size(size).into_any_element()),
    )
    .into_any_element()
}

/// The circular tile with an app's icon for the compact widget rail.
pub fn circular_tile(theme: &Theme, usage: &Usage, size: f32, background: bool) -> AnyElement {
    tile_with(theme, usage, size, background, true)
}

fn element_id(surface: &str, part: &str, key: &str) -> SharedString {
    format!("{surface}:{part}:{key}").into()
}

/// A labeled close action; nothing for protected processes (their place is kept).
pub fn close_button(surface: &str, theme: &Theme, usage: &Usage, window: &mut Window, cx: &mut App) -> AnyElement {
    let slot = div().flex_none().w(theme.px(24.0)).h(theme.px(24.0));
    if usage.protected {
        return slot.into_any_element();
    }
    let id: zuno_shell::gpui::ElementId = element_id(surface, "end", &usage.key).into();
    let label = t_with(cx, "widgets.openApps.endNamed", &[("name", &usage.name)]);
    let tip = t(cx, "widgets.openApps.endTask");
    let key = usage.key.clone();
    let monitor = Monitor::get(cx);
    let (el, i) = interactive(
        id.clone(),
        label,
        Some(handler(move |_, cx| monitor.update(cx, |m, cx| m.request_end(&key, cx)))),
        window,
        cx,
    );
    let c = &theme.tokens().colors;
    let dock_preview = surface == "dock-apps";
    let el = el
        .size_full()
        .relative()
        .rounded(theme.px(6.0))
        .when(!dock_preview, |el| el.bg(hsla(c.danger).opacity(0.08 + 0.08 * i.hover)))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .active(|s| s.opacity(PRESSED_OPACITY))
        .when(!dock_preview, |el| el.tooltip(Tooltip::text(tip.clone())))
        .when(dock_preview && i.hover > 0.0, |el| {
            el.child(div().absolute().right(theme.px(26.0)).child(Label::new(tip.clone())))
        })
        .child(Glyph::new("cancel").size(14.0).color(hsla(c.danger)))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    slot.child(ui::measure(&id, el, window, cx).size_full()).into_any_element()
}

/// A text button of a row (confirm or cancel).
#[allow(clippy::too_many_arguments)]
pub fn text_button(
    id: SharedString,
    theme: &Theme,
    label: SharedString,
    color: Rgba,
    tinted: bool,
    glyph: Option<&'static str>,
    on: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id: zuno_shell::gpui::ElementId = id.into();
    let (el, i) = interactive(id.clone(), label.clone(), Some(handler(on)), window, cx);
    let el = el
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .h(theme.px(24.0))
        .gap(theme.px(4.0))
        .rounded(theme.px(6.0))
        .cursor_pointer()
        .active(|s| s.opacity(PRESSED_OPACITY))
        .map(|el| {
            if tinted {
                el.px(theme.px(8.0)).bg(hsla(color).opacity(0.06 + 0.06 * i.hover))
            } else {
                el.px(theme.px(3.0)).bg(hsla(color).opacity(0.08 * i.hover))
            }
        })
        .children(glyph.map(|g| Glyph::new(g).size(11.0).color(hsla(color))))
        .child(text(theme, label, 10.0, color, FontWeight::SEMIBOLD))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

/// What replaces a row's numbers while End task is asking, working or has failed.
pub fn pending(surface: &str, theme: &Theme, usage: &Usage, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let state = Monitor::read(cx)?;
    let (confirming, ending, failed) =
        (state.confirming(&usage.key), state.ending(&usage.key), state.failed(&usage.key));
    let c = &theme.tokens().colors;
    let row = div().flex_none().flex().items_center().gap(theme.px(6.0));
    if ending {
        let label = t(cx, "widgets.openApps.ending");
        return Some(row.child(text(theme, label, 10.0, c.text_secondary, FontWeight::NORMAL)).into_any_element());
    }
    if failed {
        let label = t(cx, "widgets.openApps.failed");
        return Some(row.child(text(theme, label, 10.0, c.danger, FontWeight::SEMIBOLD)).into_any_element());
    }
    if !confirming {
        return None;
    }
    let (monitor, key) = (Monitor::get(cx), usage.key.clone());
    let end = t(cx, "widgets.openApps.endTask");
    let end = text_button(
        element_id(surface, "yes", &usage.key),
        theme,
        end,
        c.danger,
        true,
        Some("cancel"),
        move |_, cx| monitor.update(cx, |m, cx| m.end(&key, cx)),
        window,
        cx,
    );
    let monitor = Monitor::get(cx);
    let keep = t(cx, "widgets.openApps.cancel");
    let keep = text_button(
        element_id(surface, "no", &usage.key),
        theme,
        keep,
        c.text_secondary,
        false,
        None,
        move |_, cx| monitor.update(cx, |m, cx| m.cancel_end(cx)),
        window,
        cx,
    );
    Some(row.child(end).child(keep).into_any_element())
}

/// A list of rows that holds its order while the pointer is over it.
pub fn holding(id: SharedString, cx: &mut App) -> zuno_shell::gpui::Stateful<Div> {
    let monitor = Monitor::get(cx);
    div().id(zuno_shell::gpui::ElementId::from(id)).on_hover(move |over, _, cx| {
        let over = *over;
        monitor.update(cx, |m, cx| m.hold(over, cx));
    })
}

/// An app name that gives way to the numbers.
pub fn name(theme: &Theme, content: impl Into<SharedString>, size: f32, color: Rgba) -> Div {
    div()
        .w_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(theme.px(size))
        .line_height(theme.px((size * 1.35).round()))
        .font_weight(theme.semibold())
        .text_color(hsla(color))
        .child(content.into())
}
