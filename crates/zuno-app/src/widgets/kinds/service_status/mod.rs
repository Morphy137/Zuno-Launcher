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

pub const SPEC: Spec = Spec { key: "serviceStatus", label: "widgets.kind.serviceStatus", glyph: "server" };

#[cfg(feature = "service-status")]
mod parts {
    use zuno_core::service_status::Series;
    use zuno_shell::gpui::{
        AnyElement, App, Div, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
    };
    use zuno_ui::i18n::plural;

    use super::feed::{Logo, Row};
    use crate::{
        brand,
        picture::Shape,
        widgets::kinds::netui::{Look, ago, bars, icon},
    };

    /// A service's mark: its app icon (or bundled brand icon) in a rounded square; the others are
    /// a plain glyph in the text colour.
    pub fn logo(look: &Look, row: &Row, size: f32) -> AnyElement {
        logo_in(look, row, size, Shape::Rounded(look.px(look.theme.corners(size * 0.28))))
    }

    /// [`logo`] where the design draws a disc (inside a ring, in a stack of discs).
    pub fn round_logo(look: &Look, row: &Row, size: f32) -> AnyElement {
        logo_in(look, row, size, Shape::Circle)
    }

    fn logo_in(look: &Look, row: &Row, size: f32, shape: Shape) -> AnyElement {
        match row.logo {
            Logo::Brand(brand) => brand::icon(brand, look.px(size), shape, &look.theme),
            Logo::Server => div()
                .flex_none()
                .size(look.px(size))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    zuno_ui::components::Glyph::new("server").size(size * 0.8 * look.scale()).color(look.secondary()),
                )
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
    pub fn ago_text(cx: &App, secs: i64) -> SharedString {
        let (key, count) = ago(secs);
        plural(cx, key, count, &[])
    }
}
