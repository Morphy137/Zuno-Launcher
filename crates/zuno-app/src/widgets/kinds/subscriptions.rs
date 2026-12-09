//! Subscriptions: manual renewals sorted by the nearest one; + and a row open the subscription
//! dialog (in the hub, which can take text input).

use zuno_core::hub::{SubscriptionView, renewal_label};
use zuno_shell::gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    components::{AppIcon, Glyph, ItemKind},
    i18n::{plural, t, t_with},
    style::focus_ring,
    theme::{TextSize, hsla},
};

use super::super::{Actions, Spec};
use crate::hub::ui::{self, handler, interactive};

pub const SPEC: Spec = Spec { key: "subscriptions", label: "widgets.kind.subscriptions", glyph: "calendar" };

pub fn renewal(days: i64, cx: &App) -> SharedString {
    let (key, count) = renewal_label(days);
    plural(cx, key, count, &[])
}

pub fn body(entries: &[SubscriptionView], actions: &Actions, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let add_id: ElementId = "subs-add".into();
    let (el, i) = interactive(
        add_id.clone(),
        t(cx, "widgets.subscriptions.add"),
        {
            let edit = actions.edit_subscription.clone();
            Some(handler(move |window, cx| edit(None, window, cx)))
        },
        window,
        cx,
    );
    let add = el
        .flex_none()
        .size(s(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius_control())
        .bg(hsla(c.subtle_hover).opacity(i.hover * hsla(c.subtle_hover).a))
        .child(Glyph::new("plus").size(14.0 * (1.0 + 0.1 * i.hover)).color(hsla(c.glyph)))
        .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)));
    let header = div()
        .flex()
        .items_center()
        .gap(s(6.0))
        .h(s(20.0))
        .pr(s(28.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(theme.text_size(TextSize::Caption))
                .font_weight(theme.semibold())
                .child(t(cx, "widgets.subscriptions")),
        )
        .child(ui::measure(&add_id, add, window, cx));
    let mut out = vec![header.into_any_element()];
    if entries.is_empty() {
        let id: ElementId = "subs-empty".into();
        let (el, i) = interactive(
            id.clone(),
            t(cx, "widgets.subscriptions.empty"),
            {
                let edit = actions.edit_subscription.clone();
                Some(handler(move |window, cx| edit(None, window, cx)))
            },
            window,
            cx,
        );
        let el = el
            .mx(s(-6.0))
            .px(s(6.0))
            .py(s(4.0))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover * hsla(c.subtle_hover).a))
            .text_size(theme.text_size(TextSize::Small))
            .text_color(hsla(c.text_secondary))
            .child(t(cx, "widgets.subscriptions.empty"));
        out.push(ui::measure(&id, el, window, cx).into_any_element());
        return out;
    }
    for entry in entries {
        let id: ElementId = SharedString::from(format!("sub:{}", entry.id)).into();
        let editing = entry.clone();
        let (el, i) = interactive(
            id.clone(),
            t_with(cx, "widgets.subscriptions.edit", &[("name", &entry.name)]),
            {
                let edit = actions.edit_subscription.clone();
                Some(handler(move |window, cx| edit(Some(editing.clone()), window, cx)))
            },
            window,
            cx,
        );
        let lead: AnyElement = match &entry.icon {
            Some(icon) => AppIcon::new(ItemKind::App, Some(icon.clone().into())).size(16.0).into_any_element(),
            None => div()
                .flex_none()
                .size(s(16.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(s(4.0))
                .bg(theme.gradient(&theme.tokens().gradients.accent))
                .text_size(s(10.0))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_on_accent))
                .child(entry.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default())
                .into_any_element(),
        };
        let soon = entry.days <= 3;
        let slide = ui::eased(&id, "slide", 2.0 * i.hover, window, cx);
        let el = el
            .h(s(28.0))
            .mx(s(-6.0))
            .px(s(6.0))
            .left(s(slide))
            .flex()
            .items_center()
            .gap(s(8.0))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover * hsla(c.subtle_hover).a))
            .text_size(theme.text_size(TextSize::Caption))
            .child(lead)
            .child(ui::ellipsis(entry.name.clone()))
            .child(
                div()
                    .flex_none()
                    .text_size(theme.text_size(TextSize::Small))
                    .text_color(hsla(if soon { c.accent_glyph } else { c.text_secondary }))
                    .when(soon, |el| el.font_weight(theme.semibold()))
                    .child(renewal(entry.days, cx)),
            )
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)));
        out.push(ui::measure(&id, el, window, cx).into_any_element());
    }
    out
}
