//! The subscription dialog (`widgets/SubscriptionDialog.svelte`): adds or edits a manual
//! renewal: a name that may borrow an installed app's icon (suggested while typing), the
//! renewal date and Monthly / Yearly. Editing without touching the date keeps its anchor.

use gpui_base::input::InputEvent;
use zuno_core::{
    hub::SubscriptionView,
    widgets::{Date, Repeat, Subscription},
};
use zuno_shell::gpui::{
    AnyElement, Context, ElementId, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    InputState, Theme,
    components::{AppIcon, Button, Dialog, Glyph, ItemKind, SearchInput},
    i18n::t,
    style::{focus_ring, mix},
    theme::{TextSize, hsla},
};

use super::{
    Hub, edit,
    home::on_hub,
    ui::{self, handler, interactive},
};

/// App suggestions shown under the name while it is typed.
const SUGGESTIONS: usize = 4;

pub struct SubscriptionUi {
    open: bool,
    /// The entry being edited; `None` adds one.
    initial: Option<SubscriptionView>,
    name: Entity<InputState>,
    date: Entity<InputState>,
    app: Option<String>,
    repeat: Repeat,
    failed: bool,
}

impl SubscriptionUi {
    pub fn new(window: &mut Window, cx: &mut Context<Hub>) -> Self {
        let name = SearchInput::state(window, cx);
        let date = SearchInput::state(window, cx);
        for state in [&name, &date] {
            cx.subscribe_in(state, window, |hub, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => hub.save_subscription(window, cx),
                _ => {}
            })
            .detach();
        }
        Self { open: false, initial: None, name, date, app: None, repeat: Repeat::Monthly, failed: false }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the dialog seeded from `entry` (or empty to add one), focus on the name.
    pub fn open(&mut self, entry: Option<SubscriptionView>, window: &mut Window, cx: &mut Context<Hub>) {
        let name = entry.as_ref().map(|e| e.name.clone()).unwrap_or_default();
        let date = entry.as_ref().map_or_else(zuno_core::widgets::today, |e| e.next);
        self.app = entry.as_ref().and_then(|e| e.app.clone());
        self.repeat = entry.as_ref().map_or(Repeat::Monthly, |e| e.repeat);
        self.initial = entry;
        self.failed = false;
        self.open = true;
        self.name.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
        });
        self.date.update(cx, |s, cx| s.set_value(date_text(date), window, cx));
        cx.notify();
    }

    pub fn close(&mut self) {
        self.open = false;
    }
}

fn date_text(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

impl Hub {
    /// Closes the dialog and returns the focus to the search field, as closing a set does.
    pub(super) fn close_subscription(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sub.close();
        self.focus_search(window, cx);
        cx.notify();
    }

    fn save_subscription(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let sub = &self.sub;
        let name = sub.name.read(cx).value().trim().to_string();
        let text = sub.date.read(cx).value().trim().to_string();
        let (Some(date), false) = (Date::parse(&text), name.is_empty()) else { return };
        // An untouched date keeps the original anchor, so a 31st stays the 31st in longer months.
        let anchor = match &sub.initial {
            Some(initial) if date == initial.next => initial.date,
            _ => date,
        };
        let entry = Subscription {
            id: sub.initial.as_ref().map(|e| e.id.clone()).unwrap_or_default(),
            name,
            app: sub.app.clone(),
            date: anchor,
            repeat: sub.repeat,
        };
        if edit(cx, |c| c.save_subscription(entry)).is_some() {
            self.close_subscription(window, cx);
        } else {
            self.sub.failed = true;
            cx.notify();
        }
    }
}

pub fn render(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let sub = &hub.sub;
    let title =
        t(cx, if sub.initial.is_some() { "widgets.subscriptions.editTitle" } else { "widgets.subscriptions.addTitle" });
    let name = sub.name.read(cx).value().to_string();
    let needle = name.trim().to_lowercase();
    let app = sub.app.as_ref().and_then(|id| hub.model.apps.iter().find(|a| &a.id == id)).cloned();
    let valid = !needle.is_empty() && Date::parse(sub.date.read(cx).value().trim()).is_some();

    let label = |text: SharedString| {
        div()
            .text_size(theme.text_size(TextSize::Small))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_secondary))
            .child(text)
    };
    let app_icon =
        app.as_ref().map(|app| AppIcon::new(ItemKind::App, app.icon.clone().map(SharedString::from)).size(16.0));
    let clear = app.as_ref().map(|_| {
        ui::square(
            "sub-app-clear",
            "close",
            t(cx, "widgets.subscriptions.app.clear"),
            24.0,
            false,
            handler(on_hub(cx, |hub, _, cx| {
                hub.sub.app = None;
                cx.notify();
            })),
            window,
            cx,
        )
    });
    let name_field = ui::field(&sub.name, t(cx, "widgets.subscriptions.name.placeholder"), 34.0, window, cx)
        .gap(s(8.0))
        .children(app_icon)
        .children(clear);
    // App suggestions while typing, so the entry can borrow an installed app's icon.
    let suggestions: Vec<AnyElement> = if app.is_some() || needle.chars().count() < 2 {
        Vec::new()
    } else {
        hub.model
            .apps
            .iter()
            .filter(|a| a.name.to_lowercase().contains(&needle))
            .take(SUGGESTIONS)
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .map(|choice| {
                let id: ElementId = SharedString::from(format!("sub-suggest:{}", choice.id)).into();
                let (choice_id, choice_name) = (choice.id.clone(), choice.name.clone());
                let (el, i) = interactive(
                    id.clone(),
                    choice.name.clone(),
                    Some(handler(on_hub(cx, move |hub, window, cx| {
                        hub.sub.app = Some(choice_id.clone());
                        let current = hub.sub.name.read(cx).value().trim().to_lowercase();
                        if current.is_empty() || choice_name.to_lowercase().contains(&current) {
                            let name = choice_name.clone();
                            hub.sub.name.update(cx, |s, cx| s.set_value(name, window, cx));
                        }
                        hub.sub.name.update(cx, |s, cx| s.focus(window, cx));
                        cx.notify();
                    }))),
                    window,
                    cx,
                );
                let el = el
                    .role(Role::ListBoxOption)
                    .h(s(30.0))
                    .flex()
                    .items_center()
                    .gap(s(8.0))
                    .px(s(8.0))
                    .rounded(theme.radius_control())
                    .bg(hsla(c.subtle_hover).opacity(i.hover))
                    .text_size(theme.text_size(TextSize::Caption))
                    .child(AppIcon::new(ItemKind::App, choice.icon.clone().map(SharedString::from)).size(16.0))
                    .child(ui::ellipsis(choice.name.clone()))
                    .child(
                        div()
                            .flex_none()
                            .text_size(theme.text_size(TextSize::Small))
                            .text_color(hsla(c.text_tertiary))
                            .child(t(cx, "widgets.subscriptions.app.use")),
                    )
                    .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), -2.0)));
                ui::measure(&id, el, window, cx).into_any_element()
            })
            .collect()
    };
    let segments: Vec<AnyElement> = [
        (Repeat::Monthly, "widgets.subscriptions.repeat.monthly"),
        (Repeat::Yearly, "widgets.subscriptions.repeat.yearly"),
    ]
    .into_iter()
    .map(|(option, key)| {
        let on = sub.repeat == option;
        let id: ElementId = SharedString::from(format!("sub-repeat:{key}")).into();
        let (el, i) = interactive(
            id.clone(),
            t(cx, key),
            Some(handler(on_hub(cx, move |hub, _, cx| {
                hub.sub.repeat = option;
                cx.notify();
            }))),
            window,
            cx,
        );
        let el = el
            .role(Role::RadioButton)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .h(s(28.0))
            .px(s(10.0))
            .flex()
            .items_center()
            .rounded(theme.radius_control())
            .text_size(theme.text_size(TextSize::Caption))
            .map(|el| {
                if on {
                    el.bg(hsla(c.card_solid)).shadow(vec![theme.ring(c.stroke)]).font_weight(theme.semibold())
                } else {
                    el.text_color(mix(hsla(c.text_secondary), hsla(c.text_primary), i.hover))
                }
            })
            .child(t(cx, key))
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 1.0)));
        ui::measure(&id, el, window, cx).into_any_element()
    })
    .collect();
    let date_row = div()
        .flex()
        .gap(s(12.0))
        .child(
            div().flex_1().flex().flex_col().gap(s(6.0)).child(label(t(cx, "widgets.subscriptions.date"))).child(
                ui::field(&sub.date, SharedString::from("YYYY-MM-DD"), 34.0, window, cx)
                    .gap(s(8.0))
                    .child(Glyph::new("calendar").size(14.0).color(hsla(c.text_secondary))),
            ),
        )
        .child(
            div().flex().flex_col().gap(s(6.0)).child(label(t(cx, "widgets.subscriptions.repeat"))).child(
                div()
                    .h(s(34.0))
                    .p(s(3.0))
                    .flex()
                    .items_center()
                    .gap(s(2.0))
                    .rounded(theme.radius_control())
                    .bg(hsla(c.subtle))
                    .id("sub-repeat")
                    .role(Role::RadioGroup)
                    .children(segments),
            ),
        );
    let body = div()
        .mt(s(8.0))
        .flex()
        .flex_col()
        .gap(s(12.0))
        .child(div().flex().flex_col().gap(s(6.0)).child(label(t(cx, "widgets.subscriptions.name"))).child(name_field))
        .when(!suggestions.is_empty(), |el| {
            el.child(
                div()
                    .mt(s(-6.0))
                    .flex()
                    .flex_col()
                    .id("sub-suggestions")
                    .role(Role::ListBox)
                    .aria_label(t(cx, "widgets.subscriptions.app"))
                    .children(suggestions),
            )
        })
        .child(date_row)
        .when(sub.failed, |el| {
            el.child(
                div()
                    .id("sub-error")
                    .role(Role::Alert)
                    .text_size(theme.text_size(TextSize::Caption))
                    .text_color(hsla(c.danger))
                    .child(t(cx, "widgets.subscriptions.saveFailed")),
            )
        });
    let mut actions: Vec<AnyElement> = Vec::new();
    if let Some(initial) = &sub.initial {
        let id = initial.id.clone();
        actions.push(
            Button::icon("sub-delete", "trash", t(cx, "widgets.subscriptions.delete"))
                .on_click(on_hub(cx, move |hub, window, cx| {
                    edit(cx, |c| c.remove_subscription(&id));
                    hub.close_subscription(window, cx);
                }))
                .into_any_element(),
        );
    }
    actions.push(
        Button::secondary("sub-cancel", t(cx, "widgets.subscriptions.cancel"))
            .wide()
            .on_click(on_hub(cx, |hub, window, cx| hub.close_subscription(window, cx)))
            .into_any_element(),
    );
    actions.push(
        Button::primary("sub-save", t(cx, "widgets.subscriptions.save"))
            .wide()
            .disabled(!valid)
            .on_click(on_hub(cx, |hub, window, cx| hub.save_subscription(window, cx)))
            .into_any_element(),
    );
    let open = sub.open;
    Some(
        Dialog::new(
            "sub-dialog",
            open,
            title,
            on_hub(cx, |hub, window, cx| hub.close_subscription(window, cx)),
        )
        .width(360.0)
        .child(body)
        .actions(actions)
        .into_any_element(),
    )
}
