//! Settings › Widgets › Agent usage: how it shows, where it reads, which charts the desktop card
//! has and when it notifies. Self-contained so the settings view only places it.

use gpui_base::input::InputEvent;
use zuno_core::{
    money,
    widgets::{
        AgentUsageSettings,
        agent_usage::{ActivityColors, DockShows, RailShows, Range, Section},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    rgb,
};
use zuno_ui::{
    InputState,
    components::{Button, Dropdown, SearchInput, Toggle},
    i18n::{t, t_with},
    motion::{Transition, animate, swap},
    style::Numeric as _,
    theme::hsla,
};

use super::{
    currency::{self, Status},
    ui::{self, Look},
};
use crate::{hub, picture::Shape, state::Store, widgets::kinds::netui};

fn set(cx: &mut App, f: impl FnOnce(&mut AgentUsageSettings)) {
    hub::edit(cx, |c| c.edit_agent_usage(f));
}

/// The page's appearance card (for the shared header) and its three panes. `None` when the
/// widget is not placed.
pub fn panes(window: &mut Window, cx: &mut App) -> Option<(AnyElement, AnyElement)> {
    let settings = Store::of(cx).config.agent_usage().cloned()?;
    let look = Look::new(cx);
    let columns = div()
        .flex()
        .flex_wrap()
        .items_stretch()
        .gap(look.px(8.0))
        .child(sources(&look, &settings, cx))
        .child(sections(&look, &settings, cx))
        .child(alerts(&look, &settings, window, cx))
        .into_any_element();
    Some((appearance(&look, &settings, window, cx).into_any_element(), columns))
}

fn card(look: &Look) -> Div {
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    div()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .p(look.px(14.0))
        .rounded(look.px(8.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(vec![theme.ring(c.card_stroke)])
}

/// One of the three side by side cards; they wrap when the window is narrow.
fn column(look: &Look, title: SharedString, hint: Option<SharedString>) -> Div {
    card(look).flex_1().min_w(look.px(290.0)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(look.text(title, 13.0, look.primary()).font_weight(look.semibold()))
            .children(hint.map(|h| look.text(h, 11.0, look.tertiary()))),
    )
}

fn label(look: &Look, title: SharedString, description: Option<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(look.text(title, 12.0, look.primary()).whitespace_normal())
        .children(description.map(|d| look.text(d, 11.0, look.tertiary()).whitespace_normal()))
}

fn row(look: &Look) -> Div {
    div().flex().items_center().gap(look.px(10.0))
}

fn rule(look: &Look) -> Div {
    div().h(look.px(1.0)).bg(look.ink(0.06))
}

/// Options side by side, the chosen one lifted.
fn segmented<T: Copy + PartialEq + 'static>(
    look: &Look,
    id: &'static str,
    options: &[(T, SharedString)],
    current: T,
    stretch: bool,
    apply: fn(&mut AgentUsageSettings, T),
) -> Div {
    let labels = options.iter().map(|(_, text)| text.clone()).collect();
    let chosen = options.iter().position(|(value, _)| *value == current);
    let raised = ui::text_on(look);
    let look = &netui::Look::of(look.theme.clone());
    netui::segments(look, id, labels, chosen, raised, stretch).children(options.iter().enumerate().map(
        |(i, (value, text))| {
            let value = *value;
            netui::segment(look, text.clone(), chosen == Some(i), stretch)
                .id((id, i))
                .cursor_pointer()
                .on_click(move |_, _, cx| set(cx, |s| apply(s, value)))
        },
    ))
}

fn dropdown<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: SharedString,
    options: Vec<(T, SharedString)>,
    current: T,
    apply: fn(&mut AgentUsageSettings, T),
) -> Dropdown {
    let selected = options.iter().position(|(v, _)| *v == current).unwrap_or(0);
    let labels = options.iter().map(|(_, l)| l.clone()).collect();
    let values: Vec<T> = options.into_iter().map(|(v, _)| v).collect();
    Dropdown::new(id, labels, selected, name).on_change(move |i, _, cx| {
        if let Some(&value) = values.get(i) {
            set(cx, |s| apply(s, value));
        }
    })
}

fn toggle(id: impl Into<ElementId>, name: SharedString, on: bool, apply: fn(&mut AgentUsageSettings, bool)) -> Toggle {
    Toggle::new(id, on, name).on_change(move |value, _, cx| set(cx, |s| apply(s, value)))
}

/// The rate amounts are converted with, or why there is none.
fn rate_line(look: &Look, window: &mut Window, cx: &mut App) -> Div {
    let status = currency::status(cx);
    let text = match &status {
        Status::Dollars => None,
        Status::Loading => Some(t(cx, "exchange.loading")),
        Status::Failed => Some(t(cx, "widgets.agentUsage.settings.currency.failed")),
        Status::Rate { shown, date } => Some(format!("{} · {date}", currency::rate_text(shown)).into()),
    };
    let color = if status == Status::Failed { look.primary() } else { look.tertiary() };
    let height =
        animate("usage-rate-height", if text.is_some() { 16.0 } else { 0.0 }, Transition::data(cx), window, cx);
    let line = swap("usage-rate", text.clone(), text, window, cx);
    div()
        .h(look.px(height))
        .overflow_hidden()
        .children(line.value.map(|text| look.text(text, 11.0, color).numeric().opacity(line.opacity)))
}

fn appearance(look: &Look, settings: &AgentUsageSettings, window: &mut Window, cx: &mut App) -> Div {
    let field =
        |title: SharedString| div().flex().flex_col().gap(look.px(4.0)).child(look.text(title, 11.0, look.tertiary()));
    let name = t(cx, "widgets.agentUsage.settings.currency");
    let chosen = currency::chosen(settings, cx);
    let codes = money::choices(&chosen);
    let selected = codes.iter().position(|c| *c == chosen).unwrap_or(0);
    let labels = codes.iter().map(|c| money::label(c).into()).collect();
    let currency = field(name.clone())
        .child(Dropdown::new("usage-currency", labels, selected, name).on_change(move |i, _, cx| {
            if let Some(code) = codes.get(i) {
                currency::choose(code.clone(), cx);
            }
        }))
        .child(rate_line(look, window, cx));
    let dock = t(cx, "widgets.agentUsage.settings.dockShows");
    let dock_options = [
        (DockShows::CostActivity, "costActivity"),
        (DockShows::TokensActivity, "tokensActivity"),
        (DockShows::Cost, "cost"),
        (DockShows::Limits, "limits"),
    ]
    .map(|(v, k)| (v, t(cx, &format!("widgets.agentUsage.settings.dockShows.{k}"))));
    let rail_options = [
        (RailShows::Tokens, t(cx, "widgets.agentUsage.kpi.tokens")),
        (RailShows::Cost, t(cx, "widgets.agentUsage.kpi.cost")),
    ];
    card(look)
        .flex_none()
        .flex_row()
        .flex_wrap()
        .gap(look.px(16.0))
        .child(currency)
        .child(
            field(dock.clone())
                .child(dropdown("usage-dock", dock, dock_options.to_vec(), settings.dock, |s, v| s.dock = v)),
        )
        .child(field(t(cx, "widgets.agentUsage.settings.railShows")).child(segmented(
            look,
            "usage-rail",
            &rail_options,
            settings.rail,
            false,
            |s, v| s.rail = v,
        )))
}

fn open_guides(_: &mut Window, cx: &mut App) {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(install) = exe.parent() else { return };
    let docs = install.join("docs");
    if docs.is_dir() {
        cx.open_with_system(&docs);
        return;
    }
    #[cfg(debug_assertions)]
    if let Some(repo) = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2) {
        let docs = repo.join("docs");
        if docs.is_dir() {
            cx.open_with_system(&docs);
            return;
        }
    }
    cx.reveal_path(&exe);
}

fn sources(look: &Look, settings: &AgentUsageSettings, cx: &App) -> Div {
    const LOGS: &str = "widgets.agentUsage.settings.localLogs";
    const DATABASE: &str = "widgets.agentUsage.settings.localDatabase";
    use zuno_core::agent_usage::Agent;
    let data = super::feed::data(cx);
    let sdk = data.as_ref().is_some_and(|snapshot| snapshot.antigravity_sdk);
    let source = |agent: Agent, path: &str, detail: &str, on: bool, apply: fn(&mut AgentUsageSettings, bool)| {
        let name = ui::agent_name(agent);
        let description = match data.as_deref() {
            Some(snapshot) if on && snapshot.unavailable.contains(&agent) => t(cx, "usage.source.unavailable"),
            Some(snapshot) if on && snapshot.fallback.contains(&agent) => t(cx, "usage.source.fallback"),
            _ => t_with(cx, detail, &[("path", &path)]),
        };
        let corner = look.px(look.theme.corners(6.0));
        let tile = div()
            .flex_none()
            .size(look.px(28.0))
            .rounded(corner)
            .shadow(vec![look.theme.ring(look.theme.tokens().colors.card_stroke)])
            .child(ui::agent_icon(look, agent, 28.0, Shape::Rounded(corner)));
        row(look)
            .p(look.px(8.0))
            .rounded(look.px(8.0))
            .bg(look.ink(0.03))
            .child(tile)
            .child(label(look, name.into(), Some(description)))
            .child(toggle(SharedString::from(format!("usage-source:{name}")), name.into(), on, apply))
    };
    let telemetry = |id: &'static str, key: &str, enabled, apply| {
        let name = t(cx, key);
        row(look).child(label(look, name.clone(), None)).child(toggle(id, name, enabled, apply))
    };
    let note = |key| look.text(t(cx, key), 11.0, look.secondary()).whitespace_normal();
    let price = t(cx, "widgets.agentUsage.settings.priceWith");
    let count = t(cx, "widgets.agentUsage.settings.countCache");
    column(look, t(cx, "widgets.agentUsage.settings.sources"), None)
        .child(source(
            Agent::ClaudeCode,
            if settings.claude_telemetry { "claude.jsonl" } else { "~/.claude/projects" },
            LOGS,
            settings.claude,
            |s, v| s.claude = v,
        ))
        .child(source(Agent::Codex, "~/.codex/sessions", LOGS, settings.codex, |s, v| s.codex = v))
        .child(source(Agent::OpenCode, "~/.local/share/opencode", DATABASE, settings.opencode, |s, v| s.opencode = v))
        .child(source(
            Agent::GeminiCli,
            if settings.gemini_telemetry { "gemini.jsonl" } else { "~/.gemini/tmp" },
            LOGS,
            settings.gemini,
            |s, v| s.gemini = v,
        ))
        .child(rule(look))
        .child(source(
            Agent::Antigravity,
            if sdk { "antigravity.jsonl" } else { "~/.gemini/antigravity/conversations" },
            if sdk { "usage.import.sdk" } else { DATABASE },
            settings.antigravity,
            |s, v| s.antigravity = v,
        ))
        .child(note("usage.import.setup"))
        .child(telemetry("usage-claude-telemetry", "usage.import.claude", settings.claude_telemetry, |s, v| {
            s.claude_telemetry = v
        }))
        .child(telemetry("usage-gemini-telemetry", "usage.import.gemini", settings.gemini_telemetry, |s, v| {
            s.gemini_telemetry = v
        }))
        .child(note("usage.import.replacement"))
        .child(rule(look))
        .child(look.text(t(cx, "widgets.agentUsage.settings.dockShows.limits"), 12.0, look.primary()))
        .child(note("usage.dock.setup"))
        .child(Button::secondary("usage-open-guides", t(cx, "usage.import.guides")).caption().on_click(open_guides))
        .child(rule(look))
        .child(look.text(price.clone(), 12.0, look.primary()))
        .child(Dropdown::new("usage-prices", vec![t(cx, "widgets.agentUsage.settings.officialPrices")], 0, price))
        .child(note("widgets.agentUsage.settings.priceHint"))
        .child(row(look).child(label(look, count.clone(), None)).child(toggle(
            "usage-count-cache",
            count,
            settings.count_cache,
            |s, v| s.count_cache = v,
        )))
}

/// A section being dragged to a new place.
#[derive(Clone, Copy)]
struct Dragged(Section);

/// The drag shows no ghost: the row under the pointer lights up instead.
struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn section_keys(section: Section) -> (&'static str, &'static str) {
    match section {
        Section::KeyNumbers => ("keyNumbers", "widgets"),
        Section::DailyCost => ("dailyCost", "bars"),
        Section::TokenMix => ("tokenMix", "mix"),
        Section::ByModel => ("byModel", "pie"),
        Section::TopProjects => ("topProjects", "folder"),
        Section::Activity => ("activity", "calendar"),
    }
}

fn sections(look: &Look, settings: &AgentUsageSettings, cx: &App) -> Div {
    let rows = settings.sections.iter().enumerate().map(|(index, choice)| {
        let section = choice.section;
        let (key, glyph) = section_keys(section);
        let title = t(cx, &format!("widgets.agentUsage.section.{key}"));
        let hover = look.ink(0.06);
        row(look)
            .id(("usage-section", index))
            .rounded(look.px(4.0))
            .child(ui::icon(look, "handle", 12.0, look.tertiary()))
            .child(ui::icon(look, glyph, 15.0, look.secondary()))
            .child(label(look, title.clone(), Some(t(cx, &format!("widgets.agentUsage.section.{key}.desc")))))
            .child(Toggle::new(SharedString::from(format!("usage-show:{key}")), choice.shown, title).on_change(
                move |value, _, cx| {
                    set(cx, |s| {
                        if let Some(choice) = s.sections.iter_mut().find(|c| c.section == section) {
                            choice.shown = value;
                        }
                    })
                },
            ))
            .on_drag(Dragged(section), |_, _, _, cx| cx.new(|_| Nothing))
            .drag_over::<Dragged>(move |style, _, _, _| style.bg(hover))
            .on_drop(move |dragged: &Dragged, _, cx| {
                let moved = dragged.0;
                set(cx, |s| s.move_section(moved, index));
            })
    });
    let ranges = [
        (Range::Today, t(cx, "widgets.agentUsage.today")),
        (Range::Week, t(cx, "widgets.agentUsage.range.week")),
        (Range::Fortnight, t(cx, "widgets.agentUsage.range.fortnight")),
        (Range::Month, t(cx, "widgets.agentUsage.range.month")),
    ];
    let colors = t(cx, "widgets.agentUsage.settings.activityColors");
    let color_options = ActivityColors::ALL
        .into_iter()
        .map(|c| {
            let key = match c {
                ActivityColors::Clay => "clay",
                ActivityColors::Blue => "blue",
                ActivityColors::Green => "green",
                ActivityColors::Violet => "violet",
            };
            (c, t(cx, &format!("widgets.agentUsage.colors.{key}")))
        })
        .collect();
    let ramp = std::iter::once(look.ink(0.08))
        .chain(settings.activity_colors.ramp().map(|c| Hsla::from(rgb(c))))
        .map(|c| ui::square(look, 10.0, c));
    column(look, t(cx, "widgets.agentUsage.settings.sections"), None)
        .children(rows)
        .child(rule(look))
        .child(look.text(t(cx, "widgets.agentUsage.settings.defaultRange"), 12.0, look.primary()))
        .child(segmented(look, "usage-default-range", &ranges, settings.range, true, |s, v| s.range = v))
        .child(
            row(look)
                .child(label(look, colors.clone(), None))
                .child(div().flex().gap(look.px(2.0)).children(ramp))
                .child(dropdown("usage-colors", colors, color_options, settings.activity_colors, |s, v| {
                    s.activity_colors = v
                })),
        )
}

/// The daily limit's text field.
struct Limit {
    input: Entity<InputState>,
    _events: Subscription,
}

fn alerts(look: &Look, settings: &AgentUsageSettings, window: &mut Window, cx: &mut App) -> Div {
    let switch = |look: &Look, id: &'static str, title: SharedString, on, apply| {
        row(look).child(label(look, title.clone(), None)).child(toggle(id, title, on, apply))
    };
    let code = settings.currency.clone();
    let current = format!("{:.*}", money::decimals(&code), settings.daily_limit);
    // Another currency is another amount: the field starts over with it.
    let limit = window.use_keyed_state(SharedString::from(format!("usage-limit-{code}")), cx, |window, cx| {
        let input = SearchInput::state(window, cx);
        input.update(cx, |input, cx| input.set_value(current.clone(), window, cx));
        let events = cx.subscribe_in(&input, window, |_: &mut Limit, input, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur)
                && let Some(value) = money::parse(&input.read(cx).value()).filter(|v| *v > 0.0)
            {
                set(cx, |s| s.daily_limit = value);
            }
        });
        Limit { input, _events: events }
    });
    let input = limit.read(cx).input.clone();
    let amount = row(look)
        .gap(look.px(6.0))
        .child(look.text(money::symbol(&code), 12.0, look.secondary()))
        .child(hub::ui::field(&input, t(cx, "widgets.agentUsage.alert.daily"), 30.0, window, cx).flex_1().min_w_0())
        .child(look.text(t(cx, "widgets.agentUsage.alert.perDay"), 11.0, look.tertiary()));

    let send_on = t(cx, "widgets.agentUsage.alert.sendOn");
    let days = (0..7u8)
        .map(|day| {
            let name = t(cx, &format!("widgets.agentUsage.day.{day}"));
            let time = format!("{:02}:00", settings.weekly_hour);
            (day, SharedString::from(format!("{name} · {time}")))
        })
        .collect();
    let note = t(cx, "widgets.agentUsage.alert.note");
    let c = &look.theme.tokens().colors;
    column(look, t(cx, "widgets.agentUsage.settings.alerts"), None)
        .child(switch(
            look,
            "usage-alert-daily",
            t(cx, "widgets.agentUsage.alert.daily"),
            settings.alert_daily,
            |s, v| s.alert_daily = v,
        ))
        .child(amount)
        .child(switch(
            look,
            "usage-alert-spike",
            t(cx, "widgets.agentUsage.alert.spike"),
            settings.alert_spike,
            |s, v| s.alert_spike = v,
        ))
        .child(switch(
            look,
            "usage-alert-limits",
            t(cx, "widgets.agentUsage.alert.limits"),
            settings.alert_limits,
            |s, v| s.alert_limits = v,
        ))
        .child(rule(look))
        .child(switch(
            look,
            "usage-alert-weekly",
            t(cx, "widgets.agentUsage.alert.weekly"),
            settings.alert_weekly,
            |s, v| s.alert_weekly = v,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(look.px(4.0))
                .child(look.text(send_on.clone(), 11.0, look.tertiary()))
                .child(dropdown("usage-weekly-day", send_on, days, settings.weekly_day, |s, v| s.weekly_day = v)),
        )
        .child(
            row(look)
                .items_start()
                .gap(look.px(6.0))
                .child(zuno_ui::components::Glyph::new("info").size(14.0).color(hsla(c.text_tertiary)))
                .child(look.text(note, 11.0, look.tertiary()).whitespace_normal().min_w_0()),
        )
}
