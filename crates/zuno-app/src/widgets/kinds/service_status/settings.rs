//! Settings › Widgets › Service status: the official pages, the user's own URLs and when to be
//! told about them. Self-contained so the settings view only places it.

use zuno_core::widgets::{
    QuietHours, ServiceStatusSettings,
    service_status::{DockShows, Method, Official, UrlCheck},
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    components::{Button, Glyph},
    i18n::{plural, t, t_with},
    theme::hsla,
};

use super::{
    feed::{self, Logo},
    parts::logo,
};
use crate::{
    hub,
    state::Store,
    widgets::kinds::netui::{self, Look, card, column, dropdown, field, label, row, rule, toggle},
};

fn set(cx: &mut App, f: impl FnOnce(&mut ServiceStatusSettings)) {
    hub::edit(cx, |c| c.edit_service_status(f));
}

/// The page's options card (for the shared header) and its three panes. `None` when the widget is
/// not placed.
pub fn panes(window: &mut Window, cx: &mut App) -> Option<(AnyElement, AnyElement)> {
    let settings = Store::of(cx).config.service_status().cloned()?;
    let look = Look::new(cx);
    let selected = window.use_keyed_state(ElementId::from("status-selected"), cx, |_, _| None::<String>);
    let columns = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(look.px(8.0))
        .child(official(&look, &settings, window, cx))
        .child(urls(&look, &settings, &selected, window, cx))
        .child(notify(&look, &settings, cx))
        .into_any_element();
    Some((options(&look, &settings, cx).into_any_element(), columns))
}

fn minutes(cx: &App, secs: u32) -> SharedString {
    if secs < 60 {
        t_with(cx, "widgets.serviceStatus.seconds", &[("count", &secs)])
    } else {
        plural(cx, "widgets.serviceStatus.minutes", u64::from(secs / 60), &[])
    }
}

fn options(look: &Look, settings: &ServiceStatusSettings, cx: &App) -> Div {
    let every = t(cx, "widgets.serviceStatus.settings.checkEvery");
    let dock = t(cx, "widgets.serviceStatus.settings.dockShows");
    let range = t(cx, "widgets.serviceStatus.settings.range");
    let checks = ServiceStatusSettings::CHECK_SECS.map(|s| (s, minutes(cx, s))).to_vec();
    let docks = [(DockShows::Incidents, "incidents"), (DockShows::Always, "always"), (DockShows::Never, "never")]
        .map(|(v, k)| (v, t(cx, &format!("widgets.serviceStatus.settings.dockShows.{k}"))))
        .to_vec();
    let ranges = ServiceStatusSettings::RANGE_DAYS
        .map(|d| (d, plural(cx, "widgets.serviceStatus.settings.days", u64::from(d), &[])))
        .to_vec();
    card(look)
        .flex_none()
        .flex_row()
        .flex_wrap()
        .gap(look.px(16.0))
        .child(field(look, every.clone()).child(dropdown(
            "status-every",
            every,
            checks,
            &settings.check_secs,
            |v, cx| set(cx, |s| s.check_secs = v),
        )))
        .child(
            field(look, dock.clone())
                .child(dropdown("status-dock", dock, docks, &settings.dock, |v, cx| set(cx, |s| s.dock = v))),
        )
        .child(field(look, range.clone()).child(dropdown(
            "status-range",
            range,
            ranges,
            &settings.range_days,
            |v, cx| set(cx, |s| s.range_days = v),
        )))
}

/// The "+ Add" link of a pane header.
fn add_button(id: &'static str, text: SharedString, on_click: impl Fn(&mut Window, &mut App) + 'static) -> AnyElement {
    Button::subtle(id, text).glyph("plus").on_click(on_click).into_any_element()
}

// ---- Official status pages --------------------------------------------------------------------------

fn official(look: &Look, settings: &ServiceStatusSettings, window: &mut Window, cx: &mut App) -> Div {
    let adding = window.use_keyed_state(ElementId::from("status-adding"), cx, |_, _| false);
    let open = *adding.read(cx);
    let toggle_adding = adding.clone();
    let rows = settings.services.iter().map(|service| service_row(look, service, cx));
    let mut pane = column(
        look,
        t(cx, "widgets.serviceStatus.settings.official"),
        Some(add_button("status-add", t(cx, "widgets.serviceStatus.settings.add"), move |_, cx| {
            toggle_adding.update(cx, |open, cx| {
                *open = !*open;
                cx.notify();
            });
        })),
        290.0,
    )
    .children(rows);
    if open {
        let done = adding.clone();
        pane = pane.child(netui::text_field(
            "status-add-field",
            "",
            t(cx, "widgets.serviceStatus.settings.addPlaceholder"),
            move |text, input, window, cx| {
                if text.is_empty() {
                    return;
                }
                let url = normalize(&text);
                if zuno_core::net::http::parse_url(&url).is_none() {
                    return;
                }
                set(cx, |s| {
                    if s.services.iter().all(|o| o.url.trim_end_matches('/') != url.trim_end_matches('/')) {
                        let id = s.next_id("page");
                        s.services.push(Official {
                            id,
                            name: String::new(),
                            url: url.trim_end_matches('/').to_string(),
                            enabled: true,
                        });
                    }
                });
                input.update(cx, |input, cx| input.set_value("", window, cx));
                done.update(cx, |open, cx| {
                    *open = false;
                    cx.notify();
                });
            },
            window,
            cx,
        ));
    }
    pane.child(
        row(look)
            .items_start()
            .gap(look.px(6.0))
            .child(Glyph::new("info").size(14.0).color(hsla(look.theme.tokens().colors.text_tertiary)))
            .child(
                look.text(t(cx, "widgets.serviceStatus.settings.anyStatuspage"), 11.0, look.tertiary())
                    .whitespace_normal()
                    .min_w_0(),
            ),
    )
}

/// `my-site.dev` → `https://my-site.dev`.
fn normalize(text: &str) -> String {
    let text = text.trim();
    if text.contains("://") { text.to_string() } else { format!("https://{text}") }
}

fn service_row(look: &Look, service: &Official, cx: &App) -> Div {
    let id = service.id.clone();
    let custom = !ServiceStatusSettings::default().services.iter().any(|s| s.id == service.id);
    let name = if service.name.is_empty() { service.host().to_string() } else { service.name.clone() };
    let feed_row = feed::overview(cx).and_then(|o| o.rows.into_iter().find(|r| r.id == service.id));
    let mark = match &feed_row {
        Some(r) => logo(look, r, 28.0),
        None => {
            let known = match service.id.as_str() {
                "claude" | "github" | "discord" | "openai" | "cloudflare" => Logo::Brand(match service.id.as_str() {
                    "claude" => "claude",
                    "github" => "github",
                    "discord" => "discord",
                    "openai" => "openai",
                    _ => "cloudflare",
                }),
                _ => Logo::Server,
            };
            let stand_in = feed::Row {
                id: service.id.clone(),
                name: name.clone(),
                logo: known,
                official: true,
                host: service.host().to_string(),
                health: zuno_core::service_status::Health::Unknown,
                incident: None,
                description: String::new(),
                series: Default::default(),
                latency_ms: None,
                link: service.url.clone(),
                known: false,
            };
            logo(look, &stand_in, 28.0)
        }
    };
    let toggled = id.clone();
    let removed = id.clone();
    row(look)
        .p(look.px(6.0))
        .rounded(look.px(8.0))
        .child(div().flex_none().size(look.px(30.0)).flex().items_center().justify_center().child(mark))
        .child(label(look, name.clone().into(), Some(service.host().to_string().into())))
        .when(custom, |el| {
            el.child(
                div()
                    .id(SharedString::from(format!("status-remove:{id}")))
                    .cursor_pointer()
                    .child(Glyph::new("close").size(14.0).color(look.tertiary()))
                    .on_click(move |_, _, cx| {
                        let removed = removed.clone();
                        set(cx, |s| s.services.retain(|o| o.id != removed));
                    }),
            )
        })
        .child(toggle(
            SharedString::from(format!("status-official:{id}")),
            name.into(),
            service.enabled,
            move |on, cx| {
                let toggled = toggled.clone();
                set(cx, |s| {
                    if let Some(o) = s.services.iter_mut().find(|o| o.id == toggled) {
                        o.enabled = on;
                    }
                })
            },
        ))
}

// ---- The user's own URLs ----------------------------------------------------------------------------

fn summary(check: &UrlCheck, cx: &App) -> SharedString {
    let method = match check.method {
        Method::Get => "GET",
        Method::Head => "HEAD",
    };
    t_with(
        cx,
        "widgets.serviceStatus.settings.urlSummary",
        &[("method", &method), ("status", &check.expect_status), ("every", &minutes(cx, check.interval_secs))],
    )
}

fn urls(
    look: &Look,
    settings: &ServiceStatusSettings,
    selected: &Entity<Option<String>>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let current = selected
        .read(cx)
        .clone()
        .filter(|id| settings.urls.iter().any(|u| &u.id == id))
        .or_else(|| settings.urls.first().map(|u| u.id.clone()));
    let add_selected = selected.clone();
    let mut pane = column(
        look,
        t(cx, "widgets.serviceStatus.settings.yours"),
        Some(add_button("status-add-url", t(cx, "widgets.serviceStatus.settings.addUrl"), move |_, cx| {
            let mut created = String::new();
            set(cx, |s| {
                created = s.next_id("url");
                s.urls.push(UrlCheck { id: created.clone(), url: "https://".into(), ..UrlCheck::default() });
            });
            add_selected.update(cx, |selected, cx| {
                *selected = Some(created);
                cx.notify();
            });
        })),
        330.0,
    );
    let health = feed::overview(cx);
    for (i, check) in settings.urls.iter().enumerate() {
        let is_current = current.as_deref() == Some(check.id.as_str());
        let pick = selected.clone();
        let id = check.id.clone();
        let stand_in = health.as_ref().and_then(|o| o.rows.iter().find(|r| r.id == check.id).cloned());
        let mark = match stand_in {
            Some(r) => logo(look, &r, 18.0),
            None => netui::icon(look, "globe", 16.0, look.secondary()),
        };
        pane = pane.child(
            row(look)
                .id(("status-url-row", i))
                .cursor_pointer()
                .p(look.px(8.0))
                .rounded(look.px(8.0))
                .when(is_current, |el| el.bg(hsla(look.theme.tokens().colors.accent_glow)))
                .when(!is_current, |el| el.bg(look.ink(0.03)))
                .child(mark)
                .child(label(look, check.label().into(), Some(summary(check, cx))))
                .child(Glyph::new("chevronRight").size(14.0).color(look.tertiary()))
                .on_click(move |_, _, cx| {
                    let id = id.clone();
                    pick.update(cx, |selected, cx| {
                        *selected = Some(id);
                        cx.notify();
                    });
                }),
        );
    }
    if settings.urls.is_empty() {
        pane = pane.child(look.text(t(cx, "widgets.serviceStatus.settings.noUrls"), 11.0, look.tertiary()));
    }
    if let Some(check) = current.and_then(|id| settings.urls.iter().find(|u| u.id == id)) {
        pane = pane.child(rule(look)).child(url_form(look, check, selected, window, cx));
    }
    pane
}

/// The edit form of the selected URL.
fn url_form(
    look: &Look,
    check: &UrlCheck,
    selected: &Entity<Option<String>>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let id = check.id.clone();
    let text = |key: &'static str,
                value: &str,
                title: SharedString,
                apply: fn(&mut UrlCheck, String),
                window: &mut Window,
                cx: &mut App| {
        let id = id.clone();
        field(look, title.clone()).child(netui::text_field(
            SharedString::from(format!("status-{key}:{id}")),
            value,
            title,
            move |text, _, _, cx| {
                let id = id.clone();
                set(cx, |s| {
                    if let Some(u) = s.urls.iter_mut().find(|u| u.id == id) {
                        apply(u, text);
                    }
                })
            },
            window,
            cx,
        ))
    };
    let method_label = t(cx, "widgets.serviceStatus.settings.method");
    let every_label = t(cx, "widgets.serviceStatus.settings.checkEvery");
    let method_id = id.clone();
    let every_id = id.clone();
    let every = [30u32, 60, 120, 300, 600].map(|s| (s, minutes(cx, s))).to_vec();
    let remove_id = id.clone();
    let after_remove = selected.clone();
    div()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .child(text(
            "url",
            &check.url,
            t(cx, "widgets.serviceStatus.settings.url"),
            |u, v| u.url = normalize(&v),
            window,
            cx,
        ))
        .child(
            row(look)
                .items_start()
                .child(div().flex_1().child(text(
                    "name",
                    &check.name,
                    t(cx, "widgets.serviceStatus.settings.name"),
                    |u, v| u.name = v,
                    window,
                    cx,
                )))
                .child(field(look, method_label.clone()).child(dropdown(
                    "status-method",
                    method_label,
                    vec![(Method::Get, "GET".into()), (Method::Head, "HEAD".into())],
                    &check.method,
                    move |v, cx| {
                        let id = method_id.clone();
                        set(cx, |s| {
                            if let Some(u) = s.urls.iter_mut().find(|u| u.id == id) {
                                u.method = v;
                            }
                        })
                    },
                ))),
        )
        .child(
            row(look)
                .items_start()
                .child(div().flex_1().child(text(
                    "expect",
                    &check.expect_status.to_string(),
                    t(cx, "widgets.serviceStatus.settings.expected"),
                    |u, v| {
                        if let Ok(code) = v.parse::<u16>() {
                            if (100..600).contains(&code) {
                                u.expect_status = code;
                            }
                        }
                    },
                    window,
                    cx,
                )))
                .child(div().flex_1().child(text(
                    "timeout",
                    &check.timeout_secs.to_string(),
                    t(cx, "widgets.serviceStatus.settings.timeout"),
                    |u, v| {
                        if let Ok(secs) = v.parse::<u32>() {
                            u.timeout_secs = secs.clamp(1, 60);
                        }
                    },
                    window,
                    cx,
                )))
                .child(field(look, every_label.clone()).child(dropdown(
                    "status-url-every",
                    every_label,
                    every,
                    &check.interval_secs,
                    move |v, cx| {
                        let id = every_id.clone();
                        set(cx, |s| {
                            if let Some(u) = s.urls.iter_mut().find(|u| u.id == id) {
                                u.interval_secs = v;
                            }
                        })
                    },
                ))),
        )
        .child(text(
            "contains",
            &check.contains,
            t(cx, "widgets.serviceStatus.settings.contains"),
            |u, v| u.contains = v,
            window,
            cx,
        ))
        .child(div().flex().justify_end().child(
            Button::subtle("status-remove-url", t(cx, "widgets.serviceStatus.settings.removeUrl")).danger().on_click(
                move |_, cx| {
                    let id = remove_id.clone();
                    set(cx, |s| s.urls.retain(|u| u.id != id));
                    after_remove.update(cx, |selected, cx| {
                        *selected = None;
                        cx.notify();
                    });
                },
            ),
        ))
}

// ---- Alerts -----------------------------------------------------------------------------------------

fn notify(look: &Look, settings: &ServiceStatusSettings, cx: &App) -> Div {
    let switch =
        |id: &'static str, key: &str, glyph: &'static str, on: bool, apply: fn(&mut ServiceStatusSettings, bool)| {
            let title = t(cx, key);
            row(look)
                .child(Glyph::new(glyph).size(16.0).color(look.secondary()))
                .child(label(look, title.clone(), None))
                .child(toggle(id, title, on, move |v, cx| set(cx, |s| apply(s, v))))
        };
    let after = t(cx, "widgets.serviceStatus.settings.after");
    let after_options = ServiceStatusSettings::AFTER_FAILURES
        .map(|n| (n, plural(cx, "widgets.serviceStatus.settings.failedChecks", u64::from(n), &[])))
        .to_vec();
    let quiet = t(cx, "widgets.serviceStatus.settings.quiet");
    let quiet_options: Vec<(Option<QuietHours>, SharedString)> = feed::quiet_options()
        .into_iter()
        .map(|q| (q, q.map_or_else(|| t(cx, "widgets.serviceStatus.settings.quietOff"), |q| q.label().into())))
        .collect();
    column(look, t(cx, "widgets.serviceStatus.settings.notify"), None, 250.0)
        .child(switch(
            "status-alert-down",
            "widgets.serviceStatus.settings.down",
            "warningLine",
            settings.alert_down,
            |s, v| s.alert_down = v,
        ))
        .child(switch(
            "status-alert-degraded",
            "widgets.serviceStatus.settings.degraded",
            "warningLine",
            settings.alert_degraded,
            |s, v| s.alert_degraded = v,
        ))
        .child(switch(
            "status-alert-recovered",
            "widgets.serviceStatus.settings.recovered",
            "checkCircleLine",
            settings.alert_recovered,
            |s, v| s.alert_recovered = v,
        ))
        .child(rule(look))
        .child(field(look, after.clone()).child(dropdown(
            "status-after",
            after,
            after_options,
            &settings.after_failures,
            |v, cx| set(cx, |s| s.after_failures = v),
        )))
        .child(field(look, quiet.clone()).child(dropdown(
            "status-quiet",
            quiet,
            quiet_options,
            &settings.quiet,
            |v, cx| set(cx, |s| s.quiet = v),
        )))
}
