//! Focus: a Pomodoro timer under a sky that follows the time of day.

pub mod card;
pub mod runtime;
pub mod scene;

use zuno_core::dock::view::FocusWell;
use zuno_core::widgets::WidgetSize;
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement as _, MouseButton, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    actions::{CONTEXT, ShowContextMenu},
    i18n::{t, t_with},
    motion::Transition,
    style::{focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

use super::{
    super::{CardPlace, MenuAction, Spec},
    gauge,
};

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
pub fn rail_icon(snapshot: &Snapshot, window: &mut Window, cx: &mut App) -> Div {
    let theme = Theme::for_window(window, cx).clone();
    let shown = scene::shown("focus-rail-scene", snapshot.scene, window, cx);
    let progress = if snapshot.in_session { snapshot.progress } else { 0.0 };
    let step = 1.6 / snapshot.total_seconds.max(1) as f32;
    let progress = gauge::jump("focus-rail-progress", progress, step, Transition::data(cx), window, cx);
    let track = hsla(theme.tokens().colors.track);
    div()
        .relative()
        .flex_none()
        .size(theme.px(RAIL))
        .child(gauge::ring(&theme, RAIL, 3.0, progress, hsla(shown.palette().accent), track))
        .children(scene::disc(&theme, shown))
}
