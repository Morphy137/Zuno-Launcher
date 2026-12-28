//! Settings inside the hub (`SettingsView.svelte`): a layer that slides over the workspace, with
//! the page list on the left, plus the gear's quick flyout. Every change goes through
//! [`ConfigStore::edit`](zuno_core::config::ConfigStore::edit) and applies live.

mod catalog;
mod commands;
#[cfg(feature = "focus")]
mod focus;
#[cfg(feature = "game-reminders")]
mod game_reminders;
mod materials;
#[cfg_attr(not(feature = "media"), path = "media_off.rs")]
mod media;
#[cfg_attr(not(feature = "open-apps"), path = "open_apps_off.rs")]
mod open_apps;
mod pages;
mod personalization;
mod quick;
mod subscriptions;
#[cfg(feature = "agent-usage")]
mod usage_agents;
#[cfg_attr(not(feature = "zuno-actions"), path = "zuno_actions_off.rs")]
mod zuno_actions;

use std::{rc::Rc, time::Instant};

use gpui_base::input::InputEvent;
use zuno_core::{
    config::Config,
    personalize, platform,
    theme::{self, Material, ThemeChoice},
    tokens::{ResolvedTheme, Rgba},
    user_themes::UserTheme,
    widgets::WidgetKind,
};
use zuno_shell::{
    RESIZE_BORDER,
    gpui::{
        self, AnyElement, App, Context, Div, ElementId, Entity, FocusHandle, InteractiveElement as _, IntoElement,
        Keystroke, ParentElement as _, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
        Subscription, Window, div, prelude::FluentBuilder as _, px,
    },
    hotkey,
};
use zuno_ui::{
    InputState, Theme,
    actions::{Activate, CONTEXT},
    components::{Button, Dropdown, Glyph, PageHeader, ScrollArea, SearchInput, Toggle},
    i18n::{t, t_with},
    marker::marker,
    motion::{Transition, animate, child_id},
    style::{focus_handle, focus_ring, focus_visible, mix, pointer, track_pointer},
    theme::{TextSize, hsla},
};

pub use self::quick::render as render_quick;
use super::{
    Hub, edit,
    home::on_hub,
    ui::{self, handler, interactive},
};
use crate::{
    app::{Input, Inputs},
    hotkeys::{HotkeyCommand, HotkeyFailure, HotkeyKind},
    state::Store,
    widgets::Desktop,
};

const NAV_WIDTH: f32 = 196.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    General,
    Personalization,
    Dock,
    /// Per-widget settings.
    Widgets,
    Apps,
    Backup,
    About,
}

impl Page {
    const ALL: [Self; 7] =
        [Self::General, Self::Personalization, Self::Dock, Self::Widgets, Self::Apps, Self::Backup, Self::About];

    fn title_key(self) -> &'static str {
        match self {
            Self::General => "settings.nav.general",
            Self::Personalization => "settings.nav.personalization",
            Self::Dock => "settings.nav.dock",
            Self::Widgets => "settings.nav.widgets",
            Self::Apps => "settings.nav.apps",
            Self::Backup => "settings.nav.backup",
            Self::About => "settings.nav.about",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::General => "settings",
            Self::Personalization => "palette",
            Self::Dock => "dock",
            Self::Widgets => "widgets",
            Self::Apps => "apps",
            Self::Backup => "backup",
            Self::About => "info",
        }
    }
}

/// The result of the last backup or theme action, shown under the page.
struct Notice {
    text: SharedString,
    error: bool,
}

#[derive(Clone)]
enum ThemeDialog {
    Gallery,
    Materials,
    Save,
    Delete { id: String, name: String },
}

struct ThemeMenu {
    open: bool,
    at: gpui::Point<gpui::Pixels>,
    id: String,
    name: String,
    return_to: Option<FocusHandle>,
}

struct Recording {
    kind: HotkeyKind,
    /// The edit button: recording ends when focus leaves it.
    focus: Option<FocusHandle>,
    _keys: Subscription,
}

struct ThemeOption {
    id: String,
    /// A user theme's name and base; built-ins are named by the dictionaries.
    user: Option<(String, String)>,
    light: Theme,
    dark: Option<Theme>,
}

/// What the view reads from outside the config, rebuilt when the hub refreshes.
#[derive(Default)]
struct Data {
    themes: Vec<ThemeOption>,
    /// The selected theme's own accent (the "Theme default" swatch).
    theme_accent: Option<Rgba>,
    /// Nothing is behind a solid window, so transparency has no effect there.
    solid_window: bool,
    /// The real Run-key state, not the stored preference.
    start_with_windows: bool,
    /// Unix seconds of the last app scan.
    scanned_at: u64,
}

pub struct SettingsUi {
    pub open: bool,
    page: Page,
    /// Dock › Sections drill-in.
    sections_open: bool,
    /// Widgets › one widget's page.
    widget: Option<WidgetKind>,
    #[cfg_attr(not(feature = "media"), allow(dead_code))]
    music: media::PageState,
    #[cfg_attr(not(feature = "open-apps"), allow(dead_code))]
    open_apps: open_apps::PageUi,
    zuno_actions: zuno_actions::Ui,
    subs: subscriptions::SubsUi,
    confirm_reset: bool,
    /// Kept while closed so the dialog can play its exit.
    theme_dialog: Option<ThemeDialog>,
    theme_dialog_open: bool,
    theme_name: Entity<InputState>,
    theme_menu: Option<ThemeMenu>,
    theme_notice: Option<Notice>,
    backup_notice: Option<Notice>,
    startup_failed: bool,
    hex: Entity<InputState>,
    /// The transparency slider while it is dragged (saved on release).
    transparency_draft: Option<u8>,
    previews: materials::Previews,
    pub(super) decoration_draft: Option<zuno_core::config::Decoration>,
    decoration_notice: Option<Notice>,
    recording: Option<Recording>,
    hotkey_failure: [Option<HotkeyFailure>; 2],
    pub quick: quick::QuickUi,
    #[cfg(feature = "game-reminders")]
    games: game_reminders::GamesUi,
    #[cfg(feature = "agent-usage")]
    usage_agents: usage_agents::UsageAgents,
    data: Data,
    focus: FocusHandle,
}

impl SettingsUi {
    pub fn new(window: &mut Window, cx: &mut Context<Hub>) -> Self {
        let theme_name = SearchInput::state(window, cx);
        cx.subscribe_in(&theme_name, window, |hub, _, event: &InputEvent, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => hub.save_theme(window, cx),
            _ => {}
        })
        .detach();
        let hex = SearchInput::state(window, cx);
        cx.subscribe_in(&hex, window, |hub, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } => hub.commit_hex(window, cx),
            InputEvent::Blur => hub.commit_hex(window, cx),
            _ => {}
        })
        .detach();
        cx.observe_window_activation(window, |hub, window, cx| {
            if !window.is_window_active() {
                hub.stop_recording(cx);
                hub.settings.quick.close();
            }
        })
        .detach();
        Self {
            open: false,
            page: Page::default(),
            sections_open: false,
            widget: None,
            music: media::PageState::default(),
            open_apps: Default::default(),
            zuno_actions: zuno_actions::Ui::new(window, cx),
            subs: subscriptions::SubsUi::new(window, cx),
            confirm_reset: false,
            theme_dialog: None,
            theme_dialog_open: false,
            theme_name,
            theme_menu: None,
            theme_notice: None,
            backup_notice: None,
            startup_failed: false,
            hex,
            transparency_draft: None,
            previews: Default::default(),
            decoration_draft: None,
            decoration_notice: None,
            recording: None,
            hotkey_failure: [None, None],
            quick: quick::QuickUi::new(cx.focus_handle()),
            #[cfg(feature = "game-reminders")]
            games: game_reminders::GamesUi::new(window, cx),
            #[cfg(feature = "agent-usage")]
            usage_agents: usage_agents::UsageAgents::new(window, cx),
            data: Data::default(),
            focus: cx.focus_handle(),
        }
    }

    /// Brings the material gallery up to date while it is open.
    fn look_at_materials(&mut self, cx: &App) {
        if self.theme_dialog_open && matches!(self.theme_dialog, Some(ThemeDialog::Materials)) {
            let store = Store::of(cx);
            self.previews.update(&store.config.appearance, store);
        }
    }

    /// Rebuilds [`Data`]; only worth it while the view or the flyout shows.
    pub fn refresh(&mut self, cx: &App) {
        if !self.open && !self.quick.open {
            return;
        }
        self.look_at_materials(cx);
        let store = Store::of(cx);
        let users = &store.user_themes;
        let prefs = &store.config.appearance;
        let dark = platform::uses_dark_mode(true);
        let resolved = ThemeChoice::parse(&prefs.theme, users).resolve(dark, users);
        self.data = Data {
            themes: theme_options(users),
            theme_accent: resolved.color.get("accent").and_then(|a| personalize::parse_rgb(a)).map(|[r, g, b]| Rgba {
                r,
                g,
                b,
                a: 255,
            }),
            solid_window: personalize::apply(&resolved, prefs, true).material.window == Material::Solid,
            start_with_windows: zuno_core::autostart::is_enabled(),
            scanned_at: std::fs::metadata(store.cache().catalog_path())
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs()),
        };
    }
}

fn theme_options(users: &[UserTheme]) -> Vec<ThemeOption> {
    let plain = Config::default().appearance;
    let preview = |palette: &theme::Theme| Theme::new(ResolvedTheme::new(palette, &plain, true), &[]);
    let builtins = theme::CHOICES.iter().map(|&id| {
        let choice = ThemeChoice::parse(id, &[]);
        ThemeOption {
            id: id.to_string(),
            user: None,
            light: preview(&choice.resolve(false, &[])),
            dark: choice.follows_system().then(|| preview(&choice.resolve(true, &[]))),
        }
    });
    let made = users.iter().map(|u| ThemeOption {
        id: u.id.clone(),
        user: Some((u.name.clone(), u.base.clone())),
        light: preview(&u.theme()),
        dark: None,
    });
    builtins.chain(made).collect()
}

// ---- Commands on the view itself --------------------------------------------------------------

impl Hub {
    /// The flyout's "All settings".
    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.quick.close();
        self.menu = None;
        self.picker_open = false;
        self.settings.open = true;
        self.go_settings(Page::General, window, cx);
        self.settings.refresh(cx);
        self.sync_open_apps(cx);
    }

    /// Settings › Widgets on one widget's page (a widget's menu).
    pub fn open_widget_settings(&mut self, kind: WidgetKind, window: &mut Window, cx: &mut Context<Self>) {
        self.open_settings(window, cx);
        self.go_settings(Page::Widgets, window, cx);
        self.set_widget_page(Some(kind), window, cx);
    }

    pub(super) fn set_widget_page(&mut self, kind: Option<WidgetKind>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(kind) = kind
            && !Store::of(cx).config.widget_entry(kind)
        {
            edit(cx, |c| c.ensure_widget_inactive(kind));
        }
        self.settings.widget = kind;
        self.settings.subs.reset();
        if kind == Some(WidgetKind::Subscriptions) {
            self.open_subs_page(window, cx);
        }
        #[cfg(feature = "game-reminders")]
        {
            self.settings.games.reset();
            if kind == Some(WidgetKind::GameReminders) {
                self.open_games_page(window, cx);
            }
        }
        self.focus_settings(window, cx);
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_settings_view(cx);
        self.sync_open_apps(cx);
        window.focus(&self.root_focus, cx);
        cx.notify();
    }

    /// Closes the view and the flyout (also when the hub hides).
    pub(super) fn reset_settings_view(&mut self, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        // The window already shows a transparency being dragged: closing in the middle keeps it.
        if let Some(value) = self.settings.transparency_draft.take() {
            edit(cx, |c| c.appearance.transparency = Some(value));
        }
        let ui = &mut self.settings;
        ui.open = false;
        ui.sections_open = false;
        ui.widget = None;
        ui.zuno_actions.reset(cx);
        ui.subs.reset();
        ui.confirm_reset = false;
        ui.theme_dialog = None;
        ui.theme_dialog_open = false;
        ui.theme_menu = None;
        ui.previews.clear(cx);
        ui.decoration_draft = None;
        ui.quick.close();
        #[cfg(feature = "game-reminders")]
        ui.games.reset();
    }

    fn go_settings(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        let ui = &mut self.settings;
        ui.page = page;
        ui.sections_open = false;
        ui.widget = None;
        ui.zuno_actions.reset(cx);
        ui.backup_notice = None;
        ui.theme_notice = None;
        ui.startup_failed = false;
        ui.hotkey_failure = [None, None];
        #[cfg(feature = "game-reminders")]
        ui.games.reset();
        self.settings.refresh(cx);
        self.focus_settings(window, cx);
    }

    fn set_sections_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.sections_open = open;
        self.focus_settings(window, cx);
    }

    /// Focus goes to the view, not a control, so no ring shows; Tab then starts at Back.
    fn focus_settings(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.settings.focus, cx);
        cx.notify();
    }

    /// Esc inside Settings: out of the Sections drill-in, then out of Settings. Dialogs and menus
    /// take their own Esc while they hold focus.
    pub(super) fn settings_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.confirm_reset {
            self.settings.confirm_reset = false;
            self.focus_settings(window, cx);
        } else if self.settings.theme_dialog_open {
            self.close_theme_dialog(window, cx);
        } else if self.settings.widget.is_some() {
            self.set_widget_page(None, window, cx);
        } else if self.settings.sections_open {
            self.set_sections_open(false, window, cx);
        } else {
            self.close_settings(window, cx);
        }
    }

    // ---- Shortcut recording ---------------------------------------------------------------------

    /// The edit button of a shortcut card: starts recording, or cancels it.
    fn toggle_recording(&mut self, kind: HotkeyKind, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.settings.recording.as_ref().map(|r| r.kind);
        self.stop_recording(cx);
        self.settings.hotkey_failure[kind as usize] = None;
        cx.notify();
        if was == Some(kind) {
            return;
        }
        cx.global::<Inputs>().send(Input::Hotkey(HotkeyCommand::Record(true)));
        let view = cx.entity().downgrade();
        let this_window = window.window_handle();
        // Ahead of every key binding, so Esc, Tab or Enter are recorded rather than acted on.
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != this_window {
                return;
            }
            cx.stop_propagation();
            let keystroke = event.keystroke.clone();
            let _ = view.update(cx, |hub, cx| hub.record_key(&keystroke, cx));
        });
        self.settings.recording = Some(Recording { kind, focus: window.focused(cx), _keys: keys });
    }

    fn record_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        let Some(kind) = self.settings.recording.as_ref().map(|r| r.kind) else { return };
        let m = keystroke.modifiers;
        if keystroke.key == "escape" && !(m.control || m.alt || m.shift || m.platform) {
            self.stop_recording(cx);
            return;
        }
        let mut modifiers = hotkey::Modifiers { ctrl: m.control, alt: m.alt, shift: m.shift, win: m.platform };
        let mut key = keystroke.key.clone();
        // Shift+digit arrives as its symbol: read the physical digit instead.
        if let Some((digit, shift)) = hotkey::held_digit() {
            key = digit.to_string();
            modifiers.shift = shift;
        }
        let Some(accelerator) = hotkey::record(&key, modifiers) else { return };
        self.stop_recording(cx);
        cx.global::<Inputs>().send(Input::Hotkey(HotkeyCommand::Set(kind, accelerator)));
    }

    pub(super) fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.settings.zuno_actions.stop(cx);
        if self.settings.recording.take().is_some() {
            cx.global::<Inputs>().send(Input::Hotkey(HotkeyCommand::Record(false)));
            cx.notify();
        }
    }

    pub fn hotkey_result(
        &mut self,
        kind: HotkeyKind,
        result: Result<(), HotkeyFailure>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.hotkey_failure[kind as usize] = result.err();
        cx.notify();
    }
}

// ---- Pieces shared by the pages ---------------------------------------------------------------

fn gap(height: f32, cx: &App) -> AnyElement {
    div().flex_none().h(Theme::of(cx).px(height)).into_any_element()
}

fn group_title(key: &str, cx: &App) -> AnyElement {
    let theme = Theme::of(cx);
    div()
        .flex_none()
        .mt(theme.px(10.0))
        .mb(theme.px(4.0))
        .px(theme.px(2.0))
        .text_size(theme.text_size(TextSize::Control))
        .font_weight(theme.semibold())
        .child(t(cx, key))
        .into_any_element()
}

/// The current value of a card, before its control.
fn summary(text: impl Into<SharedString>, cx: &App) -> Div {
    let theme = Theme::of(cx);
    div()
        .flex_none()
        .max_w(theme.px(200.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(theme.text_size(TextSize::Caption))
        .text_color(hsla(theme.tokens().colors.text_secondary))
        .child(text.into())
}

/// A card button (`.action`).
fn action(
    id: impl Into<ElementId>,
    key: &str,
    cx: &Context<Hub>,
    f: impl Fn(&mut Hub, &mut Window, &mut Context<Hub>) + 'static,
) -> Button {
    Button::secondary(id, t(cx, key)).caption().on_click(on_hub(cx, f))
}

/// A toggle that edits the config.
fn config_toggle(
    id: &'static str,
    name: SharedString,
    checked: bool,
    set: impl Fn(&mut Config, bool) + 'static,
) -> Toggle {
    Toggle::new(id, checked, name).label().on_change(move |value, _, cx| edit(cx, |c| set(c, value)))
}

/// A dropdown that edits the config; `options` pairs each value with its label key.
fn config_dropdown<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: &str,
    options: &'static [(T, &'static str)],
    current: T,
    set: impl Fn(&mut Config, T) + 'static,
    cx: &App,
) -> Dropdown {
    let labels = options.iter().map(|(_, key)| t(cx, key)).collect::<Vec<_>>();
    let selected = options.iter().position(|(value, _)| *value == current).unwrap_or(0);
    Dropdown::new(id, labels, selected, t(cx, name)).on_change(move |index, _, cx| {
        if let Some((value, _)) = options.get(index) {
            edit(cx, |c| set(c, *value));
        }
    })
}

// ---- Rendering ---------------------------------------------------------------------------------

fn nav(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let radius = theme.radius_control();

    let back_id: ElementId = "settings-back".into();
    let (back, i) = interactive(
        back_id.clone(),
        t(cx, "settings.back"),
        Some(handler(on_hub(cx, |hub, window, cx| hub.close_settings(window, cx)))),
        window,
        cx,
    );
    let back = back
        .flex_none()
        .h(s(32.0))
        .flex()
        .items_center()
        .gap(s(10.0))
        .px(s(8.0))
        .rounded(radius)
        .font_weight(theme.semibold())
        .bg(mix(hsla(c.subtle_hover).opacity(0.0), hsla(c.subtle_hover), i.hover))
        .child(Glyph::new("back").size(16.0).color(hsla(c.glyph)))
        .child(t(cx, "settings.title"))
        .when(i.ring, |el| el.child(focus_ring(&theme, radius, 1.0)));

    let (item_h, item_gap) = (34.0, 2.0);
    // The card and the pill of the chosen page glide to the next one, behind the names.
    let chosen = Page::ALL.iter().position(|page| *page == hub.settings.page).unwrap_or(0);
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card));
    let card = div()
        .size_full()
        .flex()
        .items_center()
        .rounded(radius)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .child(div().w(s(3.0)).h(s(16.0)).rounded(s(2.0)).bg(hsla(c.accent)));
    let card = marker("settings-nav-chosen", chosen as u64, card, window, cx);
    let card = div()
        .absolute()
        .left_0()
        .right_0()
        .top(s((item_h + item_gap) * chosen as f32))
        .h(s(item_h))
        .child(card)
        .into_any_element();
    let mut items: Vec<AnyElement> = vec![card];
    for page in Page::ALL {
        let selected = hub.settings.page == page;
        let id: ElementId = SharedString::from(page.title_key()).into();
        let (el, i) = interactive(
            id.clone(),
            t(cx, page.title_key()),
            Some(handler(on_hub(cx, move |hub, window, cx| hub.go_settings(page, window, cx)))),
            window,
            cx,
        );
        let el = el
            .role(Role::Tab)
            .aria_selected(selected)
            .flex_none()
            .h(s(item_h))
            .flex()
            .items_center()
            .gap(s(10.0))
            .pr(s(10.0))
            .rounded(radius)
            .text_size(theme.text_size(TextSize::Control))
            .map(|el| {
                if selected {
                    el.font_weight(theme.semibold())
                } else {
                    el.bg(mix(hsla(c.subtle_hover).opacity(0.0), hsla(c.subtle_hover), i.hover))
                }
            })
            // The pill's place.
            .child(div().flex_none().w(s(3.0)))
            .child(Glyph::new(page.glyph()).size(16.0).on(selected).color(hsla(c.glyph_muted)))
            .child(ui::ellipsis(t(cx, page.title_key())))
            .when(i.ring, |el| el.child(focus_ring(&theme, radius, 1.0)));
        items.push(ui::measure(&id, el, window, cx).flex_none().into_any_element());
    }

    div()
        .flex_none()
        .w(s(NAV_WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .gap(s(2.0))
        .pt(s(18.0))
        .px(s(10.0))
        .pb(s(14.0))
        .child(div().flex().child(ui::measure(&back_id, back, window, cx)))
        .child(div().flex_none().h(s(10.0)))
        .child(div().flex_none().relative().flex().flex_col().gap(s(item_gap)).children(items))
        .child(
            div()
                .mt_auto()
                .px(s(8.0))
                .text_size(theme.text_size(TextSize::Small))
                .text_color(hsla(c.text_tertiary))
                .child(t_with(cx, "settings.version", &[("version", &env!("CARGO_PKG_VERSION"))])),
        )
}

/// The page title, or "Dock › Sections".
fn heading(hub: &Hub, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let title = div()
        .flex_none()
        .h(s(27.0))
        .flex()
        .items_center()
        .gap(s(8.0))
        .text_size(theme.text_size(TextSize::Subtitle))
        .line_height(s(27.0))
        .font_weight(theme.semibold());
    // A drill-in shows where it came from, which leads back.
    let (parent, back, here) = match (hub.settings.page, hub.settings.widget) {
        (Page::Dock, _) if hub.settings.sections_open => {
            ("settings.nav.dock", "settings.dock.sections.back", "settings.dock.sections")
        }
        (Page::Widgets, Some(kind)) => {
            ("settings.nav.widgets", "settings.widgets.back", crate::widgets::spec(kind).label)
        }
        (page, _) => return title.child(t(cx, page.title_key())),
    };
    let id: ElementId = "settings-crumb".into();
    let (crumb, i) = interactive(
        id.clone(),
        t(cx, back),
        Some(handler(on_hub(cx, |hub, window, cx| {
            hub.set_widget_page(None, window, cx);
            hub.set_sections_open(false, window, cx);
        }))),
        window,
        cx,
    );
    let crumb = crumb
        .rounded(theme.radius_control())
        .text_color(mix(hsla(c.text_secondary), hsla(c.text_primary), i.hover))
        .child(t(cx, parent))
        .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
    title
        .child(ui::measure(&id, crumb, window, cx))
        .child(Glyph::new("chevronRight").size(16.0).color(hsla(c.text_secondary)))
        .child(t(cx, here))
}

/// One of the [`surface_toggles`]: its fill, edge and text go from one state to the other.
#[derive(IntoElement)]
struct SurfacePill {
    id: ElementId,
    label: SharedString,
    on: bool,
    on_toggle: Rc<dyn Fn(&mut App)>,
}

impl RenderOnce for SurfacePill {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id;
        let state = pointer(&id, window, cx);
        let p = *state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let bit = |on: bool| f32::from(u8::from(on));
        let on = animate(child_id(&id, "on"), bit(self.on), Transition::enter(cx), window, cx);
        let hover = animate(child_id(&id, "hover"), bit(p.hovered), Transition::hover(cx), window, cx);
        let press = animate(child_id(&id, "press"), bit(p.pressed), Transition::hover(cx), window, cx);
        let theme = Theme::for_window(window, cx);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_control();
        let accent = hsla(c.accent);
        let idle = mix(hsla(c.control), hsla(c.control_hover), hover);
        let on_click = self.on_toggle.clone();
        let on_key = self.on_toggle;
        let el = div()
            .id(id)
            .relative()
            .top(s(press))
            .track_focus(&focus)
            .key_context(CONTEXT)
            .role(Role::Switch)
            .aria_label(self.label.clone())
            .aria_toggled(if self.on { gpui::Toggled::True } else { gpui::Toggled::False })
            .flex_none()
            .h(s(24.0))
            .px(s(8.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius)
            .border_1()
            .cursor_pointer()
            .text_size(theme.text_size(TextSize::Small))
            .whitespace_nowrap()
            .bg(mix(idle, accent.opacity(0.14 + 0.06 * hover), on))
            .border_color(mix(hsla(c.stroke), accent.opacity(0.45), on))
            .text_color(mix(hsla(c.text_secondary), hsla(c.accent_glyph), on))
            .font_weight(if self.on { theme.semibold() } else { gpui::FontWeight::MEDIUM });
        track_pointer(el, &state)
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| (on_click)(cx))
            .on_action(move |_: &Activate, _, cx| (on_key)(cx))
            .child(self.label)
            .when(ring, |el| el.child(focus_ring(theme, radius, 1.0)))
    }
}

/// Three uniform toggle pills controlling Panel, Dock and Desktop surfaces independently.
pub(super) fn surface_toggles(prefix: &str, kind: WidgetKind, theme: &Theme, cx: &App) -> Div {
    let config = &Store::of(cx).config;
    let in_panel = config.widget_in_panel(kind);
    let in_dock = config.widget_in_dock(kind);
    let on_desktop = config.widget_on_desktop(kind);
    let s = |v: f32| theme.px(v);
    let pill = |suffix: &'static str, label_key: &'static str, on: bool, on_toggle: Box<dyn Fn(&mut App)>| {
        let id = ElementId::from(SharedString::from(format!("{prefix}-{suffix}")));
        SurfacePill { id, label: t(cx, label_key), on, on_toggle: on_toggle.into() }
    };

    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(s(4.0))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_up(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(pill(
            "panel",
            "widgets.surface.panel",
            in_panel,
            Box::new(move |cx| {
                edit(cx, |c| c.set_widget_panel(kind, !in_panel));
            }),
        ))
        .child(pill(
            "dock",
            "widgets.surface.dock",
            in_dock,
            Box::new(move |cx| {
                edit(cx, |c| c.set_widget_dock(kind, !in_dock));
            }),
        ))
        .child(pill(
            "desktop",
            "widgets.surface.desktop",
            on_desktop,
            Box::new(move |cx| {
                if on_desktop {
                    Desktop::remove_from_desktop(kind, cx);
                } else {
                    Desktop::add_to_desktop(kind, cx);
                }
            }),
        ))
}

/// The header every widget page opens with: breadcrumb back to the list, the widget's name, what
/// the page is about and, on the right, the card of options that apply to the whole widget.
#[cfg_attr(
    not(any(
        feature = "media",
        feature = "agent-usage",
        feature = "open-apps",
        feature = "focus",
        feature = "game-reminders",
        feature = "zuno-actions",
        feature = "agents",
        feature = "discord",
        feature = "github"
    )),
    allow(dead_code)
)]
fn widget_header(
    kind: WidgetKind,
    description: &str,
    options: Option<AnyElement>,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let has_entry = Store::of(cx).config.widget_entry(kind);
    let label = t(cx, crate::widgets::spec(kind).label);
    let mut header = PageHeader::new(
        "widget-crumb",
        t(cx, "settings.nav.widgets"),
        t(cx, "settings.widgets.back"),
        label,
        t(cx, description),
    )
    .on_back(on_hub(cx, |hub, window, cx| hub.set_widget_page(None, window, cx)));
    let gap_px = theme.px(8.0);
    let mut actions = div().flex_none().flex().items_center().gap(gap_px).child(surface_toggles(
        "widget-header-surface",
        kind,
        &theme,
        cx,
    ));
    if has_entry {
        actions = actions.child(
            action("widget-header-delete", "widgets.deleteData", cx, move |hub, window, cx| {
                edit(cx, |c| c.remove_widget(kind));
                hub.set_widget_page(None, window, cx);
            })
            .danger(),
        );
    }
    header = header.actions(actions);
    match options {
        Some(options) => header.options(options),
        None => header,
    }
    .into_any_element()
}

/// Settings › Widgets: the list of widgets with settings, or one widget's page.
fn widgets_page(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    match hub.settings.widget {
        Some(WidgetKind::Media) => {
            return vec![media::page(hub, window, cx)];
        }
        #[cfg(feature = "agent-usage")]
        Some(WidgetKind::AgentUsage) => {
            let Some((options, columns)) = crate::widgets::kinds::agent_usage::settings::panes(window, cx) else {
                return Vec::new();
            };
            let header =
                widget_header(WidgetKind::AgentUsage, "widgets.agentUsage.settings.subtitle", Some(options), cx);
            return vec![header, usage_agents::panel(hub, window, cx), columns];
        }
        #[cfg(feature = "agents")]
        Some(WidgetKind::Agents) => {
            let Some((options, columns)) = crate::widgets::kinds::agents::settings::panes(window, cx) else {
                return Vec::new();
            };
            let header = widget_header(WidgetKind::Agents, "widgets.agents.settings.subtitle", Some(options), cx);
            return vec![header, columns];
        }
        #[cfg(feature = "github")]
        Some(WidgetKind::Github) => {
            let Some((options, columns)) = crate::widgets::kinds::github::settings::panes(window, cx) else {
                return Vec::new();
            };
            let header = widget_header(WidgetKind::Github, "widgets.github.settings.subtitle", Some(options), cx);
            return vec![header, columns];
        }
        Some(WidgetKind::OpenApps) => return open_apps::page(hub, window, cx),
        Some(WidgetKind::Subscriptions) => return subscriptions::page(hub, window, cx),
        #[cfg(feature = "discord")]
        Some(WidgetKind::Discord) => {
            let Some((options, columns)) = crate::widgets::kinds::discord::settings::panes(window, cx) else {
                return Vec::new();
            };
            let header = widget_header(WidgetKind::Discord, "widgets.discord.settings.subtitle", Some(options), cx);
            return vec![header, columns];
        }
        #[cfg(feature = "focus")]
        Some(WidgetKind::Focus) => return focus::page(window, cx),
        #[cfg(feature = "game-reminders")]
        Some(WidgetKind::GameReminders) => return game_reminders::page(hub, window, cx),
        // Drawn in place of the whole page (see `render`).
        Some(WidgetKind::ZunoActions) => return Vec::new(),
        _ => {}
    }
    pages::widgets(cx)
}

/// The whole view: page list and the current page.
pub fn render(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    if let Some(recording) = &hub.settings.recording
        && recording.focus.as_ref().is_some_and(|f| !f.is_focused(window))
    {
        hub.stop_recording(cx);
    }
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let page = hub.settings.page;
    let sections = hub.settings.sections_open && page == Page::Dock;
    if let Some(kind) = hub.settings.widget
        && !Store::of(cx).config.widget_entry(kind)
    {
        hub.settings.widget = None;
    }
    let widget = hub.settings.widget.filter(|_| page == Page::Widgets);
    // Every widget page draws the shared widget header; the other pages keep the title bar.
    let own_header = widget.is_some();
    let body = match page {
        Page::General => pages::general(hub, cx),
        Page::Personalization => personalization::page(hub, window, cx),
        Page::Dock if sections => pages::sections(cx),
        Page::Dock => pages::dock(cx),
        Page::Widgets => widgets_page(hub, window, cx),
        Page::Apps => pages::apps(hub, cx),
        Page::Backup => pages::backup(hub, cx),
        Page::About => pages::about(window, cx),
    };
    // A page comes from where it is in the list, a drill-in from the right and the way back from the
    // left; its groups follow one after the other. Initial open starts settled (zero mount-flash).
    let key = format!("settings-page:{}:{sections}:{}", page.title_key(), widget.is_some());
    let place = (Page::ALL.iter().position(|p| *p == page).unwrap_or(0), sections || widget.is_some());
    let way = window.use_keyed_state("settings-way", cx, |_, _| (place, (0.0_f32, 0.0_f32), None::<Instant>));
    let (from, mut toward, mut started) = *way.read(cx);
    if from != place {
        toward = if from.0 != place.0 {
            (0.0, if place.0 > from.0 { 1.0 } else { -1.0 })
        } else {
            (if place.1 { 1.0 } else { -1.0 }, 0.0)
        };
        started = Some(Instant::now());
        way.update(cx, |way, _| *way = (place, toward, started));
    }
    let enter_t = Transition::enter(cx);
    let step = enter_t.duration / 8;
    let progress_at = |index: usize| {
        if enter_t.duration.is_zero() {
            return 1.0;
        }
        let Some(start) = started else { return 1.0 };
        let wait = step * index.min(6) as u32;
        start.elapsed().checked_sub(wait).map_or(0.0, |elapsed| enter_t.progress(elapsed))
    };
    if !enter_t.duration.is_zero()
        && let Some(start) = started
        && start.elapsed() < enter_t.duration + step * 6
    {
        zuno_ui::motion::frame(window, cx);
    }
    let enter = progress_at(0);
    let c = &theme.tokens().colors;
    let header = div()
        .flex_none()
        .pt(s(18.0))
        .pl(s(8.0))
        .pr(s(24.0))
        .pb(s(12.0))
        .border_b_1()
        .border_color(hsla(c.stroke))
        .child(heading(hub, window, cx).relative().left(s(22.0 * toward.0 * (1.0 - enter))).opacity(enter));
    let header = (!own_header).then_some(header);
    let content = div()
        .flex()
        .flex_col()
        .gap(s(4.0))
        .pt(s(16.0))
        .pl(s(8.0))
        .pr(s(24.0))
        .pb(s(16.0))
        .when(own_header, |el| el.pt(s(24.0)).pl(s(16.0)))
        .children(body.into_iter().enumerate().map(|(index, group)| {
            let left = 1.0 - progress_at(index);
            div()
                .flex_none()
                .relative()
                .left(s(22.0 * toward.0 * left))
                .top(s(14.0 * toward.1 * left))
                .opacity(1.0 - left)
                .child(group)
        }));
    let nav = nav(hub, window, cx);
    // The Zuno actions page brings its own header and panes, outside the shared scroll.
    let widget = (page == Page::Widgets && hub.settings.widget == Some(WidgetKind::ZunoActions)).then(|| {
        let page = zuno_actions::page(hub, window, cx);
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .left(s(22.0 * (1.0 - enter)))
            .opacity(enter)
            .child(page)
            .into_any_element()
    });
    div()
        .id("settings")
        .track_focus(&hub.settings.focus)
        .size_full()
        .flex()
        .child(nav)
        .child(widget.unwrap_or_else(|| {
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .flex_col()
                .children(header)
                .child(
                    ScrollArea::new(SharedString::from(format!("{key}:scroll")))
                        .flex_1()
                        .min_h_0()
                        // The scrollbar stays clear of the window's resize border.
                        .mr(px(RESIZE_BORDER))
                        .child(content),
                )
                .into_any_element()
        }))
        .into_any_element()
}

/// Dialogs and menus, children of the hub's root so they cover the whole window.
pub fn overlays(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    if !hub.settings.open {
        return Vec::new();
    }
    let mut overlays = personalization::overlays(hub, window, cx);
    overlays.extend(pages::reset_dialog(hub, cx));
    overlays.extend(subscriptions::overlays(hub, cx));
    #[cfg(feature = "game-reminders")]
    overlays.extend(game_reminders::overlays(hub, cx));
    overlays
}
