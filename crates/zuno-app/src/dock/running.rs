//! The Running sets well: the set's emblem and name over its apps, the open ones lit.

use zuno_core::{hub::RunningSetView, tokens::sizes::WELL_PAD_X};
use zuno_shell::gpui::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, Window, div};
use zuno_ui::{Theme, theme::hsla};

use super::layout;
use crate::widgets::kinds::running_sets as kind;

const EMBLEM: f32 = 22.0;
const ICON: f32 = 12.0;
const ICON_GAP: f32 = 3.5;
/// Icons in the well's text column.
const ICONS: usize = 6;

pub(super) fn well(set: &RunningSetView, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let (apps, more) = kind::fitting(&set.apps, ICONS);
    let icons: Vec<AnyElement> = apps
        .into_iter()
        .map(|app| {
            let lit = kind::lit("dock", &set.set_id, app, window, cx);
            kind::icon(app, ICON, lit, theme)
        })
        .collect();
    let more = (more > 0).then(|| {
        div()
            .text_size(s(9.0))
            .line_height(s(ICON))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_secondary))
            .child(format!("+{more}"))
    });
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left(s(WELL_PAD_X))
        .flex()
        .items_center()
        .gap(s(layout::RUNNING_TEXT_X - WELL_PAD_X - EMBLEM))
        .child(kind::emblem(&set.set_id, EMBLEM, 1.0, theme, cx))
        .child(
            div()
                .w(s(layout::RUNNING_TEXT))
                .flex()
                .flex_col()
                .gap(s(2.0))
                .child(
                    div()
                        .truncate()
                        .text_size(s(11.0))
                        .line_height(s(13.0))
                        .font_weight(theme.semibold())
                        .child(set.name.clone()),
                )
                .child(div().h(s(ICON)).flex().items_center().gap(s(ICON_GAP)).children(icons).children(more)),
        )
        .into_any_element()
}
