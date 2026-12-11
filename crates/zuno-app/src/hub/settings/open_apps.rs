//! Settings › Widgets › Open apps: what is measured, how often, and what End task may touch.

use gpui_base::input::InputEvent;
use zuno_core::open_apps::{DEFAULT_NEVER, INTERVALS, MemoryAs, Options, PROTECTED_SHOWN, SHOWN, Sort};
use zuno_shell::gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FontWeight, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    InputState, Theme,
    components::{Dropdown, Glyph, SearchInput, Toggle},
    i18n::{plural, t, t_with},
    style::focus_ring,
    theme::{TextSize, hsla},
};

use super::{Hub, edit};
use crate::{
    hub::{
        home::on_hub,
        ui::{self, handler, interactive},
    },
    state::Store,
    widgets::kinds::open_apps::task_manager_link,
};

/// The page's own state.
#[derive(Default)]
pub struct PageUi {
    /// "Add a process name", created the first time the page shows.
    name: Option<Entity<InputState>>,
    /// The field's hint as last set (it follows the language).
    hint: SharedString,
}

fn set(cx: &mut App, f: impl FnOnce(&mut Options)) {
    edit(cx, |c| c.edit_open_apps(f));
}

/// A raised card holding one pane.
fn pane(theme: &Theme, width: f32) -> Div {
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    div()
        .flex_grow(1.0)
        .flex_basis(theme.px(width))
        .max_w(theme.px(width * 1.5))
        .flex()
        .flex_col()
        .gap(theme.px(12.0))
        .p(theme.px(14.0))
        .rounded(theme.px(8.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
}

fn title(theme: &Theme, content: SharedString) -> Div {
    div().text_size(theme.px(13.0)).font_weight(FontWeight::BOLD).child(content)
}

fn line(theme: &Theme, content: SharedString, size: f32, tertiary: bool) -> Div {
    let c = &theme.tokens().colors;
    div()
        .text_size(theme.px(size))
        .line_height(theme.px((size * 1.4).round()))
        .text_color(hsla(if tertiary { c.text_tertiary } else { c.text_secondary }))
        .child(content)
}

fn separator(theme: &Theme) -> Div {
    div().h(theme.px(1.0)).w_full().bg(hsla(theme.tokens().colors.stroke))
}

#[allow(clippy::too_many_arguments)]
fn checkbox(
    id: &'static str,
    label: &str,
    description: &str,
    checked: bool,
    apply: fn(&mut Options, bool),
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let name = t(cx, label);
    let element: ElementId = id.into();
    let (el, i) = interactive(
        element.clone(),
        name.clone(),
        Some(handler(move |_, cx| set(cx, |o| apply(o, !checked)))),
        window,
        cx,
    );
    let mark = div().flex_none().size(s(16.0)).flex().items_center().justify_center().rounded(s(4.0)).map(|el| {
        if checked {
            el.bg(hsla(c.accent)).child(Glyph::new("check").size(12.0).color(hsla(c.text_on_accent)))
        } else {
            el.bg(hsla(c.field_focus)).shadow(vec![theme.ring(c.stroke_strong)])
        }
    });
    let el = el
        .role(Role::CheckBox)
        .flex()
        .items_center()
        .gap(s(10.0))
        .rounded(theme.radius_control())
        .bg(hsla(c.subtle_hover).opacity(i.hover))
        .child(mark)
        .child(div().flex_1().min_w_0().child(div().text_size(s(12.0)).child(name)).child(line(
            theme,
            t(cx, description),
            10.0,
            true,
        )))
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 2.0)));
    ui::measure(&element, el, window, cx).into_any_element()
}

/// Equal-width choices, one selected.
fn segmented<T: Copy + PartialEq + 'static>(
    id: &'static str,
    choices: &[(T, SharedString)],
    current: T,
    apply: fn(&mut Options, T),
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let mut items = Vec::new();
    for (index, (value, label)) in choices.iter().enumerate() {
        let value = *value;
        let selected = value == current;
        let element: ElementId = SharedString::from(format!("{id}:{index}")).into();
        let (el, i) = interactive(
            element.clone(),
            label.clone(),
            Some(handler(move |_, cx| set(cx, |o| apply(o, value)))),
            window,
            cx,
        );
        let el = el
            .role(Role::RadioButton)
            .h(s(24.0))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(s(4.0))
            .text_size(s(11.0))
            .map(|el| {
                if selected {
                    el.bg(hsla(c.field_focus))
                        .shadow(theme.shadows(&theme.tokens().shadows.control))
                        .font_weight(theme.semibold())
                } else {
                    el.bg(hsla(c.subtle_hover).opacity(i.hover)).text_color(hsla(c.text_tertiary))
                }
            })
            .child(label.clone())
            .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
        items.push(div().flex_1().child(ui::measure(&element, el, window, cx).w_full()));
    }
    div().flex().gap(s(2.0)).p(s(2.0)).rounded(s(6.0)).bg(hsla(c.subtle)).children(items).into_any_element()
}

fn dropdown<T: Copy + PartialEq + 'static>(
    id: &'static str,
    label: &str,
    choices: Vec<(T, SharedString)>,
    current: T,
    apply: fn(&mut Options, T),
    theme: &Theme,
    cx: &App,
) -> Div {
    let selected = choices.iter().position(|(v, _)| *v == current).unwrap_or(0);
    let labels: Vec<SharedString> = choices.iter().map(|(_, l)| l.clone()).collect();
    let name = t(cx, label);
    div()
        .flex()
        .flex_col()
        .gap(theme.px(6.0))
        .child(line(theme, name.clone(), 10.0, false).font_weight(theme.semibold()))
        .child(Dropdown::new(id, labels, selected, name).on_change(move |index, _, cx| {
            if let Some((value, _)) = choices.get(index) {
                let value = *value;
                set(cx, |o| apply(o, value));
            }
        }))
}

/// The "Widgets" crumb.
fn back_to_widgets(theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let c = &theme.tokens().colors;
    let id: ElementId = "open-apps-crumb".into();
    let label = t(cx, "settings.nav.widgets");
    let (el, i) = interactive(
        id.clone(),
        label.clone(),
        Some(handler(on_hub(cx, |hub, window, cx| hub.set_widget_page(None, window, cx)))),
        window,
        cx,
    );
    let el = el
        .rounded(theme.radius_control())
        .text_color(hsla(if i.hover > 0.5 { c.text_primary } else { c.text_tertiary }))
        .child(label)
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

fn header(options: &Options, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let intervals =
        INTERVALS.iter().map(|&n| (n, plural(cx, "settings.openApps.seconds", u64::from(n), &[]))).collect::<Vec<_>>();
    let sorts = [
        (Sort::Usage, "settings.openApps.sort.usage"),
        (Sort::Cpu, "widgets.openApps.cpu"),
        (Sort::Memory, "widgets.openApps.ram"),
        (Sort::Gpu, "widgets.openApps.gpu"),
    ]
    .map(|(v, key)| (v, t(cx, key)))
    .to_vec();
    let shown = SHOWN.iter().map(|&n| (n, t_with(cx, "settings.openApps.top", &[("count", &n)]))).collect::<Vec<_>>();
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let controls = div()
        .flex()
        .gap(s(16.0))
        .p(s(14.0))
        .rounded(s(8.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .child(dropdown(
            "open-apps-interval",
            "settings.openApps.interval",
            intervals,
            options.interval,
            |o, v| o.interval = v,
            theme,
            cx,
        ))
        .child(dropdown(
            "open-apps-sort",
            "settings.openApps.sortBy",
            sorts,
            options.sort,
            |o, v| o.sort = v,
            theme,
            cx,
        ))
        .child(dropdown(
            "open-apps-shown",
            "settings.openApps.shown",
            shown,
            options.shown,
            |o, v| o.shown = v,
            theme,
            cx,
        ));
    let crumb = div()
        .flex()
        .items_center()
        .gap(s(8.0))
        .text_size(s(11.0))
        .child(back_to_widgets(theme, window, cx))
        .child(Glyph::new("chevronRight").size(11.0).color(hsla(c.text_tertiary)))
        .child(div().font_weight(theme.semibold()).child(t(cx, "widgets.kind.openApps")));
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_between()
        .gap(s(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(s(4.0))
                .child(crumb)
                .child(
                    div()
                        .text_size(theme.text_size(TextSize::Subtitle))
                        .font_weight(FontWeight::BOLD)
                        .child(t(cx, "widgets.kind.openApps")),
                )
                .child(line(theme, t(cx, "settings.openApps.desc"), 11.0, false)),
        )
        .child(controls)
}

/// Id, label key, state and setter of a "What to measure" row.
type Measure = (&'static str, &'static str, bool, fn(&mut Options, bool));

fn measure_pane(options: &Options, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let boxes: [Measure; 5] = [
        ("open-apps-cpu", "settings.openApps.cpu", options.cpu, |o, v| o.cpu = v),
        ("open-apps-memory", "settings.openApps.memory", options.memory, |o, v| o.memory = v),
        ("open-apps-gpu", "settings.openApps.gpu", options.gpu, |o, v| o.gpu = v),
        ("open-apps-disk", "settings.openApps.disk", options.disk, |o, v| o.disk = v),
        ("open-apps-count", "settings.openApps.count", options.process_count, |o, v| o.process_count = v),
    ];
    let mut pane = pane(theme, 300.0).child(title(theme, t(cx, "settings.openApps.measure")));
    for (id, key, checked, apply) in boxes {
        pane = pane.child(checkbox(id, key, &format!("{key}.desc"), checked, apply, theme, window, cx));
    }
    let units = [
        (MemoryAs::Gigabytes, SharedString::from("GB")),
        (MemoryAs::Percent, t(cx, "settings.openApps.memoryPercent")),
    ];
    pane.child(separator(theme))
        .child(line(theme, t(cx, "settings.openApps.memoryAs"), 10.0, false).font_weight(theme.semibold()))
        .child(segmented("open-apps-unit", &units, options.memory_as, |o, v| o.memory_as = v, theme, window, cx))
}

/// Label, description and glyph of a never-list entry.
fn never_entry(name: &str, cx: &App) -> (&'static str, SharedString, SharedString) {
    let [idle, defender, zuno] = DEFAULT_NEVER;
    if name == idle {
        ("cpu", name.to_string().into(), t(cx, "settings.openApps.never.windows"))
    } else if name == defender {
        ("shield", t(cx, "settings.openApps.never.antimalware"), t(cx, "settings.openApps.never.security"))
    } else if name == zuno {
        ("widgets", name.to_string().into(), t(cx, "settings.openApps.never.zuno"))
    } else {
        ("app", name.to_string().into(), t(cx, "settings.openApps.never.added"))
    }
}

fn background_pane(
    options: &Options,
    input: &Entity<InputState>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let label = t(cx, "settings.openApps.background.show");
    let show = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(s(10.0))
        .child(div().flex_1().text_size(s(12.0)).child(label.clone()))
        .child(
            Toggle::new("open-apps-background", options.background, label)
                .on_change(|v, _, cx| set(cx, |o| o.background = v)),
        );
    let counts = [1u32, 2, 3].map(|n| (n, SharedString::from(n.to_string())));
    let mut pane = pane(theme, 360.0)
        .child(title(theme, t(cx, "settings.openApps.background")))
        .child(show)
        .child(line(theme, t(cx, "settings.openApps.background.count"), 10.0, false).font_weight(theme.semibold()))
        .child(segmented(
            "open-apps-howmany",
            &counts,
            options.background_count,
            |o, v| o.background_count = v,
            theme,
            window,
            cx,
        ))
        .child(separator(theme))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(s(10.0))
                .child(div().text_size(s(12.0)).font_weight(theme.semibold()).child(t(cx, "settings.openApps.never")))
                .child(line(theme, t(cx, "settings.openApps.never.desc"), 10.0, true)),
        );
    for name in &options.never {
        let (glyph, shown, note) = never_entry(name, cx);
        let id: ElementId = SharedString::from(format!("never:{name}")).into();
        let removed = name.clone();
        let (el, i) = interactive(
            id.clone(),
            t_with(cx, "settings.openApps.never.remove", &[("name", &shown)]),
            Some(handler(move |_, cx| {
                let removed = removed.clone();
                set(cx, |o| o.never.retain(|n| *n != removed));
            })),
            window,
            cx,
        );
        let remove = el
            .flex_none()
            .size(s(24.0))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .child(Glyph::new("cancel").size(12.0).color(hsla(c.text_tertiary)))
            .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
        pane = pane.child(
            div()
                .flex()
                .items_center()
                .gap(s(10.0))
                .pl(s(6.0))
                .child(Glyph::new(glyph).size(14.0).color(hsla(c.text_secondary)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(s(11.0)).font_weight(theme.semibold()).child(shown))
                        .child(line(theme, note, 10.0, true)),
                )
                .child(ui::measure(&id, remove, window, cx)),
        );
    }
    let field = ui::field(input, t(cx, "settings.openApps.never.add"), 30.0, window, cx);
    pane.child(
        div()
            .flex()
            .items_center()
            .gap(s(8.0))
            .child(Glyph::new("plus").size(14.0).color(hsla(c.accent_glyph)))
            .child(field.flex_1().min_w_0().text_size(s(11.0))),
    )
}

fn end_pane(options: &Options, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let switch = |id: &'static str, key: &str, checked: bool, apply: fn(&mut Options, bool), cx: &App| {
        let label = t(cx, key);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(s(10.0))
            .child(div().flex_1().text_size(s(12.0)).child(label.clone()))
            .child(Toggle::new(id, checked, label).on_change(move |v, _, cx| set(cx, |o| apply(o, v))))
    };
    let ask =
        switch("open-apps-ask", "settings.openApps.ask", options.ask_before_ending, |o, v| o.ask_before_ending = v, cx);
    let polite =
        switch("open-apps-polite", "settings.openApps.polite", options.close_politely, |o, v| o.close_politely = v, cx);
    let protected = PROTECTED_SHOWN.map(|name| {
        div()
            .flex()
            .items_center()
            .gap(s(8.0))
            .child(Glyph::new("lock").size(13.0).color(hsla(c.text_tertiary)))
            .child(line(theme, name.into(), 11.0, false))
    });
    let link = task_manager_link("settings-apps", theme, window, cx);
    pane(theme, 260.0)
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(8.0))
                .child(Glyph::new("cancel").size(14.0).color(hsla(c.danger)))
                .child(title(theme, t(cx, "widgets.openApps.endTask"))),
        )
        .child(ask)
        .child(polite)
        .child(line(theme, t(cx, "settings.openApps.polite.desc"), 10.0, true))
        .child(separator(theme))
        .child(line(theme, t(cx, "settings.openApps.protected"), 11.0, false).font_weight(theme.semibold()))
        .children(protected)
        .child(div().flex().child(link))
}

/// The whole page, below the settings header.
pub fn page(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let input = match &hub.settings.open_apps.name {
        Some(input) => input.clone(),
        None => {
            let input = SearchInput::state(window, cx);
            cx.subscribe_in(&input, window, |_, state, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let name = state.read(cx).value().to_string();
                    set(cx, |o| {
                        o.never_show(&name);
                    });
                    state.update(cx, |s, cx| s.set_value("", window, cx));
                    cx.notify();
                }
            })
            .detach();
            hub.settings.open_apps.name = Some(input.clone());
            input
        }
    };
    let hint = t(cx, "settings.openApps.never.add");
    if hub.settings.open_apps.hint != hint {
        hub.settings.open_apps.hint = hint.clone();
        input.update(cx, |state, cx| state.set_placeholder(hint, window, cx));
    }
    let theme = Theme::of(cx).clone();
    let options = Store::of(cx).config.open_apps();
    let head = header(&options, &theme, window, cx);
    let panes = div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(theme.px(16.0))
        .child(measure_pane(&options, &theme, window, cx))
        .child(background_pane(&options, &input, &theme, window, cx))
        .child(end_pane(&options, &theme, window, cx));
    vec![head.into_any_element(), div().h(theme.px(8.0)).into_any_element(), panes.into_any_element()]
}
