//! Focus: a Pomodoro timer under a sky that follows the time of day.

pub mod card;
pub mod runtime;
pub mod scene;

use zuno_core::dock::view::FocusWell;
use zuno_core::widgets::WidgetSize;
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _,
    PathBuilder, PathStyle, Pixels, Point, Role, SharedString, StatefulInteractiveElement as _, StrokeOptions,
    Styled as _, Window, canvas, div, point, prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    Theme,
    actions::{CONTEXT, ShowContextMenu},
    i18n::{t, t_with},
    style::{focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::super::{CardPlace, MenuAction, Spec};

pub use card::{Place, card};
pub use runtime::{Command, Snapshot, command, shutdown, snapshot, sync};

pub const SPEC: Spec = Spec { key: "focus", label: "widgets.kind.focus", glyph: "focusCup" };

/// The whole card, in the panel or on the desktop: right click and the menu key open the widget menu.
pub fn own_card(place: CardPlace, on_menu: MenuAction, window: &mut Window, cx: &mut App) -> AnyElement {
    let (size, key) = match place {
        CardPlace::Panel => (WidgetSize::Medium, "panel"),
        CardPlace::Desktop(size) => (size, "desktop"),
    };
    let snapshot = snapshot(cx);
    // The desktop window sizes the card, also on its way to another size.
    let desktop = matches!(place, CardPlace::Desktop(_));
    let body = card(&snapshot, Place::Widget(size), key, window, cx).when(desktop, |el| el.h_full());
    let theme = Theme::for_window(window, cx).clone();
    let id: ElementId = SharedString::from(format!("{key}:focus")).into();
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let radius = theme.px(theme.corners(card::radius(Place::Widget(size))));
    let keys = on_menu.clone();
    let el = div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .w_full()
        .when(desktop, |el| el.h_full())
        .role(Role::Group)
        .aria_label(t(cx, SPEC.label))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| keys(window.mouse_position(), window, cx))
        .child(body)
        .when(ring, |el| el.child(focus_ring(&theme, radius, 1.0)));
    match place {
        // The desktop window draws the corners and shadow of every card.
        CardPlace::Desktop(_) => el.into_any_element(),
        CardPlace::Panel => {
            let c = &theme.tokens().colors;
            let mut shadows = vec![theme.ring(c.card_stroke)];
            shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
            el.rounded(theme.px(theme.corners(card::radius(Place::Widget(size))))).shadow(shadows).into_any_element()
        }
    }
}

/// Size of the rail icon, logical px.
pub const RAIL: f32 = zuno_core::tokens::sizes::RAIL_TILE;

/// One line for the rail tooltip.
pub fn hint(snapshot: &Snapshot, cx: &App) -> SharedString {
    t_with(cx, "widgets.focus.hint", &[("name", &card::title(snapshot, cx)), ("time", &snapshot.time())])
}

/// What the dock shows: only while a session is under way and the user keeps it there.
pub fn dock_well(cx: &App) -> Option<FocusWell> {
    let snapshot = runtime::session(cx)?;
    Some(FocusWell { time: snapshot.time(), running: snapshot.running, scene: snapshot.scene })
}

/// The rail icon: the sky disc inside the progress ring of the phase.
pub fn rail_icon(snapshot: &Snapshot, theme: &Theme) -> Div {
    let track = theme.tokens().colors.track;
    let accent = scene::palette(snapshot.scene).accent;
    let progress = if snapshot.in_session { snapshot.progress } else { 0.0 };
    let width = theme.px(3.0);
    let radius = theme.px((RAIL - 3.0) / 2.0);
    let ring = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let arc = |turns: f32| -> Vec<Point<Pixels>> {
                let steps = 72;
                (0..=steps)
                    .map(|i| {
                        // From twelve o'clock, clockwise.
                        let a = (turns * i as f32 / steps as f32 - 0.25) * std::f32::consts::TAU;
                        point(center.x + radius * a.cos(), center.y + radius * a.sin())
                    })
                    .collect()
            };
            let stroke = || {
                PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: f32::from(width),
                    ..StrokeOptions::default()
                }))
            };
            for (turns, color, closed) in [(1.0, track, true), (progress, accent, false)] {
                if turns <= 0.0 {
                    continue;
                }
                let mut path = stroke();
                path.add_polygon(&arc(turns), closed);
                if let Ok(path) = path.build() {
                    window.paint_path(path, hsla(color));
                }
            }
        },
    )
    .absolute()
    .left(px(0.0))
    .top(px(0.0))
    .size_full();
    div().relative().flex_none().size(theme.px(RAIL)).child(ring).children(scene::disc(theme, snapshot.scene))
}
