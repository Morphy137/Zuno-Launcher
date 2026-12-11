//! Widgets › Zuno actions: the key grid, the editor of the selected key and the action library.
//! Grid changes apply at once; the editor works on a draft until Save.

use gpui_base::input::InputEvent;
use zuno_core::{
    dialog::{self, PickKind},
    tokens::Rgba,
    widgets::{
        WidgetKind,
        zuno_actions::{Action, Command, DOCK_EDGE, Edge, EdgeMode, Group, Key, Settings, State, View, WELL_CHOICES},
    },
};
use zuno_shell::{
    Accelerator, RESIZE_BORDER,
    gpui::{
        self, AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, FocusHandle, InteractiveElement as _,
        IntoElement, Keystroke, MouseButton, ParentElement as _, Render, Role, SharedString,
        StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
    },
    hotkey,
};
use zuno_ui::{
    InputState, Theme,
    components::{Button, Dropdown, ScrollArea, SearchInput, Toggle},
    i18n::{t, t_with},
    style::focus_ring,
    theme::{TextSize, hsla},
};

use super::super::{
    Hub, edit,
    home::on_hub,
    ui::{self, handler, interactive},
};
use crate::{
    app::{Input, Inputs},
    hotkeys::HotkeyCommand,
    state::Store,
    widgets::kinds::zuno_actions::{self as kind, glyph},
};

/// Glyphs offered besides the action's own before "More".
const ICON_CHOICES: [&str; 7] =
    ["alignBottom", "alignTop", "alignLeft", "alignRight", "maximize", "sidebar", "widgets"];
const NAV_WIDTH: f32 = super::NAV_WIDTH;

pub struct Ui {
    selected: Option<String>,
    draft: Option<Key>,
    label: Entity<InputState>,
    /// Path or address of a Run key.
    target: Entity<InputState>,
    search: Entity<InputState>,
    more_icons: bool,
    recording: Option<(Option<FocusHandle>, Subscription)>,
    /// Dictionary key of why the last shortcut was refused, and the one it replaced.
    hotkey_error: Option<&'static str>,
    previous_hotkey: Option<String>,
}

impl Ui {
    pub fn new(window: &mut Window, cx: &mut Context<Hub>) -> Self {
        let label = SearchInput::state(window, cx);
        cx.subscribe_in(&label, window, |hub, state, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                let value = state.read(cx).value().to_string();
                if let Some(draft) = &mut hub.settings.zuno_actions.draft {
                    draft.label = (!value.trim().is_empty()).then_some(value);
                    cx.notify();
                }
            }
        })
        .detach();
        let target = SearchInput::state(window, cx);
        cx.subscribe_in(&target, window, |hub, state, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                let value = state.read(cx).value().trim().to_string();
                if let Some(draft) = &mut hub.settings.zuno_actions.draft {
                    match &mut draft.action {
                        Action::OpenFolder { path } | Action::RunScript { path } => *path = value,
                        Action::OpenUrl { url } => *url = value,
                        _ => return,
                    }
                    cx.notify();
                }
            }
        })
        .detach();
        let search = SearchInput::state(window, cx);
        cx.subscribe_in(&search, window, |_, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        Self {
            selected: None,
            draft: None,
            label,
            target,
            search,
            more_icons: false,
            recording: None,
            hotkey_error: None,
            previous_hotkey: None,
        }
    }

    /// Ends shortcut recording (focus moved, the page changed, the hub hid).
    pub fn stop(&mut self, cx: &mut App) {
        if self.recording.take().is_some() {
            cx.global::<Inputs>().send(Input::Hotkey(HotkeyCommand::Record(false)));
        }
    }

    /// Drops the draft so the next frame reads the config again.
    pub fn reset(&mut self, cx: &mut App) {
        self.stop(cx);
        self.selected = None;
        self.draft = None;
        self.more_icons = false;
        self.hotkey_error = None;
    }
}

fn settings(cx: &App) -> Option<Settings> {
    Store::of(cx).config.zuno_actions().cloned()
}

fn change(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    edit(cx, |c| c.edit_zuno_actions(f));
}

impl Hub {
    /// Opens a key in the editor.
    pub(crate) fn select_action_key(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = Store::of(cx).config.zuno_actions().and_then(|s| s.key(id)).cloned() else { return };
        let ui = &mut self.settings.zuno_actions;
        ui.stop(cx);
        let label = key.label.clone().unwrap_or_default();
        let target = match &key.action {
            Action::OpenFolder { path } | Action::RunScript { path } => path.clone(),
            Action::OpenUrl { url } => url.clone(),
            _ => String::new(),
        };
        ui.selected = Some(key.id.clone());
        ui.draft = Some(key);
        ui.more_icons = false;
        ui.hotkey_error = None;
        ui.label.update(cx, |s, cx| s.set_value(label, window, cx));
        ui.target.update(cx, |s, cx| s.set_value(target, window, cx));
        cx.notify();
    }

    fn save_action_key(&mut self, cx: &mut Context<Self>) {
        self.settings.zuno_actions.stop(cx);
        if let Some(key) = self.settings.zuno_actions.draft.clone() {
            change(cx, |s| {
                s.put(key);
            });
        }
        cx.notify();
    }

    fn remove_action_key(&mut self, id: &str, cx: &mut Context<Self>) {
        change(cx, |s| {
            s.remove(id);
        });
        if self.settings.zuno_actions.selected.as_deref() == Some(id) {
            self.settings.zuno_actions.reset(cx);
        }
        cx.notify();
    }

    fn add_action_key(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        let mut added = String::new();
        change(cx, |s| added = s.add(action));
        self.select_action_key(&added, window, cx);
    }

    fn edit_draft(&mut self, f: impl FnOnce(&mut Key), cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.settings.zuno_actions.draft {
            f(draft);
            cx.notify();
        }
    }

    /// Native picker for a Run key's folder or script.
    fn browse_action_target(&mut self, pick: PickKind, window: &mut Window, cx: &mut Context<Self>) {
        let title = t(cx, if pick == PickKind::Folder { "dialog.pick.folder" } else { "dialog.pick.script" });
        let owner = self.hwnd;
        let task = cx.background_executor().spawn(async move { dialog::pick(pick, owner, &title) });
        cx.spawn_in(window, async move |hub, cx| {
            let Some(path) = task.await else { return };
            hub.update_in(cx, |hub, window, cx| {
                let path = path.to_string();
                let target = hub.settings.zuno_actions.target.clone();
                target.update(cx, |s, cx| s.set_value(path.clone(), window, cx));
                hub.edit_draft(
                    |key| {
                        if let Action::OpenFolder { path: p } | Action::RunScript { path: p } = &mut key.action {
                            *p = path;
                        }
                    },
                    cx,
                );
            })
            .ok();
        })
        .detach();
    }

    // ---- Shortcut -----------------------------------------------------------------------------

    fn record_action_hotkey(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.settings.zuno_actions.recording.is_some();
        self.settings.zuno_actions.stop(cx);
        self.settings.zuno_actions.hotkey_error = None;
        cx.notify();
        if was {
            return;
        }
        cx.global::<Inputs>().send(Input::Hotkey(HotkeyCommand::Record(true)));
        let view = cx.entity().downgrade();
        let this_window = window.window_handle();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if window.window_handle() != this_window {
                return;
            }
            cx.stop_propagation();
            let keystroke = event.keystroke.clone();
            let _ = view.update(cx, |hub, cx| hub.recorded_action_hotkey(&keystroke, cx));
        });
        self.settings.zuno_actions.recording = Some((window.focused(cx), keys));
    }

    fn recorded_action_hotkey(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        let m = keystroke.modifiers;
        let bare = !(m.control || m.alt || m.shift || m.platform);
        if bare && keystroke.key == "escape" {
            self.settings.zuno_actions.stop(cx);
            cx.notify();
            return;
        }
        if bare && matches!(keystroke.key.as_str(), "backspace" | "delete") {
            self.settings.zuno_actions.stop(cx);
            self.edit_draft(|key| key.hotkey = None, cx);
            return;
        }
        let mut modifiers = hotkey::Modifiers { ctrl: m.control, alt: m.alt, shift: m.shift, win: m.platform };
        let mut pressed = keystroke.key.clone();
        if let Some((digit, shift)) = hotkey::held_digit() {
            pressed = digit.to_string();
            modifiers.shift = shift;
        }
        let Some(accelerator) = hotkey::record(&pressed, modifiers) else { return };
        self.settings.zuno_actions.stop(cx);
        let Some(draft) = self.settings.zuno_actions.draft.clone() else { return };
        let config = &Store::of(cx).config;
        let parsed = accelerator.parse::<Accelerator>().ok();
        let same = |other: &str| parsed.is_some() && other.parse::<Accelerator>().ok() == parsed;
        let taken = same(&config.general.hotkey)
            || same(&config.dock.hotkey)
            || config
                .zuno_actions()
                .is_some_and(|s| s.keys.iter().any(|k| k.id != draft.id && k.hotkey.as_deref().is_some_and(same)));
        if taken {
            self.settings.zuno_actions.hotkey_error = Some("settings.hotkey.conflict");
            cx.notify();
            return;
        }
        // Zuno already holds the saved chord of this key, so Windows would refuse the test.
        let held = config.zuno_actions().and_then(|s| s.key(&draft.id)).and_then(|k| k.hotkey.as_deref());
        if !held.is_some_and(same) {
            kind::send(Command::Probe(accelerator.clone()), cx);
        }
        self.settings.zuno_actions.previous_hotkey = draft.hotkey;
        self.edit_draft(|key| key.hotkey = Some(accelerator), cx);
    }

    /// Windows' answer for a recorded shortcut.
    pub fn action_hotkey_probed(&mut self, accelerator: &str, free: bool, cx: &mut Context<Self>) {
        if free {
            return;
        }
        let previous = self.settings.zuno_actions.previous_hotkey.clone();
        self.edit_draft(
            |key| {
                if key.hotkey.as_deref() == Some(accelerator) {
                    key.hotkey = previous;
                }
            },
            cx,
        );
        self.settings.zuno_actions.hotkey_error = Some("settings.hotkey.unavailable");
        cx.notify();
    }
}

// ---- Pieces ------------------------------------------------------------------------------------

fn tint(color: Rgba, alpha: u8) -> gpui::Hsla {
    hsla(Rgba { a: alpha, ..color })
}

/// A rounded card of the page.
fn panel(theme: &Theme) -> Div {
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card));
    div()
        .flex()
        .flex_col()
        .gap(theme.px(12.0))
        .p(theme.px(14.0))
        .rounded(theme.px(10.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
}

fn heading(text: SharedString, theme: &Theme) -> Div {
    div().text_size(theme.px(13.0)).font_weight(gpui::FontWeight::BOLD).child(text)
}

fn caption(text: SharedString, theme: &Theme) -> Div {
    div().text_size(theme.px(10.0)).text_color(hsla(theme.tokens().colors.text_tertiary)).child(text)
}

fn divider(theme: &Theme) -> Div {
    div().flex_none().h(gpui::px(1.0)).w_full().bg(hsla(theme.tokens().colors.stroke))
}

/// A label and its switch on one line.
fn switch(
    id: impl Into<ElementId>,
    text: SharedString,
    checked: bool,
    theme: &Theme,
    on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme.px(12.0))
        .child(div().min_w_0().text_size(theme.px(11.0)).child(text.clone()))
        .child(Toggle::new(id, checked, text).on_change(on_change))
}

/// A bare icon with a word, as a button.
#[allow(clippy::too_many_arguments)]
fn link(
    id: impl Into<ElementId>,
    icon: Option<&'static str>,
    text: SharedString,
    color: gpui::Hsla,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: ElementId = id.into();
    let (el, i) = interactive(id.clone(), text.clone(), Some(handler(on)), window, cx);
    let radius = theme.radius_control();
    let el = el
        .flex_none()
        .flex()
        .items_center()
        .gap(theme.px(5.0))
        .rounded(radius)
        .text_size(theme.px(11.0))
        .text_color(color)
        .opacity(1.0 - 0.25 * i.hover)
        .children(icon.map(|name| glyph(name, 13.0, color, theme)))
        .child(text)
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

fn field_title(text: SharedString, theme: &Theme) -> Div {
    div().text_size(theme.px(10.0)).text_color(hsla(theme.tokens().colors.text_secondary)).child(text)
}

fn labelled(text: SharedString, control: impl IntoElement, theme: &Theme) -> Div {
    div().flex().flex_col().gap(theme.px(5.0)).child(field_title(text, theme)).child(control)
}

// ---- Keys --------------------------------------------------------------------------------------

/// The key being dragged, and the picture that follows the pointer.
#[derive(Clone)]
struct Dragged {
    id: String,
    glyph: SharedString,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        glyph(&self.glyph, 22.0, hsla(theme.tokens().colors.accent), theme)
    }
}

fn keys_panel(
    settings: &Settings,
    state: &State,
    selected: Option<&str>,
    width: Option<f32>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Div {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let dark = theme.is_dark();
    let mut rows: Vec<Div> = Vec::new();
    for (row, chunk) in settings.keys.chunks(kind::COLUMNS).enumerate() {
        let mut tiles: Vec<AnyElement> = Vec::new();
        for (column, key) in chunk.iter().enumerate() {
            let index = row * kind::COLUMNS + column;
            let chosen = selected == Some(key.id.as_str());
            let on = key.is_on(state, dark) && settings.highlight;
            let ink = if on || chosen { hsla(c.accent) } else { hsla(c.text_secondary) };
            let name = kind::label(key, state, cx);
            let id: ElementId = SharedString::from(format!("za-tile:{}", key.id)).into();
            let pick = key.id.clone();
            let (el, i) = interactive(
                id.clone(),
                name.clone(),
                Some(handler(on_hub(cx, move |hub, window, cx| hub.select_action_key(&pick, window, cx)))),
                window,
                cx,
            );
            let dragged = Dragged { id: key.id.clone(), glyph: key.glyph().to_string().into() };
            let (remove, entity) = (key.id.clone(), cx.entity());
            let radius = s(8.0);
            let tile = el
                .flex_1()
                .min_w_0()
                .h(s(68.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(s(6.0))
                .rounded(radius)
                .map(|el| match chosen {
                    true => el.bg(tint(c.accent, 0x0F)).shadow(vec![theme.ring(Rgba { a: 0x40, ..c.accent })]),
                    false => el.bg(hsla(c.subtle_hover).opacity(i.hover)),
                })
                .child(glyph(key.glyph(), 22.0, ink, theme))
                .child(div().max_w_full().px(s(4.0)).truncate().text_size(s(10.0)).text_color(ink).child(name))
                .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                .drag_over::<Dragged>({
                    let over = tint(c.accent, 0x1F);
                    move |style, _, _, _| style.bg(over)
                })
                .on_drop::<Dragged>(move |dragged, _, cx| {
                    change(cx, |s| {
                        s.move_to(&dragged.id, index);
                    });
                })
                .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                    entity.update(cx, |hub, cx| hub.remove_action_key(&remove, cx));
                })
                .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
            tiles.push(ui::measure(&id, tile, window, cx).flex_1().min_w_0().into_any_element());
        }
        tiles.extend((chunk.len()..kind::COLUMNS).map(|_| div().flex_1().min_w_0().into_any_element()));
        rows.push(div().flex().gap(s(6.0)).children(tiles));
    }
    let count = settings.keys.len();
    panel(theme)
        .map(|el| match width {
            Some(width) => el.flex_none().w(s(width)),
            None => el.w_full(),
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(8.0))
                .child(heading(t(cx, "widgets.zunoActions.keys"), theme))
                .child(
                    div()
                        .text_size(s(13.0))
                        .text_color(hsla(c.text_tertiary))
                        .child(SharedString::from(count.to_string())),
                )
                .child(div().ml_auto().child(caption(t(cx, "widgets.zunoActions.preview"), theme))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(s(6.0))
                .p(s(10.0))
                .rounded(s(10.0))
                .bg(hsla(c.subtle))
                .children(rows)
                .when(count == 0, |el| el.child(caption(t(cx, "widgets.zunoActions.empty"), theme))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(6.0))
                .child(glyph("hand", 12.0, hsla(c.text_tertiary), theme))
                .child(caption(t(cx, "widgets.zunoActions.hint"), theme)),
        )
        .child(divider(theme))
        .child(switch("za-highlight", t(cx, "widgets.zunoActions.highlight"), settings.highlight, theme, |v, _, cx| {
            change(cx, |s| s.highlight = v)
        }))
        .child(switch(
            "za-confirm",
            t(cx, "widgets.zunoActions.confirmNewDock"),
            settings.confirm_new_dock,
            theme,
            |v, _, cx| change(cx, |s| s.confirm_new_dock = v),
        ))
}

// ---- Edit key ----------------------------------------------------------------------------------

/// A small square check box with its name.
#[allow(clippy::too_many_arguments)]
fn check(
    id: String,
    text: SharedString,
    checked: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
    on: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(id).into();
    let (el, i) = interactive(id.clone(), text.clone(), Some(handler(on)), window, cx);
    let radius = s(4.0);
    let el = el
        .role(Role::CheckBox)
        .flex()
        .items_center()
        .gap(s(6.0))
        .rounded(radius)
        .text_size(s(11.0))
        .child(div().flex_none().size(s(14.0)).flex().items_center().justify_center().rounded(radius).map(|el| {
            match checked {
                true => el.bg(hsla(c.accent)).child(glyph("checkRead", 11.0, hsla(c.card_solid), theme)),
                false => el.shadow(vec![theme.ring(c.stroke_strong)]),
            }
        }))
        .child(text)
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

fn segmented(mode: EdgeMode, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let choices = [(EdgeMode::Cycle, "widgets.zunoActions.cycle"), (EdgeMode::Fixed, "widgets.zunoActions.fixed")];
    let segments: Vec<AnyElement> = choices
        .into_iter()
        .map(|(value, key)| {
            let id: ElementId = key.into();
            let text = t(cx, key);
            let (el, i) = interactive(
                id.clone(),
                text.clone(),
                Some(handler(on_hub(cx, move |hub, _, cx| hub.edit_draft(|k| k.edge_mode = value, cx)))),
                window,
                cx,
            );
            let radius = s(5.0);
            let el = el
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius)
                .text_size(s(11.0))
                .when(mode == value, |el| {
                    el.bg(hsla(c.card_solid)).shadow(vec![theme.ring(c.stroke)]).font_weight(theme.semibold())
                })
                .child(text)
                .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
            ui::measure(&id, el, window, cx).flex_1().h_full().into_any_element()
        })
        .collect();
    div().h(s(30.0)).flex().p(s(2.0)).rounded(s(7.0)).bg(hsla(c.subtle)).children(segments)
}

fn icon_row(draft: &Key, all: bool, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let own = draft.action.icon();
    let names: Vec<&str> = if all {
        zuno_core::widgets::zuno_actions::icons::GLYPHS.iter().map(|(name, _)| *name).collect()
    } else {
        let mut names: Vec<&str> = ICON_CHOICES.to_vec();
        if !names.contains(&own) {
            names.insert(0, own);
            names.truncate(ICON_CHOICES.len());
        }
        if !names.contains(&draft.glyph()) {
            names[ICON_CHOICES.len() - 1] = zuno_core::widgets::zuno_actions::icons::GLYPHS
                .iter()
                .find(|(n, _)| *n == draft.glyph())
                .map_or(own, |(n, _)| *n);
        }
        names
    };
    let mut cells: Vec<AnyElement> = Vec::new();
    for name in names {
        let selected = draft.glyph() == name;
        let id: ElementId = SharedString::from(format!("za-icon:{name}")).into();
        let (el, i) = interactive(
            id.clone(),
            SharedString::from(name.to_string()),
            Some(handler(on_hub(cx, move |hub, _, cx| {
                hub.edit_draft(|k| k.icon = (name != k.action.icon()).then(|| name.to_string()), cx);
            }))),
            window,
            cx,
        );
        let radius = s(6.0);
        let el = el
            .flex_none()
            .size(s(34.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(radius)
            .map(|el| match selected {
                true => el.bg(tint(c.accent, 0x14)),
                false => el.bg(hsla(c.subtle_hover).opacity(i.hover)),
            })
            .child(glyph(name, 18.0, hsla(if selected { c.accent } else { c.text_secondary }), theme))
            .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
        cells.push(ui::measure(&id, el, window, cx).flex_none().into_any_element());
    }
    let more = t(cx, if all { "widgets.zunoActions.less" } else { "widgets.zunoActions.more" });
    let entity = cx.entity();
    let more = link("za-more", None, more, hsla(c.accent), theme, window, cx, move |_, cx| {
        entity.update(cx, |hub, cx| {
            hub.settings.zuno_actions.more_icons = !all;
            cx.notify();
        })
    });
    div().flex().flex_wrap().items_center().gap(s(4.0)).children(cells).child(more)
}

/// The fields only a Run key has.
fn target_fields(
    hub: &Hub,
    draft: &Key,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Option<AnyElement> {
    let s = |v: f32| theme.px(v);
    let (title, pick) = match &draft.action {
        Action::RunSet { set } => {
            let sets: Vec<(String, SharedString)> =
                Store::of(cx).config.sets.iter().map(|s| (s.id.clone(), s.name.clone().into())).collect();
            let title = t(cx, "widgets.zunoActions.setField");
            if sets.is_empty() {
                return Some(
                    labelled(title, caption(t(cx, "widgets.zunoActions.noSets"), theme), theme).into_any_element(),
                );
            }
            let mut options: Vec<SharedString> = vec![t(cx, "widgets.zunoActions.chooseSet")];
            options.extend(sets.iter().map(|(_, name)| name.clone()));
            let selected = sets.iter().position(|(id, _)| id == set).map_or(0, |i| i + 1);
            let entity = cx.entity();
            let list = Dropdown::new("za-set", options, selected, title.clone()).width(200.0).on_change(
                move |index, _, cx| {
                    let id = index.checked_sub(1).and_then(|i| sets.get(i)).map(|(id, _)| id.clone());
                    entity.update(cx, |hub, cx| {
                        hub.edit_draft(|k| k.action = Action::RunSet { set: id.unwrap_or_default() }, cx)
                    });
                },
            );
            return Some(labelled(title, list, theme).into_any_element());
        }
        Action::OpenFolder { .. } => ("widgets.zunoActions.folderField", Some(PickKind::Folder)),
        Action::RunScript { .. } => ("widgets.zunoActions.scriptField", Some(PickKind::Script)),
        Action::OpenUrl { .. } => ("widgets.zunoActions.urlField", None),
        _ => return None,
    };
    let title = t(cx, title);
    let input = ui::field(&hub.settings.zuno_actions.target, title.clone(), 30.0, window, cx)
        .flex_1()
        .min_w_0()
        .text_size(s(11.0));
    let browse = pick.map(|pick| {
        Button::secondary("za-browse", t(cx, "widgets.zunoActions.browse"))
            .caption()
            .on_click(on_hub(cx, move |hub, window, cx| hub.browse_action_target(pick, window, cx)))
    });
    let row = div().flex().items_center().gap(s(8.0)).child(input).children(browse);
    Some(labelled(title, row, theme).into_any_element())
}

fn editor(
    hub: &Hub,
    draft: &Key,
    saved: &Key,
    state: &State,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Div {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let ui_state = &hub.settings.zuno_actions;
    let dirty = draft != saved;

    // "Dock › Move to edge".
    let library = Action::library();
    let options: Vec<SharedString> = library
        .iter()
        .map(|a| {
            let group = t(cx, group_key(a.group()));
            SharedString::from(format!("{group} › {}", kind::action_name(a, cx)))
        })
        .collect();
    let selected = library.iter().position(|a| a.slug() == draft.action.slug()).unwrap_or(0);
    let entity = cx.entity();
    let width = ((f32::from(window.viewport_size().width) / theme.tokens().ui_scale) - NAV_WIDTH).clamp(240.0, 320.0);
    let actions = Dropdown::new("za-action", options, selected, t(cx, "widgets.zunoActions.actionField"))
        .width(width)
        .on_change(move |index, window, cx| {
            if let Some(action) = library.get(index).cloned() {
                entity.update(cx, |hub, cx| {
                    let target = hub.settings.zuno_actions.target.clone();
                    target.update(cx, |s, cx| s.set_value("", window, cx));
                    hub.edit_draft(
                        |k| {
                            k.action = action;
                            k.icon = None;
                        },
                        cx,
                    );
                });
            }
        });

    let automatic = match draft.action {
        Action::MoveEdge if draft.state_label => t(cx, "widgets.zunoActions.currentEdge"),
        Action::Shape if draft.state_label => t(cx, "widgets.zunoActions.currentShape"),
        _ => kind::automatic_label(draft, state, cx),
    };
    let label_name = t(cx, "widgets.zunoActions.labelField");
    let label_empty = ui_state.label.read(cx).value().is_empty();
    // The box shows the automatic label while empty.
    let label_field = div()
        .relative()
        .child(ui::field(&ui_state.label, label_name.clone(), 30.0, window, cx).text_size(s(11.0)))
        .when(label_empty, |el| {
            el.child(
                div()
                    .absolute()
                    .left(s(10.0))
                    .top(s(8.0))
                    .text_size(s(11.0))
                    .line_height(s(14.0))
                    .text_color(hsla(c.text_tertiary))
                    .child(automatic),
            )
        });

    let recording = ui_state.recording.is_some();
    let shortcut: SharedString = if recording {
        t(cx, "widgets.zunoActions.pressKeys")
    } else {
        match &draft.hotkey {
            Some(value) => hotkey::labels(value).join(" + ").into(),
            None => t(cx, "widgets.zunoActions.noHotkey"),
        }
    };
    let hotkey_id: ElementId = "za-hotkey".into();
    let (hotkey_button, i) = interactive(
        hotkey_id.clone(),
        t(cx, "widgets.zunoActions.hotkeyField"),
        Some(handler(on_hub(cx, |hub, window, cx| hub.record_action_hotkey(window, cx)))),
        window,
        cx,
    );
    let radius = theme.radius_control();
    let hotkey_button = hotkey_button
        .h(s(30.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(s(8.0))
        .px(s(8.0))
        .rounded(radius)
        .bg(hsla(c.subtle))
        .shadow(vec![theme.ring(if recording { c.accent } else { c.stroke_strong })])
        .text_size(s(11.0))
        .when(draft.hotkey.is_none() || recording, |el| el.text_color(hsla(c.text_tertiary)))
        .child(div().min_w_0().truncate().child(shortcut))
        .child(glyph("keyboard", 16.0, hsla(c.text_secondary), theme))
        .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
    let hotkey_button = ui::measure(&hotkey_id, hotkey_button, window, cx);

    let icons = icon_row(draft, ui_state.more_icons, theme, window, cx);
    let target = target_fields(hub, draft, theme, window, cx);

    let state_label = match draft.action {
        Action::MoveEdge => Some("widgets.zunoActions.edgeAsLabel"),
        Action::Shape => Some("widgets.zunoActions.shapeAsLabel"),
        _ => None,
    }
    .map(|key| {
        let entity = cx.entity();
        switch("za-state-label", t(cx, key), draft.state_label, theme, move |v, _, cx| {
            entity.update(cx, |hub, cx| hub.edit_draft(|k| k.state_label = v, cx))
        })
    });

    let edges = (draft.action == Action::MoveEdge).then(|| {
        let fixed = draft.edge_mode == EdgeMode::Fixed;
        let boxes: Vec<AnyElement> = Edge::ALL
            .into_iter()
            .map(|edge| {
                let checked = if fixed { draft.fixed_edge == edge } else { draft.edges.contains(&edge) };
                let entity = cx.entity();
                let name = kind::edge_name(edge, cx);
                check(format!("za-edge:{edge:?}"), name, checked, theme, window, cx, move |_, cx| {
                    entity.update(cx, |hub, cx| {
                        hub.edit_draft(
                            |k| {
                                if fixed {
                                    k.fixed_edge = edge;
                                } else if let Some(at) = k.edges.iter().position(|e| *e == edge) {
                                    // A cycle needs somewhere to go.
                                    if k.edges.len() > 1 {
                                        k.edges.remove(at);
                                    }
                                } else {
                                    k.edges.push(edge);
                                }
                            },
                            cx,
                        )
                    })
                })
            })
            .collect();
        let title = t(cx, if fixed { "widgets.zunoActions.moveTo" } else { "widgets.zunoActions.cycleThrough" });
        div()
            .flex()
            .flex_col()
            .gap(s(12.0))
            .child(divider(theme))
            .child(labelled(t(cx, "widgets.zunoActions.onClick"), segmented(draft.edge_mode, theme, window, cx), theme))
            .child(labelled(title, div().flex().flex_wrap().gap(s(28.0)).children(boxes), theme))
    });

    let note = (!draft.action.available()).then(|| caption(t(cx, "widgets.zunoActions.unavailableNote"), theme));

    let (entity, well) = (cx.entity(), draft.well);
    let remove = {
        let (entity, id) = (cx.entity(), draft.id.clone());
        link(
            "za-remove",
            Some("trash"),
            t(cx, "widgets.zunoActions.remove"),
            hsla(c.danger),
            theme,
            window,
            cx,
            move |_, cx| entity.update(cx, |hub, cx| hub.remove_action_key(&id, cx)),
        )
    };
    let saved_id = saved.id.clone();

    panel(theme)
        .flex_1()
        .min_w(s(300.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(8.0))
                .child(glyph(draft.glyph(), 16.0, hsla(c.accent), theme))
                .child(heading(t(cx, "widgets.zunoActions.editKey"), theme)),
        )
        .child(labelled(t(cx, "widgets.zunoActions.actionField"), actions, theme))
        .children(target)
        .child(labelled(t(cx, "widgets.zunoActions.iconField"), icons, theme))
        .child(
            div()
                .flex()
                .gap(s(10.0))
                .child(labelled(label_name, label_field, theme).flex_1().min_w_0())
                .child(labelled(t(cx, "widgets.zunoActions.hotkeyField"), hotkey_button, theme).flex_1().min_w_0()),
        )
        .children(
            ui_state.hotkey_error.map(|key| div().text_size(s(10.0)).text_color(hsla(c.danger)).child(t(cx, key))),
        )
        .children(state_label)
        .children(edges)
        .children(note)
        .child(divider(theme))
        .child(switch("za-well", t(cx, "widgets.zunoActions.inWell"), well, theme, move |v, _, cx| {
            entity.update(cx, |hub, cx| hub.edit_draft(|k| k.well = v, cx))
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(8.0))
                .child(remove)
                .child(div().flex_1())
                .child(
                    Button::secondary("za-cancel", t(cx, "widgets.zunoActions.cancel"))
                        .caption()
                        .disabled(!dirty)
                        .on_click(on_hub(cx, move |hub, window, cx| hub.select_action_key(&saved_id, window, cx))),
                )
                .child(
                    Button::primary("za-save", t(cx, "widgets.zunoActions.save"))
                        .caption()
                        .disabled(!dirty)
                        .on_click(on_hub(cx, |hub, _, cx| hub.save_action_key(cx))),
                ),
        )
}

// ---- Library -----------------------------------------------------------------------------------

fn group_key(group: Group) -> &'static str {
    match group {
        Group::Dock => "widgets.zunoActions.group.dock",
        Group::Zuno => "widgets.zunoActions.group.zuno",
        Group::Run => "widgets.zunoActions.group.run",
    }
}

fn library(
    hub: &Hub,
    settings: &Settings,
    width: Option<f32>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Div {
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    let search = &hub.settings.zuno_actions.search;
    let query = search.read(cx).value().trim().to_lowercase();
    let mut groups: Vec<AnyElement> = Vec::new();
    for group in Group::ALL {
        let mut rows: Vec<AnyElement> = Vec::new();
        for action in Action::library().into_iter().filter(|a| a.group() == group) {
            let name = kind::action_name(&action, cx);
            if !query.is_empty() && !name.to_lowercase().contains(&query) {
                continue;
            }
            let added = !action.repeatable() && settings.has(&action);
            let id: ElementId = SharedString::from(format!("za-add:{}", action.slug())).into();
            let add = action.clone();
            let on = (!added)
                .then(|| handler(on_hub(cx, move |hub, window, cx| hub.add_action_key(add.clone(), window, cx))));
            let (el, i) = interactive(id.clone(), name.clone(), on, window, cx);
            let ink = hsla(if added { c.text_tertiary } else { c.text_primary });
            let radius = theme.radius_control();
            let el = el
                .w_full()
                .h(s(28.0))
                .flex()
                .items_center()
                .gap(s(10.0))
                .px(s(6.0))
                .rounded(radius)
                .bg(hsla(c.subtle_hover).opacity(i.hover))
                .text_size(s(12.0))
                .text_color(ink)
                .child(glyph(action.icon(), 15.0, hsla(if added { c.text_tertiary } else { c.text_secondary }), theme))
                .child(ui::ellipsis(name))
                .child(match added {
                    true => glyph("checkRead", 12.0, hsla(c.text_tertiary), theme),
                    false => glyph("addCircle", 14.0, hsla(c.accent), theme),
                })
                .when(i.ring, |el| el.child(focus_ring(theme, radius, 1.0)));
            rows.push(ui::measure(&id, el, window, cx).into_any_element());
        }
        if rows.is_empty() {
            continue;
        }
        groups.push(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(s(8.0))
                        .pt(s(6.0))
                        .pb(s(2.0))
                        .child(caption(t(cx, group_key(group)), theme).font_weight(gpui::FontWeight::BOLD))
                        .child(divider(theme).flex_1()),
                )
                .children(rows)
                .into_any_element(),
        );
    }
    panel(theme)
        .map(|el| match width {
            Some(width) => el.flex_none().w(s(width)),
            None => el.w_full(),
        })
        .child(heading(t(cx, "widgets.zunoActions.addActions"), theme))
        .child(SearchInput::new("za-search", search, t(cx, "widgets.zunoActions.search")))
        .child(div().flex().flex_col().children(groups))
}

// ---- Page --------------------------------------------------------------------------------------

fn options_card(settings: &Settings, theme: &Theme, cx: &mut Context<Hub>) -> Div {
    let s = |v: f32| theme.px(v);
    let edge = kind::edge_name(DOCK_EDGE, cx);
    let dock = t_with(cx, "widgets.zunoActions.dockChoice", &[("index", &1), ("edge", &edge)]);
    let controls = Dropdown::new("za-controls", vec![dock], 0, t(cx, "widgets.zunoActions.controls")).width(160.0);
    let counts: Vec<SharedString> =
        WELL_CHOICES.iter().map(|n| t_with(cx, "widgets.zunoActions.firstN", &[("count", n)])).collect();
    let selected = WELL_CHOICES.iter().position(|n| *n == settings.well_keys).unwrap_or(2);
    let well = Dropdown::new("za-well-count", counts, selected, t(cx, "widgets.zunoActions.wellKeys"))
        .width(110.0)
        .on_change(|index, _, cx| {
            if let Some(count) = WELL_CHOICES.get(index) {
                change(cx, |s| s.well_keys = *count);
            }
        });
    panel(theme)
        .flex_none()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(s(16.0))
        .py(s(10.0))
        .child(labelled(t(cx, "widgets.zunoActions.controls"), controls, theme))
        .child(labelled(t(cx, "widgets.zunoActions.wellKeys"), well, theme))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(s(8.0))
                .child(switch(
                    "za-labels",
                    t(cx, "widgets.zunoActions.showLabels"),
                    settings.labels,
                    theme,
                    |v, _, cx| change(cx, |s| s.labels = v),
                ))
                .child(switch(
                    "za-status",
                    t(cx, "widgets.zunoActions.showStatus"),
                    settings.status,
                    theme,
                    |v, _, cx| change(cx, |s| s.status = v),
                )),
        )
}

/// The right side of Settings for this widget: its own header, then the three panes.
pub fn page(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let theme = Theme::of(cx).clone();
    let c = theme.tokens().colors.clone();
    let s = |v: f32| theme.px(v);
    if let Some((Some(focus), _)) = &hub.settings.zuno_actions.recording
        && !focus.is_focused(window)
    {
        hub.settings.zuno_actions.stop(cx);
    }
    let settings = settings(cx);

    let entity = cx.entity();
    let crumb = link(
        "za-crumb",
        None,
        t(cx, "settings.nav.widgets"),
        hsla(c.text_tertiary),
        &theme,
        window,
        cx,
        move |window, cx| entity.update(cx, |hub, cx| hub.set_widget_page(None, window, cx)),
    );
    let title = div()
        .flex()
        .flex_col()
        .gap(s(3.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(6.0))
                .child(crumb)
                .child(caption("›".into(), &theme))
                .child(caption(t(cx, kind::SPEC.label), &theme)),
        )
        .child(
            div()
                .text_size(theme.text_size(TextSize::Subtitle))
                .font_weight(gpui::FontWeight::BOLD)
                .child(t(cx, kind::SPEC.label)),
        )
        .child(
            div().text_size(s(11.0)).text_color(hsla(c.text_secondary)).child(t(cx, "widgets.zunoActions.subtitle")),
        );
    let header = div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_between()
        .gap(s(16.0))
        .child(title)
        .children(settings.as_ref().map(|settings| options_card(settings, &theme, cx)));

    let body: AnyElement = match settings {
        None => {
            let entity = cx.entity();
            div()
                .flex()
                .items_center()
                .gap(s(12.0))
                .child(caption(t(cx, "widgets.zunoActions.notAdded"), &theme))
                .child(Button::secondary("za-add-widget", t(cx, "widgets.zunoActions.addWidget")).caption().on_click(
                    move |_, cx| {
                        entity.update(cx, |_, cx| edit(cx, |c| c.add_widget(WidgetKind::ZunoActions)));
                    },
                ))
                .into_any_element()
        }
        Some(settings) => {
            // The editor follows the selected key; a removed one falls back to the first.
            let missing = hub.settings.zuno_actions.selected.as_deref().is_none_or(|id| settings.key(id).is_none());
            if missing {
                hub.settings.zuno_actions.draft = None;
                if let Some(first) = settings.keys.first() {
                    hub.select_action_key(&first.id, window, cx);
                }
            }
            let state = State::of(&Store::of(cx).config);
            let view = View { settings, state };
            let selected = hub.settings.zuno_actions.selected.clone();
            let content = f32::from(window.viewport_size().width) / theme.tokens().ui_scale - NAV_WIDTH - 32.0;
            let (three, two) = (content >= 1020.0, content >= 700.0);
            let keys = keys_panel(
                &view.settings,
                &view.state,
                selected.as_deref(),
                two.then_some(if three { 400.0 } else { 340.0 }),
                &theme,
                window,
                cx,
            );
            let edit_key = hub.settings.zuno_actions.draft.clone().and_then(|draft| {
                let saved = view.settings.key(&draft.id)?.clone();
                Some(editor(hub, &draft, &saved, &view.state, &theme, window, cx))
            });
            let actions = library(hub, &view.settings, three.then_some(280.0), &theme, window, cx);
            let row = || div().flex().items_start().gap(s(16.0));
            let column = || div().flex().flex_col().gap(s(16.0));
            if three {
                row().child(keys).children(edit_key).child(actions).into_any_element()
            } else if two {
                column().child(row().child(keys).children(edit_key)).child(actions).into_any_element()
            } else {
                column()
                    .child(keys)
                    .children(edit_key.map(|e| e.flex_none().min_w_0().w_full()))
                    .child(actions)
                    .into_any_element()
            }
        }
    };

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .child(
            ScrollArea::new("za-page").flex_1().min_h_0().mr(px(RESIZE_BORDER)).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s(16.0))
                    .pt(s(18.0))
                    .pl(s(8.0))
                    .pr(s(24.0))
                    .pb(s(24.0))
                    .child(header)
                    .child(body),
            ),
        )
        .into_any_element()
}
