//! Settings › Widgets › Focus: session lengths, the sky scenes and what goes quiet while
//! focusing. Self-contained: [`page`] keeps its own text fields.

use gpui_base::input::InputEvent;
use zuno_core::{
    focus::{
        Clock, EXTENSIONS, EndSound, FocusSettings, MAX_BREAK_MIN, MAX_FOCUS_MIN, MAX_LABEL, MAX_SESSIONS, Ranges,
        Scene, SceneChoice,
    },
    widgets::WidgetKind,
};
use zuno_shell::gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, Focusable as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    InputState, Theme,
    components::{Dropdown, Glyph, SearchInput, Toggle},
    i18n::t,
    style::{focus_ring, mix},
    theme::{TextSize, hsla},
};

use super::{Hub, NAV_WIDTH};
use crate::{
    hub::{
        edit,
        home::on_hub,
        ui::{self, handler, interactive},
    },
    widgets::kinds::focus::{runtime, scene},
};

const SCENES: [(SceneChoice, &str); 4] = [
    (SceneChoice::Auto, "settings.focus.scene.auto"),
    (SceneChoice::Day, "settings.focus.scene.day"),
    (SceneChoice::Afternoon, "settings.focus.scene.afternoon"),
    (SceneChoice::Night, "settings.focus.scene.night"),
];

const SOUNDS: [(EndSound, &str); 3] = [
    (EndSound::Chime, "settings.focus.sound.chime"),
    (EndSound::System, "settings.focus.sound.system"),
    (EndSound::None, "settings.focus.sound.none"),
];

/// Content widths (logical px) from which the three, or two, columns fit side by side.
const THREE_COLUMNS: f32 = 970.0;
const TWO_COLUMNS: f32 = 580.0;

/// What a text field writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Focus,
    ShortBreak,
    LongBreak,
    Every,
    Label,
    DayStart,
    AfternoonStart,
    NightStart,
}

impl Field {
    const ALL: [Self; 8] = [
        Self::Focus,
        Self::ShortBreak,
        Self::LongBreak,
        Self::Every,
        Self::Label,
        Self::DayStart,
        Self::AfternoonStart,
        Self::NightStart,
    ];

    /// The stored value as the field shows it. Scene ranges come from `ranges` (the sun may set
    /// them).
    fn text(self, s: &FocusSettings, ranges: Ranges) -> String {
        match self {
            Self::Focus => s.focus_min.to_string(),
            Self::ShortBreak => s.short_break_min.to_string(),
            Self::LongBreak => s.long_break_min.to_string(),
            Self::Every => s.long_break_every.to_string(),
            Self::Label => s.label.clone(),
            Self::DayStart => ranges.day.to_string(),
            Self::AfternoonStart => ranges.afternoon.to_string(),
            Self::NightStart => ranges.night.to_string(),
        }
    }

    /// Saves what was typed once it is a complete, usable value.
    fn commit(self, text: &str, cx: &mut App) {
        let number = |max: u32| text.trim().parse::<u32>().ok().filter(|n| (1..=max).contains(n));
        // A time is complete once it has its two minute digits.
        let time = || text.trim().split_once(':').filter(|(_, m)| m.len() == 2).and_then(|_| Clock::parse(text));
        let change: Option<Change> = match self {
            Self::Focus => number(MAX_FOCUS_MIN).map(|v| Box::new(move |s: &mut FocusSettings| s.focus_min = v) as _),
            Self::ShortBreak => {
                number(MAX_BREAK_MIN).map(|v| Box::new(move |s: &mut FocusSettings| s.short_break_min = v) as _)
            }
            Self::LongBreak => {
                number(MAX_BREAK_MIN).map(|v| Box::new(move |s: &mut FocusSettings| s.long_break_min = v) as _)
            }
            Self::Every => {
                number(MAX_SESSIONS).map(|v| Box::new(move |s: &mut FocusSettings| s.long_break_every = v) as _)
            }
            Self::Label => {
                let label: String = text.chars().take(MAX_LABEL).collect();
                Some(Box::new(move |s: &mut FocusSettings| s.label = label) as _)
            }
            Self::DayStart => time().map(|v| Box::new(move |s: &mut FocusSettings| s.day_start = v) as _),
            Self::AfternoonStart => time().map(|v| Box::new(move |s: &mut FocusSettings| s.afternoon_start = v) as _),
            Self::NightStart => time().map(|v| Box::new(move |s: &mut FocusSettings| s.night_start = v) as _),
        };
        if let Some(change) = change {
            edit(cx, |c| c.edit_focus(change));
        }
    }
}

type Change = Box<dyn FnOnce(&mut FocusSettings)>;

struct Fields {
    inputs: Vec<(Field, Entity<InputState>)>,
    _events: Vec<Subscription>,
}

impl Fields {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let inputs: Vec<(Field, Entity<InputState>)> =
            Field::ALL.into_iter().map(|field| (field, SearchInput::state(window, cx))).collect();
        let events = inputs
            .iter()
            .map(|(field, input)| {
                let field = *field;
                cx.subscribe_in(input, window, move |_, input, event: &InputEvent, window, cx| match event {
                    InputEvent::Change if input.read(cx).focus_handle(cx).is_focused(window) => {
                        field.commit(&input.read(cx).value(), cx)
                    }
                    // Back to the stored value when what was typed is not one.
                    InputEvent::Blur | InputEvent::PressEnter { .. } => cx.notify(),
                    _ => {}
                })
            })
            .collect();
        Self { inputs, _events: events }
    }
}

/// A raised settings card with its title row.
fn pane(theme: &Theme, title: SharedString) -> Div {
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
        .when(!title.is_empty(), |el| {
            el.child(div().text_size(theme.px(13.0)).font_weight(theme.semibold()).child(title))
        })
}

fn small_label(theme: &Theme, text: SharedString) -> Div {
    div()
        .text_size(theme.text_size(TextSize::Small))
        .font_weight(theme.semibold())
        .text_color(hsla(theme.tokens().colors.text_secondary))
        .child(text)
}

fn divider(theme: &Theme) -> Div {
    div().flex_none().h(theme.px(1.0)).bg(hsla(theme.tokens().colors.stroke))
}

/// A row with a switch: an optional glyph, the text and the toggle.
fn switch_row(
    theme: &Theme,
    id: &'static str,
    glyph: Option<(&'static str, bool)>,
    text: SharedString,
    checked: bool,
    set: impl Fn(&mut FocusSettings, bool) + Clone + 'static,
) -> Div {
    let c = &theme.tokens().colors;
    div()
        .flex()
        .items_center()
        .gap(theme.px(10.0))
        .min_h(theme.px(30.0))
        .children(glyph.map(|(name, brand)| {
            let color =
                if brand { hsla(zuno_core::tokens::Rgba::new(0x58, 0x65, 0xF2, 255)) } else { hsla(c.text_secondary) };
            Glyph::new(name).size(15.0).color(color)
        }))
        .child(div().flex_1().min_w_0().text_size(theme.text_size(TextSize::Caption)).child(text.clone()))
        .child(Toggle::new(id, checked, text).on_change(move |value, _, cx| {
            let set = set.clone();
            edit(cx, |c| c.edit_focus(move |s| set(s, value)));
        }))
}

struct Page<'a> {
    theme: Theme,
    settings: FocusSettings,
    ranges: Ranges,
    fields: &'a Entity<Fields>,
}

impl Page<'_> {
    /// The text box of `field`, showing the stored value while it is not being typed in.
    fn input(&self, field: Field, label: SharedString, window: &mut Window, cx: &mut App) -> Div {
        let state = self.fields.read(cx).inputs.iter().find(|(f, _)| *f == field).map(|(_, s)| s.clone());
        let Some(state) = state else { return div() };
        let mut stored = field.text(&self.settings, self.ranges);
        // An empty label means the localized default, which the box shows as its value.
        if field == Field::Label && stored.is_empty() {
            stored = t(cx, "widgets.focus.defaultLabel").to_string();
        }
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        if !focused && *state.read(cx).value() != *stored {
            state.update(cx, |input, cx| input.set_value(stored, window, cx));
        }
        ui::field(&state, label, 30.0, window, cx)
    }

    fn sessions(&self, window: &mut Window, cx: &mut Context<Hub>) -> Div {
        let theme = &self.theme;
        let s = |v: f32| theme.px(v);
        let c = &theme.tokens().colors;
        let row = |field: Field, name: &str, unit: &str, window: &mut Window, cx: &mut Context<Hub>| {
            let label = t(cx, name);
            let unit = t(cx, unit);
            div()
                .flex()
                .items_center()
                .gap(s(8.0))
                .h(s(30.0))
                .child(div().flex_1().min_w_0().text_size(theme.text_size(TextSize::Caption)).child(label.clone()))
                .child(
                    self.input(field, label, window, cx)
                        .w(s(110.0))
                        .gap(s(6.0))
                        .text_size(theme.text_size(TextSize::Caption))
                        .child(
                            div()
                                .flex_none()
                                .text_size(theme.text_size(TextSize::Small))
                                .text_color(hsla(c.text_tertiary))
                                .child(unit),
                        ),
                )
        };
        let extend = self.settings.extend_secs;
        let mut segments = Vec::new();
        for (index, seconds) in EXTENSIONS.into_iter().enumerate() {
            let key = ["settings.focus.extend.30", "settings.focus.extend.60", "settings.focus.extend.300"][index];
            let selected = seconds == extend;
            let id: ElementId = SharedString::from(format!("focus-extend-{seconds}")).into();
            let (el, i) = interactive(
                id.clone(),
                t(cx, key),
                Some(handler(move |_, cx| {
                    edit(cx, |c| c.edit_focus(|s| s.extend_secs = seconds));
                })),
                window,
                cx,
            );
            let el = el
                .aria_selected(selected)
                .flex_1()
                .h(s(26.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme.radius_control())
                .text_size(theme.text_size(TextSize::Small))
                .map(|el| {
                    if selected {
                        let mut shadows = vec![theme.ring(c.card_stroke)];
                        shadows.extend(theme.shadows(&theme.tokens().shadows.card));
                        el.bg(hsla(c.card_solid)).font_weight(theme.semibold()).shadow(shadows)
                    } else {
                        el.text_color(hsla(c.text_secondary)).bg(mix(
                            hsla(c.subtle_hover).opacity(0.0),
                            hsla(c.subtle_hover),
                            i.hover,
                        ))
                    }
                })
                .child(t(cx, key))
                .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
            segments.push(ui::measure(&id, el, window, cx).flex_1().flex());
        }
        let label = t(cx, "settings.focus.label");
        pane(theme, t(cx, "settings.focus.sessions"))
            .child(row(Field::Focus, "settings.focus.length.focus", "settings.focus.unit.minutes", window, cx))
            .child(row(Field::ShortBreak, "settings.focus.length.short", "settings.focus.unit.minutes", window, cx))
            .child(row(Field::LongBreak, "settings.focus.length.long", "settings.focus.unit.minutes", window, cx))
            .child(row(Field::Every, "settings.focus.every", "settings.focus.unit.sessions", window, cx))
            .child(divider(theme))
            .child(
                div().flex().flex_col().gap(s(5.0)).child(small_label(theme, t(cx, "settings.focus.extend"))).child(
                    div().flex().p(s(1.0)).rounded(theme.radius_control()).bg(hsla(c.subtle)).children(segments),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s(5.0))
                    .child(small_label(theme, label.clone()))
                    .child(self.input(Field::Label, label, window, cx).text_size(theme.text_size(TextSize::Caption))),
            )
    }

    /// The small picture of a scene with its range.
    fn scene_column(
        &self,
        which: Scene,
        name: &str,
        from: Field,
        to: Field,
        window: &mut Window,
        cx: &mut Context<Hub>,
    ) -> Div {
        let theme = &self.theme;
        let s = |v: f32| theme.px(v);
        let name = t(cx, name);
        let from_label: SharedString = format!("{name}: {}", t(cx, "settings.focus.from")).into();
        let to_label: SharedString = format!("{name}: {}", t(cx, "settings.focus.to")).into();
        let from = self.input(from, from_label, window, cx);
        let to = self.input(to, to_label, window, cx);
        // The sun's times are not typed.
        let fixed = self.settings.use_sun && !runtime::location_failed(cx);
        let time = |el: Div| {
            el.flex_1().min_w_0().text_size(theme.text_size(TextSize::Small)).when(fixed, |el| el.opacity(0.55))
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(s(8.0))
            .child(scene::tile(theme, which, t(cx, "settings.focus.sample")))
            .child(div().text_size(theme.text_size(TextSize::Caption)).font_weight(theme.semibold()).child(name))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s(5.0))
                    .child(time(from))
                    .child(
                        div()
                            .flex_none()
                            .text_color(hsla(theme.tokens().colors.text_tertiary))
                            .child(t(cx, "settings.focus.rangeDash")),
                    )
                    .child(time(to)),
            )
    }

    fn scenes(&self, window: &mut Window, cx: &mut Context<Hub>) -> Div {
        let theme = &self.theme;
        let s = |v: f32| theme.px(v);
        let c = &theme.tokens().colors;
        let columns = div()
            .flex()
            .gap(s(12.0))
            .child(self.scene_column(
                Scene::Day,
                "settings.focus.scene.day",
                Field::DayStart,
                Field::AfternoonStart,
                window,
                cx,
            ))
            .child(self.scene_column(
                Scene::Afternoon,
                "settings.focus.scene.afternoon",
                Field::AfternoonStart,
                Field::NightStart,
                window,
                cx,
            ))
            .child(self.scene_column(
                Scene::Night,
                "settings.focus.scene.night",
                Field::NightStart,
                Field::DayStart,
                window,
                cx,
            ));
        let failed = runtime::location_failed(cx);
        pane(theme, SharedString::default())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s(10.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(s(13.0))
                            .font_weight(theme.semibold())
                            .child(t(cx, "settings.focus.scenes")),
                    )
                    .child(
                        div()
                            .text_size(theme.text_size(TextSize::Small))
                            .text_color(hsla(c.text_tertiary))
                            .child(t(cx, "settings.focus.scenes.hint")),
                    ),
            )
            .child(columns)
            .child(divider(theme))
            .child(switch_row(
                theme,
                "focus-use-sun",
                None,
                t(cx, "settings.focus.useSun"),
                self.settings.use_sun,
                |s, v| s.use_sun = v,
            ))
            .when(failed, |el| {
                el.child(
                    div()
                        .text_size(theme.text_size(TextSize::Small))
                        .text_color(hsla(c.danger))
                        .child(t(cx, "settings.focus.useSun.failed")),
                )
            })
            .child(switch_row(
                theme,
                "focus-animate",
                None,
                t(cx, "settings.focus.animate"),
                self.settings.animate,
                |s, v| s.animate = v,
            ))
    }

    fn quiet(&self, cx: &mut Context<Hub>) -> Div {
        let theme = &self.theme;
        pane(theme, t(cx, "settings.focus.while"))
            .child(switch_row(
                theme,
                "focus-hide-discord",
                Some(("focusDiscord", true)),
                t(cx, "settings.focus.hideDiscord"),
                self.settings.hide_discord_previews,
                |s, v| s.hide_discord_previews = v,
            ))
            .child(switch_row(
                theme,
                "focus-lower-music",
                Some(("music", false)),
                t(cx, "settings.focus.lowerMusic"),
                self.settings.lower_music,
                |s, v| s.lower_music = v,
            ))
            .child(switch_row(
                theme,
                "focus-dock-timer",
                Some(("dock", false)),
                t(cx, "settings.focus.dockTimer"),
                self.settings.dock_timer,
                |s, v| s.dock_timer = v,
            ))
    }

    /// Breadcrumb, title and what the page is about.
    fn title(&self, window: &mut Window, cx: &mut Context<Hub>) -> Div {
        let theme = &self.theme;
        let s = |v: f32| theme.px(v);
        let c = &theme.tokens().colors;
        let id: ElementId = "focus-crumb".into();
        let (crumb, i) = interactive(
            id.clone(),
            t(cx, "settings.widgets.back"),
            Some(handler(on_hub(cx, |hub, window, cx| hub.open_widget_page(None, window, cx)))),
            window,
            cx,
        );
        let crumb = crumb
            .rounded(theme.radius_control())
            .text_color(mix(hsla(c.text_tertiary), hsla(c.text_primary), i.hover))
            .child(t(cx, "settings.nav.widgets"))
            .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 1.0)));
        div()
            .flex()
            .flex_col()
            .gap(s(2.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(s(6.0))
                    .text_size(theme.text_size(TextSize::Small))
                    .child(ui::measure(&id, crumb, window, cx))
                    .child(Glyph::new("chevronRight").size(10.0).color(hsla(c.text_tertiary)))
                    .child(div().font_weight(theme.semibold()).child(t(cx, "widgets.kind.focus"))),
            )
            .child(div().text_size(s(20.0)).font_weight(theme.semibold()).child(t(cx, "widgets.kind.focus")))
            .child(
                div()
                    .text_size(theme.text_size(TextSize::Small))
                    .text_color(hsla(c.text_secondary))
                    .child(t(cx, "settings.focus.desc")),
            )
    }

    /// Scene, end sound and what starts on its own.
    fn options(&self, cx: &mut Context<Hub>) -> Div {
        let theme = &self.theme;
        let s = |v: f32| theme.px(v);
        let dropdown = |id: &'static str, name: &str, labels: Vec<SharedString>, selected: usize, cx: &App| {
            let name = t(cx, name);
            (
                div().flex().flex_col().gap(s(4.0)).child(small_label(theme, name.clone())),
                Dropdown::new(id, labels, selected, name),
            )
        };
        let (scene_box, scene_list) = dropdown(
            "focus-scene",
            "settings.focus.scene",
            SCENES.iter().map(|(_, key)| t(cx, key)).collect(),
            SCENES.iter().position(|(v, _)| *v == self.settings.scene).unwrap_or(0),
            cx,
        );
        let (sound_box, sound_list) = dropdown(
            "focus-sound",
            "settings.focus.sound",
            SOUNDS.iter().map(|(_, key)| t(cx, key)).collect(),
            SOUNDS.iter().position(|(v, _)| *v == self.settings.end_sound).unwrap_or(0),
            cx,
        );
        let switch = |id: &'static str, text: SharedString, checked: bool, set: fn(&mut FocusSettings, bool)| {
            div()
                .flex()
                .items_center()
                .gap(s(8.0))
                .child(Toggle::new(id, checked, text.clone()).on_change(move |value, _, cx| {
                    edit(cx, |c| c.edit_focus(|settings| set(settings, value)));
                }))
                .child(div().text_size(theme.text_size(TextSize::Small)).child(text))
        };
        pane(theme, SharedString::default())
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap(s(16.0))
            .py(s(10.0))
            .child(scene_box.child(scene_list.on_change(|index, _, cx| {
                if let Some((value, _)) = SCENES.get(index) {
                    edit(cx, |c| c.edit_focus(|s| s.scene = *value));
                }
            })))
            .child(sound_box.child(sound_list.on_change(|index, _, cx| {
                if let Some((value, _)) = SOUNDS.get(index) {
                    edit(cx, |c| c.edit_focus(|s| s.end_sound = *value));
                    zuno_core::focus::native::play(*value);
                }
            })))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(s(8.0))
                    .child(switch(
                        "focus-auto-breaks",
                        t(cx, "settings.focus.autoBreaks"),
                        self.settings.auto_breaks,
                        |s, v| s.auto_breaks = v,
                    ))
                    .child(switch(
                        "focus-auto-focus",
                        t(cx, "settings.focus.autoFocus"),
                        self.settings.auto_focus,
                        |s, v| s.auto_focus = v,
                    )),
            )
    }
}

/// The Focus page. When the widget is not added it offers to add it.
pub fn page(window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let stored = crate::state::Store::of(cx).config.focus_settings().cloned();
    let Some(settings) = stored else {
        let add =
            zuno_ui::components::Button::secondary("focus-add", t(cx, "widgets.add")).caption().on_click(|_, cx| {
                edit(cx, |c| c.add_widget(WidgetKind::Focus));
            });
        let card = zuno_ui::components::SettingCard::new("focus-missing", "focusCup", t(cx, "widgets.kind.focus"))
            .description(t(cx, "settings.widgets.add"))
            .control(add);
        return vec![card.into_any_element()];
    };
    let fields = window.use_keyed_state("focus-settings-fields", cx, Fields::new);
    let page = Page { theme: theme.clone(), settings, ranges: runtime::ranges(cx), fields: &fields };
    let title = page.title(window, cx);
    let options = page.options(cx);
    let sessions = page.sessions(window, cx);
    let scenes = page.scenes(window, cx);
    let quiet = page.quiet(cx);
    let width = f32::from(window.viewport_size().width) / theme.tokens().ui_scale - NAV_WIDTH - 32.0;
    let columns = if width >= THREE_COLUMNS {
        div()
            .flex()
            .items_start()
            .gap(s(16.0))
            .child(sessions.w(s(320.0)).flex_none())
            .child(scenes.flex_1().min_w_0())
            .child(quiet.w(s(280.0)).flex_none())
    } else if width >= TWO_COLUMNS {
        div()
            .flex()
            .items_start()
            .gap(s(16.0))
            .child(sessions.w(s(250.0)).flex_none())
            .child(div().flex_1().min_w_0().flex().flex_col().gap(s(16.0)).child(scenes).child(quiet))
    } else {
        div().flex().flex_col().gap(s(16.0)).child(sessions).child(scenes).child(quiet)
    };
    vec![
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(s(12.0))
            .mb(s(12.0))
            .child(title)
            .child(options)
            .into_any_element(),
        columns.into_any_element(),
    ]
}
