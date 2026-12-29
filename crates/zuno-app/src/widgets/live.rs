//! Live data and the surfaces showing it: which surfaces show a widget now, so its feed can pause
//! or slow down, and which views redraw when its data changes (never every window).

use std::collections::HashMap;

use zuno_core::widgets::WidgetKind;
use zuno_shell::gpui::{App, AppContext as _, Context, Entity, Global, Window};

/// A surface that can show a widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The panel or the rail, while the hub is on screen.
    Hub,
    /// Its desktop window, while no app covers it.
    Desktop,
    /// Its well, while the dock is out.
    Dock,
}

/// Notified each time a widget's data changes.
struct Pulse;

#[derive(Default)]
struct Live {
    shown: HashMap<WidgetKind, [bool; 3]>,
    pulses: HashMap<WidgetKind, Entity<Pulse>>,
}

impl Global for Live {}

fn pulse(kind: WidgetKind, cx: &mut App) -> Entity<Pulse> {
    if let Some(pulse) = cx.default_global::<Live>().pulses.get(&kind) {
        return pulse.clone();
    }
    let pulse = cx.new(|_| Pulse);
    cx.default_global::<Live>().pulses.insert(kind, pulse.clone());
    pulse
}

/// `kind`'s data changed: only the views showing it redraw.
pub fn changed(kind: WidgetKind, cx: &mut App) {
    pulse(kind, cx).update(cx, |_, cx| cx.notify());
}

/// Redraws `view` when `kind`'s data changes, while `showing` says it is on screen.
pub fn observe<V: 'static>(kind: WidgetKind, showing: impl Fn(&V) -> bool + 'static, cx: &mut Context<V>) {
    observe_if(kind, move |view, _| showing(view), cx);
}

/// Runs `changed` when `kind`'s data changes.
pub fn follow<V: 'static>(kind: WidgetKind, changed: impl Fn(&mut V, &mut Context<V>) + 'static, cx: &mut Context<V>) {
    let pulse = pulse(kind, cx);
    cx.observe(&pulse, move |view, _, cx| changed(view, cx)).detach();
}

#[cfg(feature = "agents")]
pub fn follow_in<V: 'static>(
    kind: WidgetKind,
    window: &mut Window,
    changed: impl Fn(&mut V, &mut Window, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let pulse = pulse(kind, cx);
    cx.observe_in(&pulse, window, move |view, _, window, cx| changed(view, window, cx)).detach();
}

/// [`observe`] for a condition that needs the app.
pub fn observe_if<V: 'static>(kind: WidgetKind, showing: impl Fn(&V, &App) -> bool + 'static, cx: &mut Context<V>) {
    let pulse = pulse(kind, cx);
    cx.observe(&pulse, move |view, _, cx| {
        if showing(view, cx) {
            cx.notify();
        }
    })
    .detach();
}

/// Whether `kind`'s desktop card is out and no app covers it.
#[cfg_attr(not(feature = "open-apps"), allow(dead_code))]
pub fn card_visible(kind: WidgetKind, cx: &App) -> bool {
    cx.try_global::<Live>().and_then(|l| l.shown.get(&kind)).is_some_and(|places| places[Place::Desktop as usize])
}

/// `place` shows `kind` now, or stopped showing it. Its feed hears when the first surface appears
/// and when the last one goes.
pub fn set_shown(kind: WidgetKind, place: Place, shown: bool, cx: &mut App) {
    let places = cx.default_global::<Live>().shown.entry(kind).or_default();
    let was = places.contains(&true);
    let uncovered = place == Place::Desktop && shown && !places[place as usize];
    places[place as usize] = shown;
    let now = places.contains(&true);
    if uncovered && kind == WidgetKind::OpenApps {
        // It did not follow the readings meanwhile.
        changed(kind, cx);
    }
    if was == now {
        return;
    }
    match kind {
        #[cfg(feature = "agent-usage")]
        WidgetKind::AgentUsage => super::kinds::agent_usage::feed::shown_changed(now, cx),
        #[cfg(feature = "agents")]
        WidgetKind::Agents => super::kinds::agents::feed::shown_changed(now, cx),
        #[cfg(feature = "discord")]
        WidgetKind::Discord => super::kinds::discord::feed::shown_changed(now, cx),
        #[cfg(feature = "open-apps")]
        WidgetKind::OpenApps => super::kinds::open_apps::shown_changed(now, cx),
        #[cfg(feature = "github")]
        WidgetKind::Github => super::kinds::github::feed::shown_changed(now, cx),
        _ => {}
    }
}
