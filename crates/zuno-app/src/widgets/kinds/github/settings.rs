//! Settings › Widgets › GitHub: the account, what to show and when to be told.

use zuno_core::{
    github::PERMISSIONS,
    widgets::{
        GithubSettings, QuietHours,
        github::{DockShows, Graph, Repo},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use zuno_ui::{
    components::{Button, Glyph},
    i18n::{plural, t},
};

use super::feed::{self, Via};
use crate::{
    hub,
    state::Store,
    widgets::kinds::netui::{self, Look, avatar, card, column, dropdown, field, label, row, rule, toggle},
};

fn set(cx: &mut App, f: impl FnOnce(&mut GithubSettings)) {
    hub::edit(cx, |c| c.edit_github(f));
}

fn quiet_options(cx: &App) -> Vec<(Option<QuietHours>, SharedString)> {
    std::iter::once(None)
        .chain(QuietHours::PRESETS.into_iter().map(Some))
        .map(|q| (q, q.map_or_else(|| t(cx, "widgets.github.settings.quietOff"), |q| q.label().into())))
        .collect()
}

/// The options card (for the shared header) and the three columns. `None` when not placed.
pub fn panes(window: &mut Window, cx: &mut App) -> Option<(AnyElement, AnyElement)> {
    let settings = Store::of(cx).config.github().cloned()?;
    let look = Look::new(cx);
    let columns = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(look.px(8.0))
        .child(account(&look, window, cx))
        .child(show(&look, &settings, window, cx))
        .child(notify(&look, &settings, cx))
        .into_any_element();
    Some((options(&look, &settings, cx).into_any_element(), columns))
}

fn options(look: &Look, settings: &GithubSettings, cx: &App) -> Div {
    let every = t(cx, "widgets.github.settings.refreshEvery");
    let dock = t(cx, "widgets.github.settings.dockShows");
    let refresh = GithubSettings::REFRESH_SECS
        .map(|s| (s, plural(cx, "widgets.github.settings.minutes", u64::from(s / 60), &[])))
        .to_vec();
    let docks = [(DockShows::ReviewsCi, "reviewsCi"), (DockShows::Reviews, "reviews"), (DockShows::Ci, "ci")]
        .map(|(v, k)| (v, t(cx, &format!("widgets.github.settings.dock.{k}"))))
        .to_vec();
    card(look)
        .flex_none()
        .flex_row()
        .flex_wrap()
        .gap(look.px(16.0))
        .child(field(look, every.clone()).child(dropdown(
            "github-every",
            every,
            refresh,
            &settings.refresh_secs,
            |v, cx| set(cx, |s| s.refresh_secs = v),
        )))
        .child(
            field(look, dock.clone())
                .child(dropdown("github-dock", dock, docks, &settings.dock, |v, cx| set(cx, |s| s.dock = v))),
        )
}

// ---- Account ------------------------------------------------------------------------------------------

fn account(look: &Look, window: &mut Window, cx: &mut App) -> Div {
    let state = feed::sign_in_state(cx);
    let mut pane = column(look, t(cx, "widgets.github.settings.account"), None, 290.0);
    match feed::account(cx) {
        Some((login, via)) => {
            let source = match via {
                Via::Token => t(cx, "widgets.github.settings.viaToken"),
                Via::Cli => t(cx, "widgets.github.settings.viaCli"),
            };
            pane = pane.child(
                row(look)
                    .p(look.px(8.0))
                    .rounded(look.px(8.0))
                    .bg(look.ink(0.03))
                    .child(avatar(look, &login, 30.0))
                    .child(label(look, format!("@{login}").into(), Some(source)))
                    .child(
                        Button::subtle("github-sign-out", t(cx, "widgets.github.settings.signOut"))
                            .on_click(|_, cx| feed::sign_out(cx)),
                    ),
            );
        }
        None => {
            let title = t(cx, "widgets.github.settings.token");
            pane = pane.child(field(look, title.clone()).child(netui::text_field(
                "github-token",
                "",
                t(cx, "widgets.github.settings.tokenPlaceholder"),
                |text, input, window, cx| {
                    if text.is_empty() {
                        return;
                    }
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                    feed::sign_in(text, cx);
                },
                window,
                cx,
            )));
            if state.busy {
                pane = pane.child(look.text(t(cx, "widgets.github.settings.checking"), 11.0, look.tertiary()));
            }
            if let Some(key) = state.error {
                pane = pane.child(look.text(t(cx, key), 11.0, look.bad_text()).whitespace_normal());
            }
            pane = pane
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(look.px(2.0))
                        .child(
                            look.text(t(cx, "widgets.github.settings.scopes"), 11.0, look.secondary())
                                .font_weight(look.semibold()),
                        )
                        .children(
                            PERMISSIONS
                                .iter()
                                .map(|(name, level)| look.text(format!("{name} · {level}"), 11.0, look.tertiary())),
                        ),
                )
                .child(
                    div()
                        .id("github-token-page")
                        .cursor_pointer()
                        .child(look.text(t(cx, "widgets.github.settings.createToken"), 11.0, look.accent()))
                        .on_click(|_, _, _| netui::open("https://github.com/settings/personal-access-tokens/new")),
                );
            if feed::cli_available() {
                pane = pane.child(rule(look)).child(
                    row(look)
                        .child(label(
                            look,
                            t(cx, "widgets.github.settings.cli"),
                            Some(t(cx, "widgets.github.settings.cliHint")),
                        ))
                        .child(
                            Button::subtle("github-use-cli", t(cx, "widgets.github.settings.useCli"))
                                .on_click(|_, cx| feed::use_cli(cx)),
                        ),
                );
            }
        }
    }
    pane
}

// ---- What to show -------------------------------------------------------------------------------------

fn show(look: &Look, settings: &GithubSettings, window: &mut Window, cx: &mut App) -> Div {
    let switch = |id: &'static str, key: &str, on: bool, apply: fn(&mut GithubSettings, bool)| {
        let title = t(cx, key);
        row(look)
            .child(label(look, title.clone(), None))
            .child(toggle(id, title, on, move |v, cx| set(cx, |s| apply(s, v))))
    };
    let graph_title = t(cx, "widgets.github.settings.graph");
    let spans = [(Graph::Months3, "months3"), (Graph::Months6, "months6"), (Graph::Year, "year")]
        .map(|(v, k)| (v, t(cx, &format!("widgets.github.settings.graph.{k}"))))
        .to_vec();
    let pane = column(look, t(cx, "widgets.github.settings.show"), None, 290.0)
        .child(switch("github-show-reviews", "widgets.github.settings.reviews", settings.show_reviews, |s, v| {
            s.show_reviews = v
        }))
        .child(switch("github-direct", "widgets.github.settings.direct", settings.direct_only, |s, v| {
            s.direct_only = v
        }))
        .child(switch(
            "github-review-drafts",
            "widgets.github.settings.reviewDrafts",
            settings.review_drafts,
            |s, v| s.review_drafts = v,
        ))
        .child(rule(look))
        .child(switch("github-show-mine", "widgets.github.settings.mine", settings.show_mine, |s, v| s.show_mine = v))
        .child(switch("github-ready-first", "widgets.github.settings.readyFirst", settings.ready_first, |s, v| {
            s.ready_first = v
        }))
        .child(switch("github-mine-drafts", "widgets.github.settings.mineDrafts", settings.mine_drafts, |s, v| {
            s.mine_drafts = v
        }))
        .child(rule(look))
        .child(switch("github-show-run", "widgets.github.settings.run", settings.show_run, |s, v| s.show_run = v))
        .child(switch("github-my-branches", "widgets.github.settings.myBranches", settings.only_my_branches, |s, v| {
            s.only_my_branches = v
        }))
        .child(switch("github-show-issues", "widgets.github.settings.issues", settings.show_issues, |s, v| {
            s.show_issues = v
        }))
        .child(
            row(look)
                .child(label(look, t(cx, "widgets.github.settings.showGraph"), None))
                .child(dropdown("github-graph", graph_title, spans, &settings.graph, |v, cx| set(cx, |s| s.graph = v)))
                .child(toggle(
                    "github-show-graph",
                    t(cx, "widgets.github.settings.showGraph"),
                    settings.show_graph,
                    |v, cx| set(cx, |s| s.show_graph = v),
                )),
        )
        .child(rule(look));
    pane.child(repos(look, settings, window, cx))
}

/// The repository toggles with a search, and the "also contributed" option.
fn repos(look: &Look, settings: &GithubSettings, window: &mut Window, cx: &mut App) -> Div {
    let query = window.use_keyed_state(ElementId::from("github-repo-query"), cx, |_, _| String::new());
    let needle = query.read(cx).to_lowercase();
    let data = feed::data(cx);
    // The repositories GitHub listed, plus any switched off that it did not list this time.
    let mut names: Vec<(String, bool)> = data
        .as_ref()
        .map(|d| d.extras.repos.iter().filter(|r| !r.contributed).map(|r| (r.name.clone(), false)).collect())
        .unwrap_or_default();
    for listed in &settings.repos {
        if names.iter().all(|(n, _)| !n.eq_ignore_ascii_case(&listed.name)) {
            names.push((listed.name.clone(), false));
        }
    }
    let enabled = |name: &str| settings.watches(name);
    let search_query = query.clone();
    let mut pane = div()
        .flex()
        .flex_col()
        .gap(look.px(8.0))
        .child(look.text(t(cx, "widgets.github.settings.repos"), 12.0, look.primary()).font_weight(look.semibold()))
        .child(netui::text_field(
            "github-repo-search",
            "",
            t(cx, "widgets.github.settings.searchRepos"),
            move |text, _, _, cx| {
                search_query.update(cx, |q, cx| {
                    *q = text;
                    cx.notify();
                });
            },
            window,
            cx,
        ));
    let shown: Vec<_> = names.iter().filter(|(n, _)| needle.is_empty() || n.to_lowercase().contains(&needle)).collect();
    if shown.is_empty() {
        pane = pane.child(look.text(t(cx, "widgets.github.settings.noRepos"), 11.0, look.tertiary()));
    }
    for (name, _) in shown {
        let on = enabled(name);
        let target = name.clone();
        let id = SharedString::from(format!("github-repo:{name}"));
        pane = pane.child(
            row(look)
                .child(Glyph::new("folder").size(14.0 * look.scale()).color(look.tertiary()))
                .child(label(look, name.clone().into(), None))
                .child(toggle(id, name.clone().into(), on, move |v, cx| {
                    let target = target.clone();
                    set(cx, |s| match s.repos.iter_mut().find(|r| r.name.eq_ignore_ascii_case(&target)) {
                        Some(r) => r.enabled = v,
                        None => s.repos.push(Repo { name: target, enabled: v }),
                    })
                })),
        );
    }
    pane.child(rule(look)).child(
        row(look)
            .child(label(
                look,
                t(cx, "widgets.github.settings.alsoContributed"),
                Some(t(cx, "widgets.github.settings.alsoContributedHint")),
            ))
            .child(toggle(
                "github-also",
                t(cx, "widgets.github.settings.alsoContributed"),
                settings.also_contributed,
                |v, cx| set(cx, |s| s.also_contributed = v),
            )),
    )
}

// ---- Notifications ------------------------------------------------------------------------------------

fn notify(look: &Look, settings: &GithubSettings, cx: &App) -> Div {
    let switch = |id: &'static str, key: &str, on: bool, apply: fn(&mut GithubSettings, bool)| {
        let title = t(cx, key);
        row(look)
            .child(label(look, title.clone(), None))
            .child(toggle(id, title, on, move |v, cx| set(cx, |s| apply(s, v))))
    };
    let quiet = t(cx, "widgets.github.settings.quiet");
    column(look, t(cx, "widgets.github.settings.notify"), None, 250.0)
        .child(switch("github-n-ci", "widgets.github.settings.nCi", settings.notify_ci_fails, |s, v| {
            s.notify_ci_fails = v
        }))
        .child(switch(
            "github-n-review",
            "widgets.github.settings.nReview",
            settings.notify_review_requested,
            |s, v| s.notify_review_requested = v,
        ))
        .child(switch(
            "github-n-changes",
            "widgets.github.settings.nChanges",
            settings.notify_changes_requested,
            |s, v| s.notify_changes_requested = v,
        ))
        .child(switch("github-n-approved", "widgets.github.settings.nApproved", settings.notify_approved, |s, v| {
            s.notify_approved = v
        }))
        .child(switch("github-n-merged", "widgets.github.settings.nMerged", settings.notify_merged, |s, v| {
            s.notify_merged = v
        }))
        .child(rule(look))
        .child(field(look, quiet.clone()).child(dropdown(
            "github-quiet",
            quiet,
            quiet_options(cx),
            &settings.quiet,
            |v, cx| set(cx, |s| s.quiet = v),
        )))
}
