//! Open apps: what the running apps consume, with End task. Cards, rail icon and the live monitor
//! behind them; the dock well is in `dock::open_apps`, the settings page in
//! `hub::settings::open_apps`. Built only with the `open-apps` feature.

mod card;
pub mod monitor;
pub mod parts;

use zuno_core::open_apps::format_bytes;
use zuno_shell::gpui::{
    AnyElement, App, Context, IntoElement, LineCap, ParentElement as _, PathBuilder, PathStyle, Pixels, Point,
    SharedString, StrokeOptions, Styled as _, canvas, div, point, px,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::{plural, t},
    theme::hsla,
};

use self::monitor::{Monitor, Place, Slot};
pub use self::{card::body, card::task_manager_link};
use super::super::Spec;

pub const SPEC: Spec = Spec { key: "openApps", label: "widgets.kind.openApps", glyph: "cpu" };

/// Rail icon size: a ring around the heaviest app (the rail's own circle is 34 px).
const RAIL: f32 = zuno_core::tokens::sizes::RAIL_TILE;

/// Redraws `view` on new readings while `shown` says it is on screen.
pub fn observe<V: 'static>(shown: impl Fn(&V) -> bool + 'static, cx: &mut Context<V>) {
    let monitor = Monitor::get(cx);
    cx.observe(&monitor, move |view, _, cx| {
        if shown(view) {
            cx.notify();
        }
    })
    .detach();
}

fn set(slot: Slot, place: Option<Place>, cx: &mut App) {
    // Nothing is created for a widget that is not in use.
    if place.is_none() && Monitor::read(cx).is_none() {
        return;
    }
    Monitor::get(cx).update(cx, |m, cx| m.set(slot, place, cx));
}

/// Stops the monitor and clears cached data when Open apps has no active surface.
pub fn sync(cx: &mut App) {
    if Monitor::read(cx).is_none() {
        return;
    }
    Monitor::get(cx).update(cx, |m, cx| {
        m.reconcile(cx);
    });
}

/// The hub shows the widget in its panel or rail (`Some(window handle)`), or stopped showing it.
pub fn in_hub(hwnd: Option<isize>, cx: &mut App) {
    set(Slot::Hub, hwnd.map(Place::Hub), cx);
}

/// The expanded dock shows the widget's well.
pub fn in_dock(shown: bool, cx: &mut App) {
    set(Slot::Dock, shown.then_some(Place::Dock), cx);
}

/// The widget is on the desktop, its card at `card` (physical px).
pub fn on_desktop(card: Option<(i32, i32, i32, i32)>, cx: &mut App) {
    set(Slot::Desktop, card.map(Place::Desktop), cx);
}

/// The rail tooltip: "5 apps · CPU 41% · RAM 12.8 GB".
pub fn rail_hint(cx: &App) -> SharedString {
    let Some(snapshot) = Monitor::snapshot(cx) else { return t(cx, "widgets.openApps.measuring") };
    let cpu = snapshot.system.cpu.map_or_else(|| "—".into(), parts::whole_percent);
    format!(
        "{} · {} {} · {} {}",
        plural(cx, "widgets.openApps.appCount", snapshot.apps.len() as u64, &[]),
        t(cx, "widgets.openApps.cpu"),
        cpu,
        t(cx, "widgets.openApps.ram"),
        format_bytes(snapshot.system.memory_used),
    )
    .into()
}

/// The rail's live icon, centred on its 34 px slot: CPU ring, heaviest app, app count.
pub fn rail(cx: &mut App) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let snapshot = Monitor::snapshot(cx);
    let options = crate::state::Store::of(cx).config.open_apps();
    let top = snapshot.as_ref().and_then(|snapshot| {
        Monitor::get(cx).read(cx).selection(snapshot, &options).apps.first().map(|u| (*u).clone())
    });
    let cpu = snapshot.as_ref().and_then(|s| s.system.cpu).unwrap_or(0.0) / 100.0;
    let (track, accent, scale) = (c.stroke_strong, c.accent, theme.tokens().ui_scale);
    let ring = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let (x, y) = (f32::from(center.x), f32::from(center.y));
            let radius = (RAIL / 2.0 - 1.75) * scale;
            let arc = |to: f32| -> Vec<Point<Pixels>> {
                (0..=72)
                    .map(|i| {
                        let a = (-90.0 + to * i as f32 / 72.0).to_radians();
                        point(px(x + radius * a.cos()), px(y + radius * a.sin()))
                    })
                    .collect()
            };
            for (degrees, color) in [(360.0, track), (360.0 * cpu.clamp(0.0, 1.0), accent)] {
                let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: 3.4 * scale,
                    line_cap: LineCap::Butt,
                    ..StrokeOptions::default()
                }));
                path.add_polygon(&arc(degrees), degrees >= 360.0);
                if degrees > 0.0
                    && let Ok(path) = path.build()
                {
                    window.paint_path(path, hsla(color));
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full();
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
            .child(snapshot.apps.len().to_string())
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
