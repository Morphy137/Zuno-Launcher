//! Subscriptions: manual renewals sorted by the nearest one; + and a row open the subscription
//! dialog (in the hub, which can take text input).

use zuno_core::{
    hub::{SubscriptionView, renewal_label},
    widgets::WidgetSize,
};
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

struct SubMetrics {
    add_btn: f32,
    add_glyph: f32,
    header_h: f32,
    header_gap: f32,
    menu_clear: f32,
    header_px: Option<f32>,
    header_token: TextSize,
    icon: f32,
    icon_radius: f32,
    icon_text: f32,
    row_h: f32,
    row_pad_x: f32,
    row_pad_y: f32,
    row_gap: f32,
    row_text_token: TextSize,
    empty_px: Option<f32>,
    empty_token: TextSize,
    badge_px: Option<f32>,
    badge_token: TextSize,
    badge_pad_x: f32,
    badge_pad_y: f32,
}

impl SubMetrics {
    fn of(size: WidgetSize) -> Self {
        match size {
            WidgetSize::Small => Self {
                add_btn: 20.0,
                add_glyph: 12.0,
                header_h: 18.0,
                header_gap: 4.0,
                menu_clear: 24.0,
                header_px: None,
                header_token: TextSize::Small,
                icon: 14.0,
                icon_radius: 3.0,
                icon_text: 9.0,
                row_h: 24.0,
                row_pad_x: 5.0,
                row_pad_y: 3.0,
                row_gap: 6.0,
                row_text_token: TextSize::Small,
                empty_px: Some(10.0),
                empty_token: TextSize::Small,
                badge_px: Some(10.0),
                badge_token: TextSize::Small,
                badge_pad_x: 4.0,
                badge_pad_y: 1.0,
            },
            WidgetSize::Medium => Self {
                add_btn: 24.0,
                add_glyph: 14.0,
                header_h: 20.0,
                header_gap: 6.0,
                menu_clear: 28.0,
                header_px: None,
                header_token: TextSize::Caption,
                icon: 16.0,
                icon_radius: 4.0,
                icon_text: 10.0,
                row_h: 28.0,
                row_pad_x: 6.0,
                row_pad_y: 4.0,
                row_gap: 8.0,
                row_text_token: TextSize::Caption,
                empty_px: None,
                empty_token: TextSize::Small,
                badge_px: None,
                badge_token: TextSize::Small,
                badge_pad_x: 5.0,
                badge_pad_y: 1.0,
            },
            WidgetSize::Large => Self {
                add_btn: 28.0,
                add_glyph: 16.0,
                header_h: 26.0,
                header_gap: 8.0,
                menu_clear: 32.0,
                header_px: Some(15.0),
                header_token: TextSize::Body,
                icon: 22.0,
                icon_radius: 5.0,
                icon_text: 12.0,
                row_h: 36.0,
                row_pad_x: 8.0,
                row_pad_y: 7.0,
                row_gap: 10.0,
                row_text_token: TextSize::Body,
                empty_px: None,
                empty_token: TextSize::Control,
                badge_px: None,
                badge_token: TextSize::Control,
                badge_pad_x: 7.0,
                badge_pad_y: 2.0,
            },
        }
    }
}

pub fn body(
    entries: &[SubscriptionView],
    size: WidgetSize,
    actions: &Actions,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let m = SubMetrics::of(size);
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
        .size(s(m.add_btn))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme.radius_control())
        .bg(hsla(c.subtle_hover).opacity(i.hover))
        .child(Glyph::new("plus").size(m.add_glyph * (1.0 + 0.1 * i.hover)).color(hsla(c.glyph)))
        .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)));
    let header_size = m.header_px.map(&s).unwrap_or_else(|| theme.text_size(m.header_token));
    let header = div()
        .flex()
        .items_center()
        .gap(s(m.header_gap))
        .h(s(m.header_h))
        .pr(s(m.menu_clear))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(header_size)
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
        let empty_size = m.empty_px.map(&s).unwrap_or_else(|| theme.text_size(m.empty_token));
        let el = el
            .mx(s(-m.row_pad_x))
            .px(s(m.row_pad_x))
            .py(s(m.row_pad_y))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .text_size(empty_size)
            .text_color(hsla(c.text_secondary))
            .child(t(cx, "widgets.subscriptions.empty"));
        out.push(ui::measure(&id, el, window, cx).into_any_element());
        return out;
    }
    let badge_size = m.badge_px.map(&s).unwrap_or_else(|| theme.text_size(m.badge_token));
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
            Some(icon) => AppIcon::new(ItemKind::App, Some(icon.clone().into())).size(m.icon).into_any_element(),
            None => div()
                .flex_none()
                .size(s(m.icon))
                .flex()
                .items_center()
                .justify_center()
                .rounded(s(m.icon_radius))
                .bg(theme.gradient(&theme.tokens().gradients.accent))
                .text_size(s(m.icon_text))
                .font_weight(theme.semibold())
                .text_color(hsla(c.text_on_accent))
                .child(entry.name.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_default())
                .into_any_element(),
        };
        let soon = entry.days <= 3;
        let slide = ui::eased(&id, "slide", 2.0 * i.hover, window, cx);
        let el = el
            .h(s(m.row_h))
            .mx(s(-m.row_pad_x))
            .px(s(m.row_pad_x))
            .left(s(slide))
            .flex()
            .items_center()
            .gap(s(m.row_gap))
            .rounded(theme.radius_control())
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .text_size(theme.text_size(m.row_text_token))
            .child(lead)
            .child(ui::ellipsis(entry.name.clone()))
            .child(
                div()
                    .flex_none()
                    .px(s(m.badge_pad_x))
                    .py(s(m.badge_pad_y))
                    .rounded(theme.radius_control())
                    .text_size(badge_size)
                    .text_color(hsla(if soon { c.accent_glyph } else { c.text_secondary }))
                    .when(soon, |el| el.font_weight(theme.semibold()))
                    .child(renewal(entry.days, cx)),
            )
            .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)));
        out.push(ui::measure(&id, el, window, cx).into_any_element());
    }
    out
}
