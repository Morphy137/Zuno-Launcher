//! Running sets: one row per set with open windows; a click opens the set in the hub.

use zuno_core::hub::RunningSetView;
use zuno_shell::gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div,
    prelude::FluentBuilder as _,
};
use zuno_ui::{
    Theme,
    i18n::{plural, t, t_with},
    style::focus_ring,
    theme::{TextSize, hsla},
};

use super::super::{Actions, Spec};
use crate::hub::ui::{self, handler, interactive};

pub const SPEC: Spec = Spec { key: "runningSets", label: "widgets.kind.runningSets", glyph: "layers" };

pub fn dot(live: bool, size: f32, cx: &App) -> AnyElement {
    let theme = Theme::of(cx);
    let c = &theme.tokens().colors;
    div()
        .flex_none()
        .size(theme.px(size))
        .rounded_full()
        .bg(hsla(if live { c.success } else { c.text_tertiary }))
        .when(live, |el| el.shadow(theme.shadows(&theme.tokens().shadows.success)))
        .into_any_element()
}

pub fn body(sets: &[RunningSetView], actions: &Actions, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let head = |live: bool, name: SharedString, muted: bool, cx: &App| {
        div().flex().items_center().gap(s(8.0)).min_w_0().pr(s(24.0)).child(dot(live, 8.0, cx)).child(
            ui::ellipsis(name)
                .flex_none()
                .text_size(theme.text_size(TextSize::Caption))
                .font_weight(theme.semibold())
                .text_color(hsla(if muted { c.text_secondary } else { c.text_primary })),
        )
    };
    let detail = |text: SharedString| {
        ui::ellipsis(text).text_size(theme.text_size(TextSize::Small)).text_color(hsla(c.text_secondary))
    };
    if sets.is_empty() {
        return vec![
            div()
                .flex()
                .flex_col()
                .gap(s(6.0))
                .child(head(false, t(cx, "widgets.running.none"), true, cx))
                .child(detail(t(cx, "widgets.running.hint")))
                .into_any_element(),
        ];
    }
    sets.iter()
        .map(|set| {
            let id: ElementId = SharedString::from(format!("running:{}", set.set_id)).into();
            let set_id = set.set_id.clone();
            let name = t_with(cx, "widgets.running.name", &[("name", &set.name)]);
            let (el, i) = interactive(
                id.clone(),
                name.clone(),
                {
                    let open = actions.open_set.clone();
                    Some(handler(move |window, cx| open(set_id.clone(), window, cx)))
                },
                window,
                cx,
            );
            let mut text =
                t_with(cx, "widgets.running.detail", &[("open", &set.open), ("total", &set.total)]).to_string();
            if set.monitors > 1 {
                text.push_str(&format!(" · {}", plural(cx, "widgets.running.monitors", set.monitors as u64, &[])));
            }
            let slide = ui::eased(&id, "slide", 2.0 * i.hover, window, cx);
            let el = el
                .flex()
                .flex_col()
                .gap(s(6.0))
                .mx(s(-6.0))
                .px(s(6.0))
                .py(s(4.0))
                .left(s(slide))
                .rounded(theme.radius_control())
                .bg(hsla(c.subtle_hover).opacity(i.hover * hsla(c.subtle_hover).a))
                .child(head(true, name, false, cx))
                .child(detail(text.into()))
                .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)));
            ui::measure(&id, el, window, cx).into_any_element()
        })
        .collect()
}
