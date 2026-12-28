//! The catalog of agents whose usage can be read, on the Agent usage page.

use zuno_core::agent_usage::{Agent, others};
use zuno_shell::gpui::{
    AnyElement, App, Context, FontWeight, IntoElement as _, ParentElement as _, Styled as _, Window, div,
};
use zuno_ui::{
    Theme,
    i18n::t,
    theme::{TextSize, hsla},
};

use super::{
    Hub,
    catalog::{self, Catalog, Offer, Setup},
    edit,
};
use crate::{picture::Shape, state::Store, widgets::kinds::agent_usage::ui};

pub struct UsageAgents {
    catalog: Catalog,
    /// The catalog's agents, the ones with a history on this PC first. Looked up once.
    order: Option<Vec<Agent>>,
}

impl UsageAgents {
    pub fn new(window: &mut Window, cx: &mut Context<Hub>) -> Self {
        Self { catalog: Catalog::new(window, cx), order: None }
    }
}

fn order() -> Vec<Agent> {
    let mut agents = Agent::catalog().to_vec();
    agents.sort_by_cached_key(|agent| !others::places(*agent).iter().any(|place| place.exists()));
    agents
}

pub fn panel(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let ui = &mut hub.settings.usage_agents;
    let order = ui.order.get_or_insert_with(order);
    let query = ui.catalog.query(cx).trim().to_lowercase();
    let settings = Store::of(cx).config.agent_usage();
    let offers = order
        .iter()
        .filter(|agent| agent.name().to_lowercase().contains(&query))
        .map(|agent| Offer {
            id: agent.id(),
            name: agent.name(),
            label: agent.name(),
            group: 0,
            on: settings.is_some_and(|s| agent.is_on(s)),
        })
        .collect();
    let setup = Setup {
        key: "usage-agents",
        of: |hub| &mut hub.settings.usage_agents.catalog,
        search: t(cx, "usage.agents.search"),
        groups: Vec::new(),
        first: Agent::ALL.len(),
        tile_width: 104.0,
        extra: None,
    };
    let mark = |offer: &Offer, theme: &Theme, _: &mut App| {
        let look = ui::Look::of(theme.clone());
        let agent = Agent::catalog().iter().find(|agent| agent.id() == offer.id);
        match agent {
            Some(agent) => ui::agent_icon(&look, *agent, catalog::MARK, Shape::Rounded(theme.px(7.0))),
            None => div().into_any_element(),
        }
    };
    let choose = |id: &'static str, _: &mut Hub, _: &mut Window, cx: &mut Context<Hub>| {
        edit(cx, |config| config.edit_agent_usage(|s| s.toggle_agent(id)));
    };
    div()
        .mb(s(8.0))
        .flex()
        .flex_col()
        .gap(s(10.0))
        .p(s(14.0))
        .rounded(s(theme.card_radius()))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(vec![theme.ring(c.card_stroke)])
        .child(
            div()
                .text_size(theme.text_size(TextSize::Body))
                .font_weight(FontWeight::BOLD)
                .child(t(cx, "usage.agents.title")),
        )
        .child(catalog::grid(&hub.settings.usage_agents.catalog, setup, offers, mark, choose, window, cx))
        .child(
            div()
                .text_size(theme.text_size(TextSize::Small))
                .text_color(hsla(c.text_tertiary))
                .child(t(cx, "usage.agents.hint")),
        )
        .into_any_element()
}
