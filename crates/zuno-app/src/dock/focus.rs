//! The Focus well (sky, countdown, pause and stop) and the card that opens under it on hover.
//! Both exist only while a session is under way with "Keep the timer in the dock" on.

use std::time::Instant;

use zuno_core::dock::view::FocusWell;
use zuno_shell::gpui::{
    Bounds, Context, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Role, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, size,
};
use zuno_ui::{
    Theme,
    components::Glyph,
    i18n::t,
    motion::{Transition, animate},
    theme::hsla,
};

use super::{
    Control, Dock, TIMER_GRACE,
    flyout::{self, Card, Kind},
    layout, view,
};
use crate::{
    hub::ui::NavTargets,
    widgets::kinds::focus::{self, Place, card, scene},
};

/// Gap between the dock body and the preview card.
/// Resting this long on the well opens the preview.
pub(super) const PREVIEW_DELAY_MS: u32 = 150;

/// The width of the countdown, measured with every digit as `0` so it never jitters.
pub(super) fn text_width(well: &FocusWell, window: &Window, cx: &zuno_shell::gpui::App) -> f32 {
    let sample: String = well.time.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    view::text_width(&sample, 13.0, true, window, cx)
}

/// A clickable area of the well, logical px from its top-left.
pub(super) type Target = (Control, f32, f32, f32, f32);

impl Dock {
    /// Fills the empty well `el`; returns it with its click areas.
    pub(super) fn focus_well(
        &self,
        el: Stateful<Div>,
        well: &FocusWell,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Stateful<Div>, Vec<Target>) {
        let z = theme.tokens().ui_scale;
        let u = |v: f32| px(v * z);
        let p = scene::palette(well.scene);
        let tw = layout::text_width(text_width(well, window, cx));
        let hover = Transition::spring(cx);
        let pause_x = 42.0 + tw + 10.0 + 7.0;
        let stop_x = pause_x + 7.0 + 10.0 + 6.0;
        let mid = layout::WELL_H / 2.0;
        let mut el = el
            .bg(scene::vertical(p.well[0], p.well[1]))
            .aria_label(well.time.clone())
            .children(scene::well_art(theme, well.scene))
            .child(div().absolute().left(u(8.0)).top(u(6.0)).child(scene::mini(theme, well.scene)))
            .child(
                div()
                    .absolute()
                    .left(u(42.0))
                    .top(u(mid - 9.0))
                    .h(u(18.0))
                    .text_size(u(13.0))
                    .line_height(u(18.0))
                    .font_weight(zuno_shell::gpui::FontWeight::BOLD)
                    .text_color(hsla(p.text))
                    .child(well.time.clone()),
            );
        let controls = [
            (
                Control::FocusToggle,
                if well.running { "pause" } else { "playFilled" },
                14.0,
                pause_x,
                1.0,
                if well.running { "widgets.focus.pause" } else { "widgets.focus.resume" },
            ),
            (Control::FocusStop, "focusStop", 12.0, stop_x, 0.7, "widgets.focus.stop"),
        ];
        let mut targets = Vec::new();
        for (k, (control, glyph, glyph_size, x, alpha, key)) in controls.into_iter().enumerate() {
            let hot = self.hot(control);
            let scale = animate(("focus-scale", k), if hot { 1.18 } else { 1.0 }, hover, window, cx);
            let press = if self.active(control) { 0.9 } else { 1.0 };
            el = el.child(
                div()
                    .id(("focus-control", k))
                    .role(Role::Button)
                    .aria_label(t(cx, key))
                    .absolute()
                    .left(u(x - 11.0))
                    .top(u(mid - 11.0))
                    .size(u(22.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Glyph::new(glyph).size(glyph_size * scale * press).color(hsla(p.text).opacity(alpha))),
            );
            targets.push((control, u_f(x - 11.0, z), u_f(mid - 11.0, z), u_f(22.0, z), u_f(22.0, z)));
        }
        // The rest of the well only opens the preview; listed last so the buttons win.
        targets.push((Control::Focus, 0.0, 0.0, u_f(layout::focus_width(tw), z), u_f(layout::WELL_H, z)));
        (el, targets)
    }

    pub(super) fn focus_preview_delay_elapsed(&mut self, cx: &mut Context<Self>) {
        if self.mode == super::Mode::Expanded && self.hovered.is_some_and(Control::is_focus) {
            self.focus_preview = Some(Instant::now());
            cx.notify();
        }
    }

    /// The preview card under the well and the region it needs (from the body down, so the
    /// pointer can travel into it).
    pub(super) fn render_focus_preview(
        &mut self,
        anchor_x: f32,
        body_h: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        if !self.flyouts.shows(Kind::Focus) {
            return None;
        }
        self.view.focus.as_ref()?;
        let z = theme.tokens().ui_scale;
        let (width, height) = card::size(Place::DockPreview);
        let at = flyout::slot(anchor_x, width * z, body_h, self.screen_width(window), z);
        let snapshot = focus::snapshot(cx);
        // The card's buttons register as arrow-key targets of the hub; the dock takes no keys.
        let nav = cx.default_global::<NavTargets>().0.len();
        let body = focus::card(&snapshot, Place::DockPreview, "dock", window, cx);
        cx.default_global::<NavTargets>().0.truncate(nav);
        let u = |v: f32| px(v * z);
        let element = div()
            .id("focus-preview")
            .role(Role::Dialog)
            .aria_label(card::title(&snapshot, cx))
            .w(u(width))
            .font_family(theme.font_family())
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                if *hovered {
                    this.notch.kill_timer(TIMER_GRACE);
                } else {
                    this.notch.set_timer(TIMER_GRACE, 250);
                }
                cx.notify();
            }))
            .child(body);
        // The card paints its own scene background.
        let bounds = Bounds::new(at, size(u(width), u(height)));
        let radius = u(card::radius(Place::DockPreview));
        Some(Card { content: element.into_any_element(), bounds, fill: None, radius })
    }
}

fn u_f(v: f32, z: f32) -> f32 {
    v * z
}
