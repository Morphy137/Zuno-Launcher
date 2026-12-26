//! General, Dock (with its Sections drill-in), Apps, Backup and About.

use zuno_core::{
    config::{HiddenStyle, PreviewMode, TooltipStyle},
    hub::relative_time,
    i18n::{Language, LanguagePref},
    platform,
    widgets::WidgetKind,
};
use zuno_shell::{
    gpui::{
        AnyElement, App, Context, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
        SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
    },
    hotkey,
};
use zuno_ui::{
    I18n, Theme,
    components::{AppIcon, Button, ColorPicker, Dialog, Glyph, HotkeyCard, InfoBar, ItemKind, SettingCard, Toggle},
    i18n::{t, t_with},
    motion::swap,
    theme::{TextSize, hsla},
};

use super::{Hub, action, config_dropdown, config_toggle, edit, gap, summary};
use crate::{
    app::{Input, Inputs},
    hotkeys::HotkeyKind,
    hub::home::on_hub,
    state::Store,
    update::{self, Stage},
};

const LANGUAGES: [(LanguagePref, &str); 3] = [
    (LanguagePref::System, "settings.language.system"),
    (LanguagePref::En, "settings.language.en"),
    (LanguagePref::Es, "settings.language.es"),
];

const HIDDEN_STYLES: [(HiddenStyle, &str); 5] = [
    (HiddenStyle::MicroNotch, "settings.dock.hiddenStyle.microNotch"),
    (HiddenStyle::Hairline, "settings.dock.hiddenStyle.hairline"),
    (HiddenStyle::Orb, "settings.dock.hiddenStyle.orb"),
    (HiddenStyle::Beacon, "settings.dock.hiddenStyle.beacon"),
    (HiddenStyle::Invisible, "settings.dock.hiddenStyle.invisible"),
];

const TOOLTIP_STYLES: [(TooltipStyle, &str); 3] = [
    (TooltipStyle::Drip, "settings.dock.tooltip.drip"),
    (TooltipStyle::Capsule, "settings.dock.tooltip.capsule"),
    (TooltipStyle::Inline, "settings.dock.tooltip.inline"),
];

const PREVIEW_MODES: [(PreviewMode, &str); 3] = [
    (PreviewMode::Fast, "settings.dock.previewMode.fast"),
    (PreviewMode::Normal, "settings.dock.previewMode.normal"),
    (PreviewMode::Click, "settings.dock.previewMode.click"),
];

fn card(id: &'static str, glyph: &'static str, title: &str, description: &str, cx: &App) -> SettingCard {
    SettingCard::new(id, glyph, t(cx, title)).description(t(cx, description))
}

/// One row per available widget with independent Panel / Dock / Desktop surface pills, and
/// drill-in to its settings page when supported.
pub fn widgets(cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let config = Store::of(cx).config.clone();
    let theme = Theme::of(cx).clone();
    let chevron_color = hsla(theme.tokens().colors.text_secondary);
    let gap_px = theme.px(8.0);
    let chevron_w = theme.px(14.0);
    WidgetKind::ALL
        .into_iter()
        .filter(|&kind| crate::widgets::available(kind))
        .map(|kind| {
            let spec = crate::widgets::spec(kind);
            let has_entry = config.widget_entry(kind);
            let active = config.widget_active(kind);
            let has_settings = crate::hub::has_settings(kind);
            let description = if has_entry && !active {
                t(cx, "settings.widgets.inactiveSaved")
            } else if has_settings {
                t(cx, &format!("settings.widgets.{}.desc", spec.key))
            } else {
                t(cx, &format!("{}.desc", spec.label))
            };
            let id = SharedString::from(format!("settings-widget-{}", spec.key));
            let trailing = if has_settings {
                Glyph::new("chevronRight").size(14.0).color(chevron_color).into_any_element()
            } else {
                // Keep pill columns aligned for rows without a settings drill-in (e.g. Running sets).
                div().flex_none().w(chevron_w).into_any_element()
            };
            let control = div()
                .flex_none()
                .flex()
                .items_center()
                .gap(gap_px)
                .child(super::surface_toggles(&id, kind, &theme, cx))
                .child(trailing);
            let row = SettingCard::new(id, spec.glyph, t(cx, spec.label)).description(description).control(control);
            let row = if has_settings {
                row.on_click(on_hub(cx, move |hub, window, cx| {
                    if !Store::of(cx).config.widget_entry(kind) {
                        edit(cx, |c| c.ensure_widget_inactive(kind));
                    }
                    hub.set_widget_page(Some(kind), window, cx);
                }))
            } else {
                row
            };
            row.into_any_element()
        })
        .collect()
}

pub fn general(hub: &Hub, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let config = Store::of(cx).config.clone();
    let failed = hub.settings.startup_failed;
    let language = card("settings-language", "language", "settings.language", "settings.language.desc", cx).control(
        config_dropdown(
            "settings-language-list",
            "settings.language",
            &LANGUAGES,
            config.general.language,
            |c, v| c.general.language = v,
            cx,
        ),
    );
    let view = cx.entity().downgrade();
    let startup = card(
        "settings-startup",
        "power",
        "settings.startup",
        if failed { "settings.startup.error" } else { "settings.startup.desc" },
        cx,
    )
    .error(failed)
    .control(
        Toggle::new("settings-startup-toggle", hub.settings.data.start_with_windows, t(cx, "settings.startup"))
            .label()
            .on_change(move |enabled, _, cx| {
                let _ = view.update(cx, |hub, cx| hub.set_startup(enabled, cx));
            }),
    );
    let mut cards = vec![language.into_any_element(), startup.into_any_element()];
    for kind in HotkeyKind::ALL {
        let (id, title) = match kind {
            HotkeyKind::Main => ("settings-hotkey-main", "settings.hotkey.main"),
            HotkeyKind::Dock => ("settings-hotkey-dock", "settings.hotkey.dock"),
        };
        let recording = hub.settings.recording.as_ref().is_some_and(|r| r.kind == kind);
        let failure = hub.settings.hotkey_failure[kind as usize];
        let description = match failure {
            Some(failure) => Some(t(cx, failure.message_key())),
            None if recording => Some(t(cx, "settings.hotkey.recordingHint")),
            None => None,
        };
        cards.push(
            HotkeyCard::new(
                id,
                t(cx, title),
                description,
                hotkey::labels(kind.saved(&config)),
                on_hub(cx, move |hub, window, cx| hub.toggle_recording(kind, window, cx)),
            )
            .recording(recording)
            .error(failure.is_some())
            .into_any_element(),
        );
    }
    cards
}

pub fn dock(cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let config = Store::of(cx).config.clone();
    let dock = &config.dock;
    let toggle = |(id, switch): (&'static str, &'static str),
                  glyph: &'static str,
                  title: &str,
                  description: &str,
                  checked: bool,
                  set: fn(&mut zuno_core::config::Config, bool),
                  cx: &App| {
        card(id, glyph, title, description, cx)
            .control(config_toggle(switch, t(cx, title), checked, set))
            .into_any_element()
    };
    let enabled: Vec<&str> = config
        .sets
        .iter()
        .filter(|s| dock.sections.as_ref().is_none_or(|ids| ids.contains(&s.id)))
        .map(|s| s.name.as_str())
        .collect();
    let chosen: SharedString =
        if enabled.is_empty() { t(cx, "settings.dock.sections.none") } else { enabled.join(", ").into() };
    let chevron_color = hsla(Theme::of(cx).tokens().colors.text_secondary);
    let gap_px = Theme::of(cx).px(14.0);
    let theme_colors = &Theme::of(cx).tokens().colors;
    let default_color = if dock.hidden_style == HiddenStyle::MicroNotch {
        theme_colors.surface_notch
    } else {
        theme_colors.notch_hairline
    };
    vec![
        toggle(
            ("settings-autohide", "settings-autohide-toggle"),
            "eyeOff",
            "settings.dock.autoHide",
            "settings.dock.autoHide.desc",
            dock.auto_hide,
            |c, v| c.dock.auto_hide = v,
            cx,
        ),
        card("settings-hidden-style", "dock", "settings.dock.hiddenStyle", "settings.dock.hiddenStyle.desc", cx)
            .control(config_dropdown(
                "settings-hidden-style-list",
                "settings.dock.hiddenStyle",
                &HIDDEN_STYLES,
                dock.hidden_style,
                |c, v| c.dock.hidden_style = v,
                cx,
            ))
            .into_any_element(),
        SettingCard::new("settings-hidden-color", "pipette", t(cx, "settings.dock.hiddenColor"))
            .control(
                div()
                    .flex()
                    .items_center()
                    .gap(Theme::of(cx).px(8.0))
                    .child(
                        Button::icon("hidden-color-reset", "reset", t(cx, "settings.dock.hiddenColor.reset"))
                            .square()
                            .on_click(|_, cx| edit(cx, |c| c.dock.hidden_color = None)),
                    )
                    .child(ColorPicker::new(
                        "hidden-color-picker",
                        dock.hidden_color.as_deref().and_then(zuno_core::personalize::parse_rgb).unwrap_or([
                            default_color.r,
                            default_color.g,
                            default_color.b,
                        ]),
                        t(cx, "settings.dock.hiddenColor"),
                        |[r, g, b], _, cx| edit(cx, |c| c.dock.hidden_color = Some(format!("#{r:02X}{g:02X}{b:02X}"))),
                    )),
            )
            .into_any_element(),
        card("settings-tooltip", "text", "settings.dock.tooltip", "settings.dock.tooltip.desc", cx)
            .control(config_dropdown(
                "settings-tooltip-list",
                "settings.dock.tooltip",
                &TOOLTIP_STYLES,
                dock.tooltip_style,
                |c, v| c.dock.tooltip_style = v,
                cx,
            ))
            .into_any_element(),
        card("settings-preview-mode", "widgets", "settings.dock.previewMode", "settings.dock.previewMode.desc", cx)
            .control(config_dropdown(
                "settings-preview-mode-list",
                "settings.dock.previewMode",
                &PREVIEW_MODES,
                dock.preview_mode,
                |c, v| c.dock.preview_mode = v,
                cx,
            ))
            .into_any_element(),
        toggle(
            ("settings-rich-card", "settings-rich-card-toggle"),
            "layers",
            "settings.dock.richCard",
            "settings.dock.richCard.desc",
            dock.rich_card,
            |c, v| c.dock.rich_card = v,
            cx,
        ),
        toggle(
            ("settings-edge-reveal", "settings-edge-reveal-toggle"),
            "cursorHover",
            "settings.dock.edgeReveal",
            "settings.dock.edgeReveal.desc",
            dock.edge_reveal,
            |c, v| c.dock.edge_reveal = v,
            cx,
        ),
        toggle(
            ("settings-fullscreen", "settings-fullscreen-toggle"),
            "fullScreen",
            "settings.dock.fullscreen",
            "settings.dock.fullscreen.desc",
            dock.hide_on_fullscreen,
            |c, v| c.dock.hide_on_fullscreen = v,
            cx,
        ),
        card("settings-sections", "apps", "settings.dock.sections", "settings.dock.sections.desc", cx)
            .control(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(gap_px)
                    .child(summary(chosen, cx))
                    .child(Glyph::new("chevronRight").size(12.0).color(chevron_color)),
            )
            .on_click(on_hub(cx, |hub, window, cx| hub.set_sections_open(true, window, cx)))
            .into_any_element(),
    ]
}

pub fn sections(cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let config = Store::of(cx).config.clone();
    if config.sets.is_empty() {
        return vec![InfoBar::new("settings-sections-empty", t(cx, "settings.dock.sections.empty")).into_any_element()];
    }
    let mut rows: Vec<AnyElement> = config
        .sets
        .iter()
        .map(|set| {
            let enabled = config.dock.sections.as_ref().is_none_or(|ids| ids.contains(&set.id));
            let id = set.id.clone();
            let name = SharedString::from(set.name.clone());
            let toggle = Toggle::new(SharedString::from(format!("section-toggle:{id}")), enabled, name.clone())
                .label()
                .on_change({
                    let id = id.clone();
                    move |on, _, cx| edit(cx, |c| set_section(c, &id, on))
                });
            SettingCard::new(SharedString::from(format!("section:{id}")), "apps", name)
                .control(toggle)
                .into_any_element()
        })
        .collect();
    rows.push(gap(2.0, cx));
    rows.push(InfoBar::new("settings-sections-hint", t(cx, "settings.dock.sections.hint")).into_any_element());
    rows
}

/// The dock's sections are sets in set order; "all of them" is stored as `None`, so sets created
/// later appear too.
fn set_section(config: &mut zuno_core::config::Config, id: &str, on: bool) {
    let shown = &config.dock.sections;
    let ordered: Vec<String> = config
        .sets
        .iter()
        .filter(|s| if s.id == id { on } else { shown.as_ref().is_none_or(|ids| ids.contains(&s.id)) })
        .map(|s| s.id.clone())
        .collect();
    config.dock.sections = (ordered.len() != config.sets.len()).then_some(ordered);
}

pub fn apps(hub: &Hub, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let busy = crate::catalog::CatalogSync::busy(cx);
    let description = if busy {
        t(cx, "settings.apps.refresh.busy")
    } else {
        let (key, count) = relative_time(now().saturating_sub(hub.settings.data.scanned_at));
        let time = t_with(cx, key, &[("count", &count)]).to_lowercase();
        t_with(cx, "settings.apps.refresh.desc", &[("time", &time)])
    };
    let refresh =
        SettingCard::new("settings-refresh", "sync", t(cx, "settings.apps.refresh")).description(description).control(
            action("settings-refresh-button", "settings.apps.refresh.button", cx, |hub, _, cx| hub.refresh_catalog(cx))
                .disabled(busy),
        );
    let installed: SharedString = if hub.model.catalog_ready {
        (hub.model.apps.len() + hub.model.hidden.len()).to_string().into()
    } else {
        "…".into()
    };
    let count = card("settings-app-count", "app", "settings.apps.count", "settings.apps.count.desc", cx)
        .control(summary(installed, cx));
    let all_apps = Store::of(cx).config.hub.all_apps.visible;
    let all = card("settings-all-apps", "dock", "settings.apps.allApps", "settings.apps.allApps.desc", cx).control(
        config_toggle("settings-all-apps-toggle", t(cx, "settings.apps.allApps"), all_apps, |c, v| {
            c.hub.all_apps.visible = v
        }),
    );

    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let row = || {
        div()
            .min_h(s(44.0))
            .flex()
            .items_center()
            .gap(s(12.0))
            .py(s(4.0))
            .pl(s(18.0))
            .pr(s(14.0))
            .text_size(theme.text_size(TextSize::Caption))
    };
    let mut rows: Vec<AnyElement> = hub
        .model
        .hidden
        .iter()
        .enumerate()
        .map(|(index, app)| {
            let id = app.id.clone();
            row()
                .when(index > 0, |el| {
                    el.shadow(vec![theme.shadow(&zuno_core::tokens::Shadow::inset(0.0, 1.0, 0.0, c.stroke))])
                })
                .child(AppIcon::new(ItemKind::App, app.icon.clone().map(SharedString::from)).size(20.0))
                .child(crate::hub::ui::ellipsis(app.name.clone()))
                .child(
                    Button::secondary(
                        ElementId::from(SharedString::from(format!("unhide:{}", app.id))),
                        t(cx, "settings.apps.hidden.unhide"),
                    )
                    .caption()
                    .on_click(on_hub(cx, move |_, _, cx| {
                        edit(cx, |c| c.unhide_app(&id));
                    })),
                )
                .into_any_element()
        })
        .collect();
    if rows.is_empty() {
        rows.push(
            row()
                .text_size(theme.text_size(TextSize::Small))
                .text_color(hsla(c.text_secondary))
                .child(t(cx, "settings.apps.hidden.empty"))
                .into_any_element(),
        );
    }
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card));
    let radius = theme.radius_control();
    let hidden = div()
        .id("settings-hidden")
        .flex_none()
        .flex()
        .flex_col()
        .role(Role::Group)
        .aria_label(t(cx, "settings.apps.hidden"))
        .child(
            card("settings-hidden-card", "eyeOff", "settings.apps.hidden", "settings.apps.hidden.desc", cx)
                .attached()
                .control(summary(hub.model.hidden.len().to_string(), cx)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .py(s(4.0))
                .rounded_bl(radius)
                .rounded_br(radius)
                .bg(hsla(c.card_subtle))
                .shadow(shadows)
                .children(rows),
        );
    vec![refresh.into_any_element(), count.into_any_element(), all.into_any_element(), hidden.into_any_element()]
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn backup(hub: &Hub, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let export = card("settings-export", "export", "settings.backup.export", "settings.backup.export.desc", cx)
        .control(action("settings-export-button", "settings.backup.export.button", cx, |hub, window, cx| {
            hub.export_settings(window, cx)
        }));
    let import = card("settings-import", "import", "settings.backup.import", "settings.backup.import.desc", cx)
        .control(action("settings-import-button", "settings.backup.import.button", cx, |hub, window, cx| {
            hub.import_settings(window, cx)
        }));
    let reset = card("settings-reset", "reset", "settings.backup.reset", "settings.backup.reset.desc", cx).control(
        action("settings-reset-button", "settings.backup.reset.button", cx, |hub, _, cx| {
            hub.settings.confirm_reset = true;
            cx.notify();
        })
        .danger(),
    );
    let info = match &hub.settings.backup_notice {
        Some(notice) => InfoBar::new("settings-backup-info", notice.text.clone()).error(notice.error),
        None => InfoBar::new("settings-backup-info", last_export(cx)),
    };
    vec![
        export.into_any_element(),
        import.into_any_element(),
        reset.into_any_element(),
        gap(2.0, cx),
        info.into_any_element(),
    ]
}

fn last_export(cx: &App) -> SharedString {
    let Some(last) = &Store::of(cx).config.backup.last_export else {
        return t(cx, "settings.backup.info.never");
    };
    let locale = match I18n::of(cx).language() {
        Language::En => "en-US",
        Language::Es => "es-ES",
    };
    let date = platform::format_date(last.at, locale, &t(cx, "date.medium")).unwrap_or_default();
    t_with(cx, "settings.backup.info", &[("date", &date), ("file", &last.file)])
}

/// Where Zuno's own update stands, and the button that moves it on.
fn update_card(window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let stage = update::stage(cx);
    let (text, problem) = update::describe(cx);
    let text = swap("settings-update-text", text.clone(), text, window, cx);
    let button = match &stage {
        Stage::Ready(_) => "update.install",
        Stage::Offline | Stage::Failed(_) => "update.retry",
        _ => "update.check",
    };
    let key = swap("settings-update-key", button, button, window, cx);
    let busy = matches!(stage, Stage::Checking | Stage::Downloading(_) | Stage::Installing(_));
    let installs = update::offer(cx).is_some();
    let supported = update::supported(cx);
    SettingCard::new("settings-update", "import", t(cx, "update.title"))
        .description(text.value)
        .description_opacity(text.opacity)
        .error(problem && !text.leaving)
        .when(supported, |card| {
            let button = action("settings-update-button", key.value, cx, move |_, _, cx| {
                if installs {
                    cx.global::<Inputs>().send(Input::InstallUpdate);
                } else {
                    update::check(cx);
                }
            });
            card.control(div().opacity(key.opacity).child(button.disabled(busy)))
        })
        .into_any_element()
}

pub fn about(window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let automatic = Store::of(cx).config.general.auto_update;
    let version = t_with(cx, "settings.about.app.desc", &[("version", &env!("CARGO_PKG_VERSION"))]);
    vec![
        SettingCard::new("settings-about", "info", t(cx, "settings.about.app")).description(version).into_any_element(),
        update_card(window, cx),
        card("settings-auto-update", "sync", "update.auto", "update.auto.desc", cx)
            .control(config_toggle("settings-auto-update-toggle", t(cx, "update.auto"), automatic, |c, on| {
                c.general.auto_update = on
            }))
            .into_any_element(),
        card("settings-project", "link", "settings.about.project", "settings.about.project.desc", cx)
            .control(action("settings-project-button", "settings.about.project.button", cx, |hub, _, _| {
                hub.open_project_page()
            }))
            .into_any_element(),
        card("settings-folder", "folder", "settings.about.folder", "settings.about.folder.desc", cx)
            .control(action("settings-folder-button", "settings.about.folder.button", cx, |hub, _, _| {
                hub.open_config_folder()
            }))
            .into_any_element(),
        card("settings-credits", "palette", "settings.about.credits", "settings.about.credits.desc", cx)
            .into_any_element(),
    ]
}

pub fn reset_dialog(hub: &Hub, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let close = on_hub(cx, |hub, window, cx| {
        hub.settings.confirm_reset = false;
        hub.focus_settings(window, cx);
    });
    Some(
        Dialog::new("settings-reset-dialog", hub.settings.confirm_reset, t(cx, "settings.reset.title"), close)
            .description(t(cx, "settings.reset.body"))
            .actions([
                Button::secondary("settings-reset-cancel", t(cx, "settings.reset.cancel"))
                    .wide()
                    .on_click(on_hub(cx, |hub, window, cx| {
                        hub.settings.confirm_reset = false;
                        hub.focus_settings(window, cx);
                    }))
                    .into_any_element(),
                Button::destructive("settings-reset-confirm", t(cx, "settings.reset.confirm"))
                    .wide()
                    .on_click(on_hub(cx, |hub, window, cx| hub.reset_settings(window, cx)))
                    .into_any_element(),
            ])
            .into_any_element(),
    )
}
