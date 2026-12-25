//! Hover and press feedback of the widget wells. The dock hit-tests itself (its wells are not
//! GPUI buttons), so the shared look is painted over the control under the pointer.

use std::time::Instant;

use zuno_core::{
    config::PreviewMode,
    tokens::{Motion, Rgba},
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, IntoElement as _, ParentElement as _, Pixels, Point, Styled as _, div, img, px,
};
use zuno_ui::{Theme, style::PRESSED_OPACITY, theme::hsla};

use super::{Control, Dock, motion::MotionExt as _};

/// The light under the pointer on a well: its width, page px, and opacity. It moves in steps of
/// this many window px.
const LIGHT: f32 = 110.0;
const LIGHT_ALPHA: f32 = 0.22;
const LIGHT_STEP: f32 = 2.0;

/// The well a button belongs to: it stays lit while the pointer is on the button.
fn parent(control: Control) -> Option<Control> {
    match control {
        Control::GamesDone => Some(Control::Games),
        Control::AgentsAllow | Control::AgentsDeny => Some(Control::Agents),
        Control::GithubRerun => Some(Control::Github),
        Control::OpenAppsIcon(_) => Some(Control::OpenApps),
        _ => None,
    }
}

fn is_well(control: Control) -> bool {
    matches!(
        control,
        Control::Renewal
            | Control::Running
            | Control::Usage
            | Control::OpenApps
            | Control::Focus
            | Control::Games
            | Control::Agents
            | Control::Discord
            | Control::Github
            | Control::Track
    )
}

impl Dock {
    /// A click on `control` does something: it gets the hand cursor.
    pub(super) fn clickable(&self, control: Control, cx: &App) -> bool {
        if self.preview_mode(cx) == PreviewMode::Click && self.preview_toggle_kind(control).is_some() {
            return true;
        }
        match control {
            Control::Discord | Control::Github | Control::GithubRerun => true,
            Control::AgentsAllow | Control::AgentsDeny | Control::GamesDone => true,
            Control::Previous | Control::PlayPause | Control::Next | Control::Shuffle | Control::Repeat => true,
            Control::FocusToggle | Control::FocusStop | Control::Action(_) | Control::OpenAppsIcon(_) => true,
            Control::Track => self.track_opens(cx),
            _ => false,
        }
    }

    fn track_opens(&self, cx: &App) -> bool {
        #[cfg(feature = "media")]
        return crate::widgets::kinds::media::added(&crate::state::Store::of(cx).config).is_some_and(|s| s.click_opens);
        #[cfg(not(feature = "media"))]
        {
            let _ = cx;
            false
        }
    }

    /// Feeds [`super::touch::Touch`] with what the pointer is on and holds down now.
    pub(super) fn sync_touch(&mut self, m: &Motion, now: Instant) {
        let on = self.pointer_on.filter(|_| !self.well_drag_active());
        let hot: Vec<Control> =
            on.and_then(parent).into_iter().chain(on).chain(self.hovered.filter(|h| Some(*h) != on)).collect();
        self.touch.sync(&hot, self.pressed.filter(|_| self.pressed == on), m, now);
    }

    /// The light over a hovered well follows the pointer: a frame only while it really moves.
    pub(super) fn move_light(&mut self, hit: Option<Control>, at: Point<Pixels>, cx: &mut Context<Self>) {
        let on_well = hit.is_some_and(|control| is_well(control) || parent(control).is_some());
        if !on_well || !self.theme(cx).tokens().motion.overshoots() {
            return;
        }
        let far = |a: Pixels, b: Pixels| f32::from(a - b).abs() >= LIGHT_STEP;
        if self.light.is_none_or(|light| far(light.x, at.x) || far(light.y, at.y)) {
            self.light = Some(at);
            cx.notify();
        }
    }

    /// The washes over the hovered well and button, drawn over the wells' content, with a soft
    /// light where the pointer is. `hits` are the controls' rectangles. Transport, focus and
    /// action icons answer by growing instead.
    pub(super) fn well_feedback(
        &mut self,
        hits: &[(Control, Bounds<Pixels>)],
        theme: &Theme,
        well: Rgba,
        well_radius: f32,
        now: Instant,
    ) -> Vec<AnyElement> {
        let c = &theme.tokens().colors;
        let side = f32::from(theme.px(LIGHT));
        let light = self.light.filter(|_| theme.tokens().motion.overshoots()).map(|at| {
            let device = (side * self.monitor.scale as f32 / theme.tokens().ui_scale).round() as u32;
            (at, self.images.glow(c.accent_glow, device, device))
        });
        let mut lit = Vec::new();
        for (control, shown) in self.touch.lit(now) {
            let button = parent(control).is_some();
            if shown <= 0.0 || !(is_well(control) || button) {
                continue;
            }
            let Some((_, bounds)) = hits.iter().find(|(c, _)| *c == control) else { continue };
            let radius = if is_well(control) { px(well_radius) } else { theme.px(4.0) };
            let depth = self.touch.depth(control, now);
            let mut wash = div()
                .absolute()
                .left(bounds.origin.x)
                .top(bounds.origin.y)
                .w(bounds.size.width)
                .h(bounds.size.height)
                .rounded(radius)
                .overflow_hidden()
                .bg(hsla(c.subtle_hover))
                .opacity(shown);
            if let Some((at, glow)) = light.as_ref().filter(|_| !button) {
                wash = wash.child(
                    img(glow.clone())
                        .absolute()
                        .left(at.x - bounds.origin.x - px(side / 2.0))
                        .top(at.y - bounds.origin.y - px(side / 2.0))
                        .size(px(side))
                        .opacity(LIGHT_ALPHA),
                );
            }
            // Fading the content to the pressed opacity, as a veil of the well's own colour.
            if depth > 0.0 {
                let veil = div().absolute().left_0().top_0().size_full().rounded(radius);
                wash = wash.child(veil.bg(hsla(well).opacity((1.0 - PRESSED_OPACITY) * depth)));
            }
            lit.push(wash.into_any_element());
        }
        lit
    }
}
