//! Running sets: one row per set with open windows; a click opens the set in the hub.

use zuno_core::{hub::RunningSetView, widgets::WidgetSize};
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

struct RunningMetrics {
    dot: f32,
    head_gap: f32,
    row_gap: f32,
    pad_x: f32,
    pad_y: f32,
    menu_clear: f32,
    title_px: Option<f32>,
    title_token: TextSize,
    detail_px: Option<f32>,
    detail_token: TextSize,
}

impl RunningMetrics {
    fn of(size: WidgetSize) -> Self {
        match size {
            WidgetSize::Small => Self {
                dot: 6.0,
                head_gap: 6.0,
                row_gap: 4.0,
                pad_x: 5.0,
                pad_y: 3.0,
                menu_clear: 22.0,
                title_px: None,
                title_token: TextSize::Small,
                detail_px: Some(10.0),
                detail_token: TextSize::Small,
            },
            WidgetSize::Medium => Self {
                dot: 8.0,
                head_gap: 8.0,
                row_gap: 6.0,
                pad_x: 6.0,
                pad_y: 4.0,
                menu_clear: 24.0,
                title_px: None,
                title_token: TextSize::Caption,
                detail_px: None,
                detail_token: TextSize::Small,
            },
            WidgetSize::Large => Self {
                dot: 10.0,
                head_gap: 10.0,
                row_gap: 8.0,
                pad_x: 8.0,
                pad_y: 7.0,
                menu_clear: 28.0,
                title_px: Some(15.0),
                title_token: TextSize::Body,
                detail_px: None,
                detail_token: TextSize::Control,
            },
        }
    }
}

pub fn body(
    sets: &[RunningSetView],
    size: WidgetSize,
    actions: &Actions,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let m = RunningMetrics::of(size);
    let theme = Theme::of(cx).clone();
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let title_size = m.title_px.map(&s).unwrap_or_else(|| theme.text_size(m.title_token));
    let detail_size = m.detail_px.map(&s).unwrap_or_else(|| theme.text_size(m.detail_token));
    let head = |live: bool, name: SharedString, muted: bool, cx: &App| {
        div().flex().items_center().gap(s(m.head_gap)).min_w_0().pr(s(m.menu_clear)).child(dot(live, m.dot, cx)).child(
            ui::ellipsis(name).text_size(title_size).font_weight(theme.semibold()).text_color(hsla(if muted {
                c.text_secondary
            } else {
                c.text_primary
            })),
        )
    };
    let detail = |text: SharedString| ui::ellipsis(text).text_size(detail_size).text_color(hsla(c.text_secondary));
    if sets.is_empty() {
        return vec![
            div()
                .flex()
                .flex_col()
                .gap(s(m.row_gap))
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
                .gap(s(m.row_gap))
                .mx(s(-m.pad_x))
                .px(s(m.pad_x))
                .py(s(m.pad_y))
                .left(s(slide))
                .rounded(theme.radius_control())
                .bg(hsla(c.subtle_hover).opacity(i.hover))
                .child(head(true, name, false, cx))
                .child(detail(text.into()))
                .when(i.ring, |el| el.child(focus_ring(&theme, theme.radius_control(), 0.0)));
            ui::measure(&id, el, window, cx).into_any_element()
        })
        .collect()
}
