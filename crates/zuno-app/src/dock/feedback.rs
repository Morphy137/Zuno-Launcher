//! Hover and press feedback of the widget wells. The dock hit-tests itself (its wells are not
//! GPUI buttons), so the shared look is painted over the control under the pointer.

use zuno_core::{config::PreviewMode, tokens::Rgba};
use zuno_shell::gpui::{AnyElement, App, Bounds, IntoElement as _, Pixels, Styled as _, div, px};
use zuno_ui::{Theme, style::PRESSED_OPACITY, theme::hsla};

use super::{Control, Dock};

/// The well a button belongs to: it stays lit while the pointer is on the button.
fn parent(control: Control) -> Option<Control> {
    match control {
        Control::GamesDone => Some(Control::Games),
        Control::AgentsAllow | Control::AgentsDeny => Some(Control::Agents),
        Control::GithubRerun => Some(Control::Github),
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
            | Control::Status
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
            Control::FocusToggle | Control::FocusStop | Control::Action(_) => true,
            Control::Status => self.status_has_problem(cx),
            Control::Track => self.track_opens(cx),
            _ => false,
        }
    }

    fn status_has_problem(&self, cx: &App) -> bool {
        #[cfg(feature = "service-status")]
        return crate::widgets::kinds::service_status::dock::shows(cx).is_some_and(|o| o.worst().is_some());
        #[cfg(not(feature = "service-status"))]
        {
            let _ = cx;
            false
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

    /// The washes over the hovered well and button, drawn over the wells' content. `hits` are the
    /// controls' rectangles. Transport, focus and action icons answer by growing instead.
    pub(super) fn well_feedback(
        &self,
        hits: &[(Control, Bounds<Pixels>)],
        theme: &Theme,
        well: Rgba,
        well_radius: f32,
    ) -> Vec<AnyElement> {
        let Some(on) = self.pointer_on else { return Vec::new() };
        let c = &theme.tokens().colors;
        let button = parent(on).is_some();
        let mut lit = Vec::new();
        for control in parent(on).into_iter().chain([on]) {
            if !is_well(control) && !(button && control == on) {
                continue;
            }
            let Some((_, bounds)) = hits.iter().find(|(c, _)| *c == control) else { continue };
            let radius = if is_well(control) { px(well_radius) } else { theme.px(4.0) };
            let wash = || {
                div()
                    .absolute()
                    .left(bounds.origin.x)
                    .top(bounds.origin.y)
                    .w(bounds.size.width)
                    .h(bounds.size.height)
                    .rounded(radius)
            };
            lit.push(wash().bg(hsla(c.subtle_hover)).into_any_element());
            // Fading the content to the pressed opacity, as a veil of the well's own colour.
            if control == on && self.active(control) {
                lit.push(wash().bg(hsla(well).opacity(1.0 - PRESSED_OPACITY)).into_any_element());
            }
        }
        lit
    }
}
