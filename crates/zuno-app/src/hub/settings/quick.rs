//! The gear's quick flyout (`QuickSettings.svelte`, 300 px above the gear): Start with Windows,
//! Auto-hide dock, Language (swaps the rows for the list) and All settings.

use std::time::Instant;

use zuno_core::i18n::LanguagePref;
use zuno_shell::gpui::{
    Anchor, AnyElement, App, Context, ElementId, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, point,
    prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    Theme,
    actions::{Cancel, SelectNext, SelectPrev},
    components::{Glyph, Popover, Toggle},
    i18n::t,
    marker::marker,
    motion::{Transition, animate},
    style::{focus_ring, presence},
    theme::{TextSize, hsla},
};

use super::{Hub, edit};
use crate::{
    hub::{
        home::on_hub,
        ui::{self, handler, interactive},
    },
    state::Store,
};

const WIDTH: f32 = 300.0;

pub struct QuickUi {
    pub open: bool,
    /// The language list replaced the rows.
    languages: bool,
    /// Takes focus when the rows are swapped, so the keyboard stays inside the flyout.
    focus: FocusHandle,
}

impl QuickUi {
    pub fn new(focus: FocusHandle) -> Self {
        Self { open: false, languages: false, focus }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.languages = false;
    }
}

impl Hub {
    /// The gear: opens or closes the flyout.
    pub fn toggle_quick_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings.quick.open {
            self.settings.quick.close();
        } else {
            self.settings.quick.open = true;
            self.menu = None;
            self.settings.refresh(cx);
        }
        cx.notify();
    }

    fn show_languages(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.quick.languages = show;
        window.focus(&self.settings.quick.focus, cx);
        cx.notify();
    }

    /// Closes the flyout and hands the keyboard back to the hub root.
    fn dismiss_quick_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.quick.open {
            return;
        }
        self.settings.quick.close();
        window.focus(&self.root_focus, cx);
        cx.notify();
    }
}

enum Lead {
    Glyph(&'static str, bool),
    Check(bool),
}

#[allow(clippy::too_many_arguments)]
fn row(
    id: &'static str,
    index: usize,
    lit: &mut Option<usize>,
    last_lit: Option<usize>,
    fresh: bool,
    shown: f32,
    lead: Lead,
    label: SharedString,
    trailing: Option<AnyElement>,
    checked: Option<bool>,
    run: impl Fn(&mut Hub, &mut Window, &mut Context<Hub>) + 'static,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let id: ElementId = id.into();
    let (el, i) = interactive(id.clone(), label.clone(), Some(handler(on_hub(cx, run))), window, cx);
    if (i.hovered || i.ring) && lit.is_none() {
        *lit = Some(index);
    }
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let radius = theme.radius_control();
    let lead = match lead {
        Lead::Glyph(name, on) => Glyph::new(name).size(16.0).on(on).color(hsla(c.glyph)).into_any_element(),
        Lead::Check(true) => Glyph::new("check").size(16.0).color(hsla(c.accent)).into_any_element(),
        Lead::Check(false) => div().flex_none().size(s(16.0)).into_any_element(),
    };
    let light = (last_lit == Some(index) && shown > 0.001).then(|| {
        let wash = div().size_full().rounded(radius).bg(hsla(c.subtle).opacity(shown));
        marker("quick-light", index as u64, wash, window, cx).appear(fresh)
    });
    let el = el
        .when_some(checked, |el, on| el.aria_toggled(if on { Toggled::True } else { Toggled::False }))
        .flex_none()
        .h(s(40.0))
        .flex()
        .items_center()
        .gap(s(12.0))
        .px(s(10.0))
        .rounded(radius)
        .text_size(theme.text_size(TextSize::Control))
        .children(light)
        .child(lead)
        .child(ui::ellipsis(label))
        .children(trailing)
        .when(i.ring, |el| el.child(focus_ring(&theme, radius, -2.0)));
    ui::measure(&id, el, window, cx).flex_none().into_any_element()
}

fn chevron(cx: &App) -> AnyElement {
    let color = hsla(Theme::of(cx).tokens().colors.text_secondary);
    Glyph::new("chevronRight").size(12.0).color(color).into_any_element()
}

fn rows(hub: &Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let config = &Store::of(cx).config;
    let (language, auto_hide) = (config.general.language, config.dock.auto_hide);
    let startup = hub.settings.data.start_with_windows;
    let language_name = |pref: LanguagePref| match pref {
        LanguagePref::System => "settings.language.system",
        LanguagePref::En => "settings.language.en",
        LanguagePref::Es => "settings.language.es",
    };
    let rule = |cx: &App| div().flex_none().h(px(1.)).bg(hsla(Theme::of(cx).tokens().colors.stroke)).into_any_element();
    let open = hub.settings.quick.open;
    let languages = hub.settings.quick.languages;
    let light_state = window.use_keyed_state("quick-light-state", cx, |_, _| (None::<usize>, false, languages, true));
    let (mut last_lit, mut active, was_languages, mut fresh) = *light_state.read(cx);
    let reset = !open || was_languages != languages;
    if reset {
        last_lit = None;
        active = false;
        fresh = true;
        light_state.update(cx, |s, _| *s = (None, false, languages, true));
    }
    let transition = if reset { Transition::INSTANT } else { Transition::hover(cx) };
    let shown = animate("quick-light-shown", f32::from(u8::from(active)), transition, window, cx);
    let mut lit = None;
    let items = if languages {
        let mut items = vec![
            row(
                "quick-back",
                0,
                &mut lit,
                last_lit,
                fresh,
                shown,
                Lead::Glyph("chevronLeft", false),
                t(cx, "quick.language"),
                None,
                None,
                |hub, window, cx| hub.show_languages(false, window, cx),
                window,
                cx,
            ),
            rule(cx),
        ];
        for (idx, (id, pref)) in
            [("quick-system", LanguagePref::System), ("quick-en", LanguagePref::En), ("quick-es", LanguagePref::Es)]
                .into_iter()
                .enumerate()
        {
            items.push(row(
                id,
                idx + 1,
                &mut lit,
                last_lit,
                fresh,
                shown,
                Lead::Check(language == pref),
                t(cx, language_name(pref)),
                None,
                Some(language == pref),
                move |hub, window, cx| {
                    edit(cx, |c| c.general.language = pref);
                    hub.show_languages(false, window, cx);
                },
                window,
                cx,
            ));
        }
        items
    } else {
        let switch = |id: &'static str, on: bool, key: &str, cx: &App| {
            Toggle::new(id, on, t(cx, key)).decorative().into_any_element()
        };
        let startup_switch = switch("quick-startup-switch", startup, "quick.startup", cx);
        let hide_switch = switch("quick-autohide-switch", auto_hide, "quick.autoHide", cx);
        let theme = Theme::of(cx).clone();
        let value = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(theme.px(12.0))
            .child(
                div()
                    .text_size(theme.text_size(TextSize::Caption))
                    .text_color(hsla(theme.tokens().colors.text_secondary))
                    .child(t(cx, language_name(language))),
            )
            .child(chevron(cx))
            .into_any_element();
        let all_chevron = chevron(cx);
        vec![
            row(
                "quick-startup",
                0,
                &mut lit,
                last_lit,
                fresh,
                shown,
                Lead::Glyph("power", startup),
                t(cx, "quick.startup"),
                Some(startup_switch),
                Some(startup),
                move |hub, _, cx| hub.set_startup(!startup, cx),
                window,
                cx,
            ),
            row(
                "quick-autohide",
                1,
                &mut lit,
                last_lit,
                fresh,
                shown,
                Lead::Glyph("eyeOff", auto_hide),
                t(cx, "quick.autoHide"),
                Some(hide_switch),
                Some(auto_hide),
                move |_, _, cx| edit(cx, |c| c.dock.auto_hide = !auto_hide),
                window,
                cx,
            ),
            row(
                "quick-language",
                2,
                &mut lit,
                last_lit,
                fresh,
                shown,
                Lead::Glyph("language", false),
                t(cx, "quick.language"),
                Some(value),
                None,
                |hub, window, cx| hub.show_languages(true, window, cx),
                window,
                cx,
            ),
            rule(cx),
            row(
                "quick-all",
                3,
                &mut lit,
                last_lit,
                fresh,
                shown,
                Lead::Glyph("settings", false),
                t(cx, "quick.all"),
                Some(all_chevron),
                None,
                |hub, window, cx| hub.open_settings(window, cx),
                window,
                cx,
            ),
        ]
    };
    if open {
        let next_active = lit.is_some();
        let next_last = lit.or_else(|| (shown > 0.001).then_some(last_lit).flatten());
        let next_fresh = next_last.is_none() || last_lit.is_none();
        if next_last != last_lit || next_active != active || next_fresh != fresh {
            light_state.update(cx, |s, _| *s = (next_last, next_active, languages, next_fresh));
            zuno_ui::motion::frame(window, cx);
        }
    }
    items
}

/// The flyout, anchored above the gear.
pub fn render(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let gear = ui::anchor_bounds(&"hub-settings".into(), window, cx)?;
    let open = hub.settings.quick.open;
    let zoom_gap = Theme::of(cx).px(8.0);
    let at = point(gear.right(), gear.top() - zoom_gap);
    let view = cx.entity().downgrade();
    let close = move |window: &mut Window, cx: &mut App| {
        // A press on the gear is left to the gear, which toggles.
        if ui::anchor_bounds(&"hub-settings".into(), window, cx).is_some_and(|b| b.contains(&window.mouse_position())) {
            return;
        }
        let _ = view.update(cx, |hub, cx| hub.dismiss_quick_settings(window, cx));
    };
    let languages = hub.settings.quick.languages;
    if !open {
        let light_state =
            window.use_keyed_state("quick-light-state", cx, |_, _| (None::<usize>, false, languages, true));
        if light_state.read(cx).1 || light_state.read(cx).0.is_some() {
            light_state.update(cx, |s, _| *s = (None, false, languages, true));
        }
    }
    // Rows stay while the flyout plays its exit.
    let present = presence(&"quick-rows-presence".into(), open, window, cx).is_some();
    let items = if present { rows(hub, window, cx) } else { Vec::new() };
    // Slide horizontally only when swapping between main rows and languages, never on initial mount.
    let swap_state = window.use_keyed_state("quick-rows-state", cx, |_, _| (open, languages, 0.0_f32, None::<Instant>));
    let (was_open, was_languages, mut dir, mut started) = *swap_state.read(cx);
    if open && !was_open {
        dir = 0.0;
        started = None;
        swap_state.update(cx, |state, _| *state = (open, languages, dir, started));
    } else if open && languages != was_languages {
        dir = if languages { 1.0 } else { -1.0 };
        started = Some(Instant::now());
        swap_state.update(cx, |state, _| *state = (open, languages, dir, started));
    } else if !open && was_open {
        swap_state.update(cx, |state, _| *state = (open, languages, dir, started));
    }
    let enter = started.map_or(1.0, |since| Transition::enter(cx).progress(since.elapsed()));
    if enter < 1.0 {
        zuno_ui::motion::frame(window, cx);
    }
    let dx = Theme::of(cx).px(14.0 * dir * (1.0 - enter));
    let gap = Theme::of(cx).px(2.0);
    let body = div()
        .id("quick-settings")
        .role(Role::Menu)
        .track_focus(&hub.settings.quick.focus)
        .on_action(cx.listener(|hub, _: &Cancel, window, cx| {
            if hub.settings.quick.languages {
                hub.show_languages(false, window, cx);
            } else {
                hub.dismiss_quick_settings(window, cx);
            }
        }))
        .on_action(|_: &SelectNext, window, cx| window.focus_next(cx))
        .on_action(|_: &SelectPrev, window, cx| window.focus_prev(cx))
        .relative()
        .left(dx)
        .flex()
        .flex_col()
        .gap(gap)
        .children(items);
    Some(
        Popover::new("quick-flyout", open, t(cx, "quick.title"), at, Anchor::BottomRight, close)
            .width(WIDTH)
            .inset(6.0, 2.0)
            .child(body)
            .into_any_element(),
    )
}
