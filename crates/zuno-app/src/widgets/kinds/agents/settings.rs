//! Settings › Widgets › Agents: which agents the widget follows (and Claude Code's hooks), the
//! permission rules, and what the sessions show. Self-contained so the settings view only places it.

use zuno_core::{
    agents::{
        Agent, gemini_installed,
        install::{self, Command, Status},
    },
    widgets::{
        WidgetKind,
        agents::{AgentsSettings, Category, DockShows, Requests, Rule, Then},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, Global, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, rgb,
};
use zuno_ui::{
    components::{Button, Dropdown, Toggle},
    i18n::{plural, t, t_with},
    marker::Lit,
};

use super::{
    feed,
    ui::{self, Look},
};
use crate::{hub, picture::Shape, state::Store, widgets::live};

fn set(cx: &mut App, f: impl FnOnce(&mut AgentsSettings)) {
    hub::edit(cx, |c| c.edit_agents(f));
}

/// The install panel's state: showing what Install adds, and the last outcome.
#[derive(Default)]
struct InstallUi {
    previewing: bool,
    message: Option<SharedString>,
}

impl Global for InstallUi {}

/// The page's options card (for the shared header) and its three panes. `None` when the widget
/// is not placed.
pub fn panes(window: &mut Window, cx: &mut App) -> Option<(AnyElement, AnyElement)> {
    let settings = Store::of(cx).config.agents().cloned()?;
    let look = Look::new(cx);
    let _ = window;
    let columns = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(look.px(8.0))
        .child(agents(&look, &settings, cx))
        .child(permissions(&look, &settings, cx))
        .child(sessions(&look, &settings, cx))
        .into_any_element();
    Some((options(&look, &settings, cx).into_any_element(), columns))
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

fn column(look: &Look, title: SharedString, hint: Option<SharedString>, min: f32) -> Div {
    card(look).flex_1().min_w(look.px(min)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(look.text(title, 13.0, look.primary()).font_weight(look.semibold()))
            .children(hint.map(|h| look.text(h, 11.0, look.tertiary()))),
    )
}

fn label(look: &Look, title: SharedString, description: Option<Div>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(look.text(title, 12.0, look.primary()).whitespace_normal())
        .children(description)
}

fn rule_line(look: &Look) -> Div {
    div().h(look.px(1.0)).bg(look.ink(0.06))
}

fn field(look: &Look, title: SharedString) -> Div {
    div().flex().flex_col().gap(look.px(4.0)).child(look.text(title, 11.0, look.tertiary()))
}

fn dropdown<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: SharedString,
    options: Vec<(T, SharedString)>,
    current: T,
    apply: fn(&mut AgentsSettings, T),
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

fn toggle(id: impl Into<ElementId>, name: SharedString, on: bool, apply: fn(&mut AgentsSettings, bool)) -> Toggle {
    Toggle::new(id, on, name).on_change(move |value, _, cx| set(cx, |s| apply(s, value)))
}

/// Permission requests, dock well, sound and notifications.
fn options(look: &Look, settings: &AgentsSettings, cx: &App) -> Div {
    let requests = t(cx, "widgets.agents.settings.requests");
    let request_options = vec![
        (Requests::Widget, t(cx, "widgets.agents.settings.requests.widget")),
        (Requests::Terminal, t(cx, "widgets.agents.settings.requests.terminal")),
    ];
    let dock = t(cx, "widgets.agents.settings.dock");
    let dock_options = vec![
        (DockShows::MostUrgent, t(cx, "widgets.agents.settings.dock.urgent")),
        (DockShows::Latest, t(cx, "widgets.agents.settings.dock.latest")),
    ];
    let switch = |id: &'static str, key: &str, on: bool, apply: fn(&mut AgentsSettings, bool)| {
        let title = t(cx, key);
        div().flex().items_center().gap(look.px(8.0)).child(toggle(id, title.clone(), on, apply)).child(look.text(
            title,
            12.0,
            look.primary(),
        ))
    };
    card(look)
        .flex_none()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(look.px(16.0))
        .child(
            field(look, requests.clone()).child(
                dropdown("agents-requests", requests, request_options, settings.requests, |s, v| s.requests = v)
                    .width(170.0),
            ),
        )
        .child(
            field(look, dock.clone())
                .child(dropdown("agents-dock", dock, dock_options, settings.dock, |s, v| s.dock = v).width(170.0)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(look.px(8.0))
                .child(switch("agents-sound", "widgets.agents.settings.sound", settings.sound, |s, v| s.sound = v))
                .child(switch("agents-notify", "widgets.agents.settings.notify", settings.notify_done, |s, v| {
                    s.notify_done = v
                })),
        )
}

fn status(look: &Look, ok: bool, text: SharedString) -> Div {
    let (glyph, tint) = if ok { ("checkCircle", ui::color(ui::DONE)) } else { ("minusCircle", look.tertiary()) };
    div().flex().items_center().gap(look.px(4.0)).child(ui::icon(look, glyph, 11.0, tint)).child(look.line(
        text,
        11.0,
        look.tertiary(),
    ))
}

fn count_of(agent: Agent, cx: &App) -> usize {
    feed::sessions(cx).map_or(0, |s| s.all().iter().filter(|x| x.agent == agent).count())
}

/// Claude Code's hooks as they are in its settings file now.
fn hook_status() -> (Status, Option<String>) {
    let (Some(path), Some(command)) = (install::claude_settings_path(), Command::current()) else {
        return (Status::Unreadable, None);
    };
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    (install::status(&text, &command), Some(path.display().to_string()))
}

fn link(look: &Look, id: &'static str, glyph: &str, text: SharedString, action: fn(&mut App)) -> AnyElement {
    let accent: Hsla = rgb(0x2F6BEB).into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(look.px(6.0))
        .cursor_pointer()
        .child(ui::icon(look, glyph, 13.0, accent))
        .child(look.text(text, 12.0, accent))
        .on_click(move |_, _, cx| action(cx))
        .into_any_element()
}

fn install_hooks(cx: &mut App) {
    let result = match (install::claude_settings_path(), Command::current()) {
        (Some(path), Some(command)) => install::edit_file(&path, |text| install::install(text, &command)),
        _ => Err(install::Error::Io("no settings path".into())),
    };
    let message = match result {
        Ok(added) => t_with(cx, "widgets.agents.settings.installed", &[("count", &added.len())]),
        Err(e) => t_with(cx, "widgets.agents.settings.failed", &[("error", &e)]),
    };
    *cx.default_global::<InstallUi>() = InstallUi { previewing: false, message: Some(message) };
    live::changed(WidgetKind::Agents, cx);
}

fn uninstall_hooks(cx: &mut App) {
    let result = match install::claude_settings_path() {
        Some(path) => install::edit_file(&path, install::uninstall),
        None => Err(install::Error::Io("no settings path".into())),
    };
    let message = match result {
        Ok(removed) => t_with(cx, "widgets.agents.settings.removed", &[("count", &removed)]),
        Err(e) => t_with(cx, "widgets.agents.settings.failed", &[("error", &e)]),
    };
    *cx.default_global::<InstallUi>() = InstallUi { previewing: false, message: Some(message) };
    live::changed(WidgetKind::Agents, cx);
}

fn agent_row(
    look: &Look,
    agent: Agent,
    detail: Div,
    on: bool,
    enabled: bool,
    apply: fn(&mut AgentsSettings, bool),
) -> Div {
    let corner = look.px(look.theme.corners(7.0));
    let name: SharedString = agent.name().into();
    div()
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .p(look.px(10.0))
        .rounded(look.px(8.0))
        .bg(look.ink(0.03))
        .when(!enabled, |el| el.opacity(0.6))
        .child(
            div()
                .flex_none()
                .size(look.px(30.0))
                .rounded(corner)
                .shadow(vec![look.theme.ring(look.theme.tokens().colors.card_stroke)])
                .child(ui::agent_icon(look, agent, 30.0, Shape::Rounded(corner))),
        )
        .child(label(look, name.clone(), Some(detail)))
        .child(
            Toggle::new(SharedString::from(format!("agents-on:{}", agent.name())), on && enabled, name)
                .on_change(move |value, _, cx| set(cx, |s| apply(s, value))),
        )
}

fn agents(look: &Look, settings: &AgentsSettings, cx: &App) -> Div {
    let (hooks, path) = hook_status();
    let claude_sessions = count_of(Agent::Claude, cx);
    let claude_detail = match hooks {
        Status::Installed => t_with(
            cx,
            "widgets.agents.settings.hooksInstalled",
            &[("sessions", &plural(cx, "widgets.agents.sessions", claude_sessions as u64, &[]))],
        ),
        Status::Outdated => t(cx, "widgets.agents.settings.hooksOutdated"),
        Status::Missing => t(cx, "widgets.agents.settings.hooksMissing"),
        Status::Unreadable => t(cx, "widgets.agents.settings.hooksUnreadable"),
    };
    let codex_sessions = count_of(Agent::Codex, cx);
    let codex_detail = t_with(
        cx,
        "widgets.agents.settings.codexReading",
        &[("sessions", &plural(cx, "widgets.agents.sessions", codex_sessions as u64, &[]))],
    );
    let opencode_detail = t_with(
        cx,
        "widgets.agents.settings.codexReading",
        &[("sessions", &plural(cx, "widgets.agents.sessions", count_of(Agent::OpenCode, cx) as u64, &[]))],
    );
    let gemini = gemini_installed();
    let gemini_detail = if gemini {
        t(cx, "widgets.agents.settings.geminiDetected")
    } else {
        t(cx, "widgets.agents.settings.notInstalled")
    };
    let ui_state = cx.try_global::<InstallUi>();
    let previewing = ui_state.is_some_and(|u| u.previewing);
    let message = ui_state.and_then(|u| u.message.clone());

    let mut column = column(look, t(cx, "widgets.agents.settings.agents"), None, 240.0)
        .child(agent_row(
            look,
            Agent::Claude,
            status(look, hooks == Status::Installed, claude_detail),
            settings.claude,
            true,
            |s, v| s.claude = v,
        ))
        .child(agent_row(look, Agent::Codex, status(look, true, codex_detail), settings.codex, true, |s, v| {
            s.codex = v
        }))
        .child(agent_row(look, Agent::Gemini, status(look, gemini, gemini_detail), settings.gemini, gemini, |s, v| {
            s.gemini = v
        }))
        .child(agent_row(
            look,
            Agent::OpenCode,
            status(look, true, opencode_detail),
            settings.open_code,
            true,
            |s, v| s.open_code = v,
        ));
    if feed::pipe_failed(cx) {
        column = column.child(
            look.text(t(cx, "widgets.agents.settings.pipeFailed"), 11.0, ui::color(ui::DENY)).whitespace_normal(),
        );
    }
    if previewing {
        let preview = Command::current().map(|c| install::preview(&c)).unwrap_or_default();
        let target = t_with(cx, "widgets.agents.settings.previewTitle", &[("path", &path.unwrap_or_default())]);
        column = column
            .child(look.text(target, 11.0, look.secondary()).whitespace_normal())
            .child(
                div()
                    .id("agents-preview")
                    .max_h(look.px(180.0))
                    .overflow_y_scroll()
                    .p(look.px(8.0))
                    .rounded(look.px(6.0))
                    .bg(ui::color(ui::TERMINAL))
                    .font_family(ui::MONO)
                    .text_size(look.px(10.0))
                    .text_color(ui::color(0xE6E9EF))
                    .child(preview),
            )
            .child(look.text(t(cx, "widgets.agents.settings.previewNote"), 11.0, look.tertiary()).whitespace_normal())
            .child(
                div()
                    .flex()
                    .gap(look.px(8.0))
                    .child(
                        Button::primary("agents-install", t(cx, "widgets.agents.settings.install"))
                            .on_click(|_, cx| install_hooks(cx)),
                    )
                    .child(
                        Button::secondary("agents-install-cancel", t(cx, "widgets.agents.settings.cancel")).on_click(
                            |_, cx| {
                                cx.default_global::<InstallUi>().previewing = false;
                                live::changed(WidgetKind::Agents, cx);
                            },
                        ),
                    ),
            );
    } else {
        let open_preview: fn(&mut App) = |cx| {
            *cx.default_global::<InstallUi>() = InstallUi { previewing: true, message: None };
            live::changed(WidgetKind::Agents, cx);
        };
        let mut links = div().flex().flex_wrap().gap(look.px(16.0));
        links = match hooks {
            Status::Installed => links
                .child(link(
                    look,
                    "agents-reinstall",
                    "restart",
                    t(cx, "widgets.agents.settings.reinstall"),
                    open_preview,
                ))
                .child(link(
                    look,
                    "agents-uninstall",
                    "close",
                    t(cx, "widgets.agents.settings.uninstall"),
                    uninstall_hooks,
                )),
            Status::Outdated => links
                .child(link(
                    look,
                    "agents-reinstall",
                    "restart",
                    t(cx, "widgets.agents.settings.reinstall"),
                    open_preview,
                ))
                .child(link(
                    look,
                    "agents-uninstall",
                    "close",
                    t(cx, "widgets.agents.settings.uninstall"),
                    uninstall_hooks,
                )),
            Status::Missing => links.child(link(
                look,
                "agents-install-open",
                "restart",
                t(cx, "widgets.agents.settings.installHooks"),
                open_preview,
            )),
            Status::Unreadable => links,
        };
        column = column.child(links);
    }
    column.children(message.map(|m| look.text(m, 11.0, look.secondary()).whitespace_normal()))
}

/// Allow / Ask / Deny, the chosen one lifted in its colour.
fn segmented(look: &Look, category: Category, current: Rule, cx: &App) -> Div {
    let shadow = zuno_core::tokens::Shadow::new(0.0, 1.0, 2.0, look.theme.tokens().colors.shadow);
    let options = [
        (Rule::Allow, "widgets.agents.rule.allow", ui::color(ui::ALLOW)),
        (Rule::Ask, "widgets.agents.rule.ask", look.primary()),
        (Rule::Deny, "widgets.agents.rule.deny", ui::color(ui::DENY)),
    ];
    let group = SharedString::from(format!("agents-rule-{}", category.key()));
    let chosen = options.iter().position(|(rule, ..)| *rule == current).unwrap_or(0);
    let card = div().size_full().rounded(look.px(4.0)).bg(look.card()).shadow(vec![look.theme.shadow(&shadow)]);
    let mut card = Some(Lit::new(group.clone(), chosen, card));
    // The card glides from one to another behind the labels.
    let places = (0..options.len())
        .map(|i| div().relative().flex_1().children(if i == chosen { card.take() } else { None }))
        .collect::<Vec<_>>();
    let places = div().absolute().inset(look.px(2.0)).flex().children(places);
    let track = div().relative().flex().flex_none().w(look.px(200.0)).p(look.px(2.0)).rounded(look.px(6.0));
    track.bg(look.ink(0.04)).child(places).children(options.into_iter().enumerate().map(|(i, (rule, key, tint))| {
        let selected = rule == current;
        let mut text = look.text(t(cx, key), 12.0, if selected { tint } else { look.secondary() });
        if selected {
            text = text.font_weight(look.semibold());
        }
        div()
            .id((group.clone(), i))
            .flex_1()
            .h(look.px(22.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(text)
            .on_click(move |_, _, cx| set(cx, |s| s.rules.set(category, rule)))
    }))
}

fn permissions(look: &Look, settings: &AgentsSettings, cx: &App) -> Div {
    let rows = Category::ALL.into_iter().map(|category| {
        let key = category.key();
        let glyph = if category == Category::EditFiles { "pen" } else { key };
        div()
            .flex()
            .items_center()
            .gap(look.px(10.0))
            .child(ui::icon(look, glyph, 15.0, look.secondary()))
            .child(label(
                look,
                t(cx, &format!("widgets.agents.category.{key}")),
                Some(look.text(t(cx, &format!("widgets.agents.category.{key}.desc")), 11.0, look.tertiary())),
            ))
            .child(segmented(look, category, settings.rules.get(category), cx))
    });
    let wait = t(cx, "widgets.agents.settings.wait");
    let waits = AgentsSettings::TIMEOUTS
        .into_iter()
        .map(|secs| {
            let text = if secs < 60 {
                t_with(cx, "widgets.agents.settings.seconds", &[("count", &secs)])
            } else {
                plural(cx, "widgets.agents.settings.minutes", u64::from(secs / 60), &[])
            };
            (secs, text)
        })
        .collect();
    let then = t(cx, "widgets.agents.settings.then");
    let thens = vec![
        (Then::Deny, t(cx, "widgets.agents.rule.deny")),
        (Then::AskInTerminal, t(cx, "widgets.agents.settings.requests.terminal")),
    ];
    column(look, t(cx, "widgets.agents.settings.permissions"), Some(t(cx, "widgets.agents.settings.everyAgent")), 340.0)
        .children(rows)
        .child(rule_line(look))
        .child(
            div()
                .flex()
                .gap(look.px(10.0))
                .child(field(look, wait.clone()).flex_1().child(dropdown(
                    "agents-wait",
                    wait,
                    waits,
                    settings.timeout_secs,
                    |s, v| s.timeout_secs = v,
                )))
                .child(field(look, then.clone()).flex_1().child(dropdown(
                    "agents-then",
                    then,
                    thens,
                    settings.then,
                    |s, v| s.then = v,
                ))),
        )
}

fn checkbox(
    look: &Look,
    id: &'static str,
    title: SharedString,
    on: bool,
    apply: fn(&mut AgentsSettings, bool),
) -> AnyElement {
    let accent = look.theme.tokens().colors.accent;
    let box_ =
        div().flex_none().size(look.px(16.0)).rounded(look.px(4.0)).flex().items_center().justify_center().map(|el| {
            if on {
                el.bg(zuno_ui::theme::hsla(accent)).child(ui::icon(look, "tick", 12.0, rgb(0xFFFFFF).into()))
            } else {
                el.border_1().border_color(look.ink(0.25)).bg(look.card())
            }
        });
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(look.px(10.0))
        .cursor_pointer()
        .child(box_)
        .child(look.text(title, 12.0, look.primary()))
        .on_click(move |_, _, cx| set(cx, |s| apply(s, !on)))
        .into_any_element()
}

fn sessions(look: &Look, settings: &AgentsSettings, cx: &App) -> Div {
    let keep = t(cx, "widgets.agents.settings.keep");
    let keeps = AgentsSettings::KEEP
        .into_iter()
        .map(|m| {
            let text = if m < 60 {
                plural(cx, "widgets.agents.settings.minutes", u64::from(m), &[])
            } else {
                plural(cx, "widgets.agents.settings.hours", u64::from(m / 60), &[])
            };
            (m, text)
        })
        .collect();
    let open = t(cx, "widgets.agents.settings.openOnClick");
    column(look, t(cx, "widgets.agents.settings.sessions"), None, 220.0)
        .child(checkbox(
            look,
            "agents-command",
            t(cx, "widgets.agents.settings.showCommand"),
            settings.show_command,
            |s, v| s.show_command = v,
        ))
        .child(checkbox(look, "agents-diff", t(cx, "widgets.agents.settings.showDiff"), settings.show_diff, |s, v| {
            s.show_diff = v
        }))
        .child(checkbox(
            look,
            "agents-group",
            t(cx, "widgets.agents.settings.group"),
            settings.group_by_project,
            |s, v| s.group_by_project = v,
        ))
        .child(checkbox(
            look,
            "agents-tokens",
            t(cx, "widgets.agents.settings.showTokens"),
            settings.show_tokens,
            |s, v| s.show_tokens = v,
        ))
        .child(rule_line(look))
        .child(
            field(look, keep.clone())
                .child(dropdown("agents-keep", keep, keeps, settings.keep_minutes, |s, v| s.keep_minutes = v)),
        )
        .child(div().flex().items_center().child(label(look, open.clone(), None)).child(toggle(
            "agents-open",
            open,
            settings.open_on_click,
            |s, v| s.open_on_click = v,
        )))
}
