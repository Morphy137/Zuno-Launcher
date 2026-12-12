//! Service status: official status pages (Statuspage JSON) and the user's own URLs, each checked
//! on its own interval, with 30 days of uptime per service. Everything beyond the [`SPEC`] needs
//! the `service-status` feature; nothing runs until the widget is placed.

#[cfg(feature = "service-status")]
mod card;
#[cfg(feature = "service-status")]
pub mod dock;
#[cfg(feature = "service-status")]
pub mod feed;
#[cfg(feature = "service-status")]
mod panel;
#[cfg(feature = "service-status")]
pub mod settings;

#[cfg(feature = "service-status")]
pub use self::{
    card::desktop_card,
    panel::{hint, panel_card, rail},
};
use super::super::Spec;

pub const SPEC: Spec = Spec { key: "serviceStatus", label: "widgets.kind.serviceStatus", glyph: "pulse" };

#[cfg(feature = "service-status")]
mod parts {
    use zuno_core::service_status::{Health, Series};
    use zuno_shell::gpui::{AnyElement, App, Div, IntoElement as _, ParentElement as _, SharedString, Styled as _, div, rgb};
    use zuno_ui::i18n::plural;

    use super::feed::{Logo, Row};
    use crate::widgets::kinds::netui::{self, Look, ago, bars, icon};

    /// A service's mark: brand tiles are filled with the brand colour, the others are a plain
    /// glyph in the text colour.
    pub fn logo(look: &Look, row: &Row, size: f32) -> AnyElement {
        match row.logo {
            Logo::Brand(name) if matches!(name, "claude" | "discord" | "cloudflare") => div()
                .flex_none()
                .size(look.px(size))
                .rounded(look.px(size * 0.28))
                .bg(netui::brand_color(name))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(look, name, size * 0.62, rgb(0xFFFFFF).into()))
                .into_any_element(),
            Logo::Brand(name) => div()
                .flex_none()
                .size(look.px(size))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(look, name, size * 0.78, look.primary()))
                .into_any_element(),
            Logo::Server => div()
                .flex_none()
                .size(look.px(size))
                .flex()
                .items_center()
                .justify_center()
                .child(zuno_ui::components::Glyph::new("server").size(size * 0.8 * look.scale()).color(look.secondary()))
                .into_any_element(),
            Logo::Globe => div()
                .flex_none()
                .size(look.px(size))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(look, "globe", size * 0.78, look.secondary()))
                .into_any_element(),
        }
    }

    /// The last `last` days of a series as bars.
    pub fn day_bars(look: &Look, series: &Series, last: usize, height: f32, gap: f32) -> Div {
        let skip = series.days.len().saturating_sub(last);
        let colors: Vec<_> = series.days.iter().skip(skip).map(|d| look.health(d.health)).collect();
        bars(look, &colors, height, gap, 1.0)
    }

    /// "Elevated API errors" → "API errors": the incident without its opening adjective.
    pub fn short_incident(name: &str) -> String {
        for prefix in ["Elevated ", "Increased ", "Degraded "] {
            if let Some(rest) = name.strip_prefix(prefix) {
                return rest.to_string();
            }
        }
        name.to_string()
    }

    /// The text of a row's current state: its incident, or what its page says.
    pub fn state_text(row: &Row) -> String {
        match (&row.incident, row.health) {
            (Some(incident), _) => incident.name.clone(),
            (None, Health::Down) | (None, Health::Degraded) if !row.description.is_empty() => row.description.clone(),
            _ => row.description.clone(),
        }
    }

    pub fn ago_text(cx: &App, secs: i64) -> SharedString {
        let (key, count) = ago(secs);
        plural(cx, key, count, &[])
    }
}
