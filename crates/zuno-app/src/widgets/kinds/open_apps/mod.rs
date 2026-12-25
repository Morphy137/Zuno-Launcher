//! Open apps: what the running apps consume, with End task. Cards, rail icon and the live monitor
//! behind them; the dock well is in `dock::open_apps`, the settings page in
//! `hub::settings::open_apps`. Built only with the `open-apps` feature.

mod card;
pub mod monitor;
pub mod parts;

use zuno_core::{open_apps::format_bytes, widgets::WidgetKind, window::desktop};
use zuno_shell::gpui::{AnyElement, App, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{plural, t},
    theme::hsla,
};

use self::monitor::Monitor;
pub use self::{card::body, card::task_manager_link};
use super::super::Spec;

pub const SPEC: Spec = Spec { key: "openApps", label: "widgets.kind.openApps", glyph: "cpu" };

/// Rail icon size: a ring around the heaviest app (the rail's own circle is 34 px).
const RAIL: f32 = zuno_core::tokens::sizes::RAIL_TILE;

/// The first surface showing the widget appeared, or the last one went away.
pub fn shown_changed(shown: bool, cx: &mut App) {
    // Nothing is created for a widget that is not in use.
    if shown || Monitor::read(cx).is_some() {
        Monitor::get(cx).update(cx, |m, cx| m.show(shown, cx));
    }
}

/// Follows the config: a desktop card gets its first reading, a widget without a surface stops and
/// drops what it holds.
pub fn sync(cx: &mut App) {
    let on_desktop = crate::state::Store::of(cx).config.widget_on_desktop(WidgetKind::OpenApps);
    if on_desktop || Monitor::read(cx).is_some() {
        Monitor::get(cx).update(cx, |m, cx| m.reconcile(cx));
    }
}

/// Whether the desktop card follows the readings. A covered one draws only the first, so that it is
/// ready when it is seen; the dock may keep the monitor running for hours over it.
pub fn card_redraws(cx: &App) -> bool {
    super::super::live::card_visible(WidgetKind::OpenApps, cx)
        || Monitor::snapshot(cx).is_none_or(|snapshot| snapshot.reading <= 1)
}

/// Brings the program's window forward.
pub fn open(window: Option<isize>) {
    if let Some(window) = window.filter(|w| desktop::is_window(*w)) {
        desktop::activate(window);
    }
}

/// The rail tooltip: "5 apps · CPU 41% · RAM 12.8 GB".
pub fn rail_hint(cx: &App) -> SharedString {
    let Some(snapshot) = Monitor::snapshot(cx) else { return t(cx, "widgets.openApps.measuring") };
    let options = crate::state::Store::of(cx).config.open_apps();
    let cpu = snapshot.system.cpu.map_or_else(|| "—".into(), parts::whole_percent);
    format!(
        "{} · {} {} · {} {}",
        plural(cx, "widgets.openApps.appCount", snapshot.open(&options).count() as u64, &[]),
        t(cx, "widgets.openApps.cpu"),
        cpu,
        t(cx, "widgets.openApps.ram"),
        format_bytes(snapshot.system.memory_used),
    )
    .into()
}

/// The rail's live icon, centred on its 34 px slot: CPU ring, heaviest app, app count.
pub fn rail(window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let snapshot = Monitor::snapshot(cx);
    let options = crate::state::Store::of(cx).config.open_apps();
    let top = snapshot.as_ref().and_then(|snapshot| {
        Monitor::get(cx).read(cx).selection(snapshot, &options).apps.first().map(|u| (*u).clone())
    });
    let cpu = snapshot.as_ref().and_then(|s| s.system.cpu).unwrap_or(0.0);
    let cpu = parts::moving(format!("{}:rail:cpu", parts::PANEL), cpu, window, cx) / 100.0;
    let ring = parts::ring(&theme, RAIL, 3.4, cpu, c.accent).absolute().left_0().top_0();
    let centre = match &top {
        Some(usage) => parts::circular_tile(&theme, usage, 28.0, false),
        None => Glyph::new("cpu").size(18.0).color(hsla(c.glyph)).into_any_element(),
    };
    let badge = snapshot.as_ref().map(|snapshot| {
        div()
            .absolute()
            .left(s(31.0))
            .top(s(31.0))
            .min_w(s(17.0))
            .h(s(17.0))
            .px(s(3.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(hsla(c.text_primary))
            .shadow(vec![theme.shadow(&zuno_core::tokens::Shadow {
                spread: 2.0,
                ..zuno_core::tokens::Shadow::new(0.0, 0.0, 0.0, c.card_solid)
            })])
            .text_size(s(9.0))
            .font_weight(zuno_shell::gpui::FontWeight::BOLD)
            .text_color(hsla(c.card_solid))
            .child(snapshot.open(&options).count().to_string())
    });
    vec![
        // Wider than the slot: the slot centres it, so it overflows evenly.
        div()
            .relative()
            .flex_none()
            .size(s(RAIL))
            .flex()
            .items_center()
            .justify_center()
            .child(ring)
            .child(centre)
            .children(badge)
            .into_any_element(),
    ]
}
