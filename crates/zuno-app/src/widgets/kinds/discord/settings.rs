//! Settings › Widgets › Discord: which notifications reach the widget, the servers and favourite
//! people, and what stays private. Self-contained so the settings view only places it.

use gpui_base::input::InputEvent;
use zuno_core::{
    discord::avatar_color,
    widgets::{DiscordSettings, discord::Keep},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, Entity, Hsla, IntoElement as _, ParentElement as _, SharedString, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, rgb, svg,
};
use zuno_ui::{
    InputState,
    components::{Dropdown, Glyph, SearchInput, Toggle},
    i18n::{t, t_with},
    style::focus_ring,
    theme::hsla,
};

use super::{
    feed::{self, Status},
    ui::{Paint, blurple},
};
use crate::{
    hub::{self, ui as hub_ui},
    state::Store,
};

fn set(cx: &mut App, f: impl FnOnce(&mut DiscordSettings)) {
    hub::edit(cx, |c| c.edit_discord(f));
}

/// The page's options card (for the shared header) and its panes. `None` when the widget is not
/// placed.
pub fn panes(window: &mut Window, cx: &mut App) -> Option<(AnyElement, AnyElement)> {
    let settings = Store::of(cx).config.discord().cloned()?;
    let paint = Paint::of(cx);
    let columns = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(paint.px(12.0))
        .child(what(&paint, &settings, window, cx))
        .child(servers(&paint, &settings, window, cx))
        .child(privacy(&paint, &settings, cx));
    let status = feed::data(cx).status;
    let columns = div().flex().flex_col().gap(paint.px(12.0)).child(columns).when(status == Status::Denied, |el| {
        el.child(paint.text(t(cx, "widgets.discord.denied"), 12.0, paint.secondary()).whitespace_normal())
    });
    Some((options(&paint, &settings, cx).into_any_element(), columns.into_any_element()))
}

fn card(paint: &Paint) -> Div {
    let theme = &paint.theme;
    let c = &theme.tokens().colors;
    div()
        .flex()
        .flex_col()
        .gap(paint.px(10.0))
        .p(paint.px(14.0))
        .rounded(paint.px(8.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(vec![theme.ring(c.card_stroke)])
}

fn column(paint: &Paint) -> Div {
    card(paint).flex_1().min_w(paint.px(260.0))
}

fn title(paint: &Paint, text: SharedString) -> Div {
    paint.text(text, 13.0, paint.primary()).font_weight(paint.theme.semibold())
}

fn label(paint: &Paint, title: SharedString, description: Option<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(paint.text(title, 12.0, paint.primary()).whitespace_normal())
        .children(description.map(|d| paint.text(d, 11.0, paint.tertiary()).whitespace_normal()))
}

fn row(paint: &Paint) -> Div {
    div().flex().items_center().gap(paint.px(10.0))
}

fn rule(paint: &Paint) -> Div {
    div().h(paint.px(1.0)).bg(paint.ink(0.06))
}

fn toggle(id: impl Into<ElementId>, name: SharedString, on: bool, apply: fn(&mut DiscordSettings, bool)) -> Toggle {
    Toggle::new(id, on, name).on_change(move |value, _, cx| set(cx, |s| apply(s, value)))
}

fn options(paint: &Paint, settings: &DiscordSettings, cx: &App) -> Div {
    let field = |title: SharedString| {
        div().flex().flex_col().gap(paint.px(4.0)).child(paint.text(title, 11.0, paint.tertiary()))
    };
    let from = t(cx, "widgets.discord.settings.readFrom");
    let keep = t(cx, "widgets.discord.settings.keep");
    let keeps: Vec<SharedString> = Keep::ALL
        .into_iter()
        .map(|k| {
            let key = match k {
                Keep::Quarter => "quarter",
                Keep::Hour => "hour",
                Keep::FourHours => "fourHours",
                Keep::Day => "day",
            };
            t(cx, &format!("widgets.discord.keep.{key}"))
        })
        .collect();
    let selected = Keep::ALL.iter().position(|k| *k == settings.keep).unwrap_or(0);
    let switch = |id: &'static str, key: &str, on, apply: fn(&mut DiscordSettings, bool)| {
        let name = t(cx, key);
        row(paint).child(toggle(id, name.clone(), on, apply)).child(paint.text(name, 12.0, paint.primary()))
    };
    card(paint)
        .flex_none()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(paint.px(16.0))
        .child(field(from.clone()).child(Dropdown::new(
            "discord-source",
            vec![t(cx, "widgets.discord.settings.source")],
            0,
            from,
        )))
        .child(field(keep.clone()).child(Dropdown::new("discord-keep", keeps, selected, keep).on_change(|i, _, cx| {
            if let Some(&value) = Keep::ALL.get(i) {
                set(cx, |s| s.keep = value);
            }
        })))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(paint.px(6.0))
                .child(switch("discord-text", "widgets.discord.settings.showText", settings.show_text, |s, v| {
                    s.show_text = v
                }))
                .child(switch("discord-badge", "widgets.discord.settings.badge", settings.badge, |s, v| s.badge = v)),
        )
}

fn check(
    paint: &Paint,
    id: &'static str,
    text: SharedString,
    on: bool,
    apply: Option<fn(&mut DiscordSettings, bool)>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let theme = &paint.theme;
    let c = &theme.tokens().colors;
    let handler = apply.map(|apply| hub_ui::handler(move |_, cx| set(cx, |s| apply(s, !on))));
    let enabled = handler.is_some();
    let (el, i) = hub_ui::interactive(id, text.clone(), handler, window, cx);
    let boxed = div()
        .flex_none()
        .size(paint.px(16.0))
        .rounded(paint.px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |el| {
            el.bg(hsla(c.accent)).child(
                svg()
                    .path(zuno_core::icons::style_path(theme.tokens().icons, "actions", "checkRead"))
                    .size(paint.px(12.0))
                    .text_color(hsla(c.text_on_accent)),
            )
        })
        .when(!on, |el| el.border_1().border_color(hsla(c.stroke_strong)));
    el.flex()
        .items_center()
        .gap(paint.px(8.0))
        .ml(paint.px(38.0))
        .rounded(theme.radius_control())
        .when(!enabled, |el| el.opacity(0.45))
        .child(boxed)
        .child(paint.text(text, 11.0, paint.primary()).whitespace_normal().min_w_0())
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)))
        .into_any_element()
}

/// One "What to show" group: tile, title and description, switch.
#[allow(clippy::too_many_arguments)]
fn group(
    paint: &Paint,
    id: &'static str,
    glyph: &str,
    color: Hsla,
    key: &str,
    on: bool,
    apply: fn(&mut DiscordSettings, bool),
    cx: &App,
) -> Div {
    let name = t(cx, &format!("widgets.discord.settings.{key}"));
    let description = t(cx, &format!("widgets.discord.settings.{key}.desc"));
    let tile = div()
        .flex_none()
        .size(paint.px(28.0))
        .rounded(paint.px(6.0))
        .bg(Hsla { a: 0.10, ..color })
        .flex()
        .items_center()
        .justify_center()
        .child(paint.icon(glyph, 15.0, color));
    row(paint).child(tile).child(label(paint, name.clone(), Some(description))).child(toggle(id, name, on, apply))
}

fn what(paint: &Paint, s: &DiscordSettings, window: &mut Window, cx: &mut App) -> Div {
    let gray = paint.secondary();
    let group_dms = check(
        paint,
        "discord-group-dms",
        t(cx, "widgets.discord.settings.groupDms"),
        s.group_dms,
        Some(|s, v| s.group_dms = v),
        window,
        cx,
    );
    // Discord's toast does not tell a role mention from a mention of the user.
    let roles = check(paint, "discord-roles", t(cx, "widgets.discord.settings.roles"), false, None, window, cx);
    let everyone = check(
        paint,
        "discord-everyone",
        t(cx, "widgets.discord.settings.everyone"),
        s.everyone,
        Some(|s, v| s.everyone = v),
        window,
        cx,
    );
    let chosen = check(
        paint,
        "discord-chosen",
        t(cx, "widgets.discord.settings.onlyChosen"),
        s.only_chosen,
        Some(|s, v| s.only_chosen = v),
        window,
        cx,
    );
    column(paint)
        .child(title(paint, t(cx, "widgets.discord.settings.what")))
        .child(group(paint, "discord-direct", "letter", blurple(), "direct", s.direct, |s, v| s.direct = v, cx))
        .child(group_dms)
        .child(rule(paint))
        .child(group(
            paint,
            "discord-mentions",
            "mention",
            rgb(0xD97706).into(),
            "mentions",
            s.mentions,
            |s, v| s.mentions = v,
            cx,
        ))
        .child(roles)
        .child(
            paint
                .text(t(cx, "widgets.discord.settings.roles.hint"), 10.0, paint.tertiary())
                .whitespace_normal()
                .ml(paint.px(38.0)),
        )
        .child(everyone)
        .child(rule(paint))
        .child(group(
            paint,
            "discord-server-messages",
            "hashtag",
            gray,
            "server",
            s.server_messages,
            |s, v| s.server_messages = v,
            cx,
        ))
        .child(chosen)
        .child(rule(paint))
        .child(group(
            paint,
            "discord-images",
            "gallery",
            rgb(0x16A34A).into(),
            "images",
            s.images,
            |s, v| s.images = v,
            cx,
        ))
}

/// The "add a favourite" field.
struct Adding {
    open: bool,
    input: Entity<InputState>,
    _events: Subscription,
}

fn add_favourite(cx: &mut App, name: &str) {
    let name = name.to_string();
    set(cx, |s| {
        s.add_favourite(&name);
    });
}

fn servers(paint: &Paint, settings: &DiscordSettings, window: &mut Window, cx: &mut App) -> Div {
    let (seen, people) = feed::seen(cx);
    let header = row(paint)
        .gap(paint.px(6.0))
        .child(title(paint, t(cx, "widgets.discord.settings.servers")))
        .child(paint.text(settings.servers.len().to_string(), 11.0, paint.tertiary()));
    let mut list = column(paint).child(header);
    if settings.servers.is_empty() {
        let hint = t(cx, "widgets.discord.settings.servers.empty");
        list = list.child(paint.text(hint, 11.0, paint.tertiary()).whitespace_normal());
    }
    for server in &settings.servers {
        let channels = seen
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(&server.name))
            .map(|(_, channels)| channels.iter().map(|c| format!("# {c}")).collect::<Vec<_>>().join(", "));
        let description = channels.map_or_else(|| t(cx, "widgets.discord.settings.servers.quiet"), Into::into);
        let name: SharedString = server.name.clone().into();
        let target = server.name.clone();
        let tile = paint.server_tile(&server.name, 28.0, 7.0);
        let info = label(paint, name.clone(), Some(description));
        list = list.child(
            row(paint)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(paint.px(10.0))
                        .flex_1()
                        .min_w_0()
                        .when(!server.on, |el| el.opacity(0.55))
                        .child(tile)
                        .child(info),
                )
                .child(Toggle::new(SharedString::from(format!("discord-server:{name}")), server.on, name).on_change(
                    move |value, _, cx| {
                        set(cx, |s| {
                            if let Some(server) = s.servers.iter_mut().find(|s| s.name == target) {
                                server.on = value;
                            }
                        })
                    },
                )),
        );
    }

    let adding = window.use_keyed_state(ElementId::from("discord-add"), cx, |window, cx| {
        let input = SearchInput::state(window, cx);
        let events = cx.subscribe_in(&input, window, |this: &mut Adding, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                let name = input.read(cx).value().trim().to_string();
                input.update(cx, |input, cx| input.set_value("", window, cx));
                this.open = false;
                add_favourite(cx, &name);
                cx.notify();
            }
        });
        Adding { open: false, input, _events: events }
    });
    let (open, input) = (adding.read(cx).open, adding.read(cx).input.clone());
    let add = {
        let adding = adding.clone();
        let text = t(cx, "widgets.discord.settings.add");
        let handler = hub_ui::handler(move |window, cx| {
            adding.update(cx, |a, cx| {
                a.open = !a.open;
                if a.open {
                    a.input.update(cx, |input, cx| input.focus(window, cx));
                }
                cx.notify();
            })
        });
        let (el, i) = hub_ui::interactive("discord-add-button", text.clone(), Some(handler), window, cx);
        let accent = hsla(paint.theme.tokens().colors.accent);
        el.flex()
            .items_center()
            .gap(paint.px(4.0))
            .rounded(paint.theme.radius_control())
            .child(Glyph::new("plus").size(12.0).color(accent))
            .child(paint.text(text, 11.0, accent))
            .when(i.ring, |el| el.child(focus_ring(&paint.theme, paint.theme.radius_control(), 1.0)))
    };
    list = list.child(rule(paint)).child(
        row(paint).justify_between().child(title(paint, t(cx, "widgets.discord.settings.favourites"))).child(add),
    );

    let mut circles = div().flex().flex_wrap().items_center().gap(paint.px(4.0));
    for (i, who) in settings.favourites.iter().enumerate() {
        let target = who.clone();
        let handler = hub_ui::handler(move |_, cx| set(cx, |s| s.remove_favourite(&target)));
        let name = t_with(cx, "widgets.discord.settings.remove", &[("name", who)]);
        let (el, i_) = hub_ui::interactive(("discord-fav", i), name, Some(handler), window, cx);
        circles = circles.child(
            el.rounded_full()
                .opacity(1.0 - 0.35 * i_.hover)
                .child(paint.avatar(who, 24.0))
                .when(i_.ring, |el| el.child(focus_ring(&paint.theme, paint.px(12.0), 1.0))),
        );
    }
    let hint = t(cx, "widgets.discord.settings.favourites.hint");
    list = list.child(
        row(paint)
            .child(circles.when(settings.favourites.is_empty(), |el| el.hidden()))
            .child(paint.text(hint, 11.0, paint.tertiary()).whitespace_normal().flex_1().min_w_0()),
    );
    if open {
        let placeholder = t(cx, "widgets.discord.settings.add.name");
        list = list.child(hub_ui::field(&input, placeholder, 30.0, window, cx));
        let mut suggestions = div().flex().flex_wrap().gap(paint.px(6.0));
        for (i, who) in people.iter().filter(|w| !settings.is_favourite(w)).take(6).enumerate() {
            let target = who.clone();
            let adding = adding.clone();
            let handler = hub_ui::handler(move |_, cx| {
                add_favourite(cx, &target);
                adding.update(cx, |a, cx| {
                    a.open = false;
                    cx.notify();
                })
            });
            let (el, i_) = hub_ui::interactive(("discord-suggest", i), who.clone(), Some(handler), window, cx);
            let dot = div().flex_none().size(paint.px(8.0)).rounded_full().bg(rgb(avatar_color(who)));
            suggestions = suggestions.child(
                el.flex()
                    .items_center()
                    .gap(paint.px(5.0))
                    .px(paint.px(8.0))
                    .py(paint.px(3.0))
                    .rounded(paint.theme.radius_control())
                    .bg(paint.ink(0.04 + 0.04 * i_.hover))
                    .child(dot)
                    .child(paint.text(who.clone(), 11.0, paint.primary()))
                    .when(i_.ring, |el| el.child(focus_ring(&paint.theme, paint.theme.radius_control(), 1.0))),
            );
        }
        list = list.child(suggestions);
    }
    list
}

fn privacy(paint: &Paint, settings: &DiscordSettings, cx: &App) -> Div {
    let switch = |id: &'static str, key: &str, on, apply: fn(&mut DiscordSettings, bool)| {
        let name = t(cx, key);
        row(paint).child(label(paint, name.clone(), None)).child(toggle(id, name, on, apply))
    };
    let opens = t(cx, "widgets.discord.settings.opens");
    column(paint)
        .child(title(paint, t(cx, "widgets.discord.settings.privacy")))
        .child(switch("discord-blur", "widgets.discord.settings.blur", settings.blur_until_hover, |s, v| {
            s.blur_until_hover = v
        }))
        .child(switch("discord-sharing", "widgets.discord.settings.sharing", settings.hide_while_sharing, |s, v| {
            s.hide_while_sharing = v
        }))
        .child(switch("discord-focus", "widgets.discord.settings.focus", settings.hide_in_focus, |s, v| {
            s.hide_in_focus = v
        }))
        .child(rule(paint))
        .child(paint.text(opens.clone(), 11.0, paint.tertiary()))
        .child(Dropdown::new("discord-opens", vec![t(cx, "widgets.discord.settings.opens.app")], 0, opens))
        .child(
            row(paint)
                .items_start()
                .gap(paint.px(6.0))
                .child(Glyph::new("info").size(13.0).color(paint.tertiary()))
                .child(
                    paint
                        .text(t(cx, "widgets.discord.settings.note"), 11.0, paint.tertiary())
                        .whitespace_normal()
                        .min_w_0(),
                ),
        )
}
