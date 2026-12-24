//! The Zuno actions well and its hover preview with every key. The well's keys are dock controls
//! (the dock hit-tests them); the preview is a small card under the well whose keys take their own
//! clicks. One-shot timers on the notch open and close it; nothing runs otherwise.

use std::rc::Rc;

use zuno_core::{
    config::PreviewMode,
    dock::view::DockView,
    tokens::sizes::WELL_HEIGHT,
    widgets::{
        WidgetKind,
        zuno_actions::{Command, Key, View},
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    Pixels, Point, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, point, px, size,
};
use zuno_ui::{Theme, i18n::t, motion::animate, theme::hsla};

use super::{
    Control, Dock,
    flyout::{self, Card, Kind},
    layout,
};
use crate::{state::Store, widgets::kinds::zuno_actions as kind};

/// Notch timer of the preview's leave grace.
pub const TIMER_PREVIEW: usize = 20;
const CLOSE_DELAY_MS: u32 = super::tokens::WIDE_LEAVE_GRACE_MS;
/// Preview width, page px.
const WIDTH: f32 = zuno_core::tokens::sizes::preview::REGULAR;

#[derive(Default)]
pub struct Preview {
    open: bool,
    /// Whether the leave-grace timer is currently armed.
    closing: bool,
    /// The drawn card with the gap above it, window px.
    bounds: Option<Bounds<Pixels>>,
    /// Height of the card as last laid out, window px.
    height: Option<zuno_shell::gpui::Entity<Option<Bounds<Pixels>>>>,
}

/// Keys in the well (`None`: no well).
pub fn count(view: &DockView) -> Option<usize> {
    let n = view.actions.as_ref()?.settings.well().count();
    (n > 0).then_some(n)
}

fn well_key(view: &DockView, i: usize) -> Option<&Key> {
    view.actions.as_ref()?.settings.well().nth(i)
}

/// The dock switched sets: the widget elsewhere shows the new one.
pub fn section_changed(cx: &mut App) {
    let config = &Store::of(cx).config;
    if config.widget_in_panel(WidgetKind::ZunoActions) || config.widget_on_desktop(WidgetKind::ZunoActions) {
        kind::send(Command::Refresh, cx);
    }
}

/// Pushes per-key hit rects followed by a full-well [`Control::Actions`] fallback so padding
/// around keys also resolves to the Zuno actions widget on right-click.
fn push_actions_hits(count: usize, x: f32, well_y: f32, w: f32, z: f32, hits: &mut Vec<(Control, Bounds<Pixels>)>) {
    let reach = layout::ACTION_GAP / 2.0;
    for i in 0..count {
        let left = layout::actions_icon_x(i);
        hits.push((
            Control::Action(i),
            Bounds::new(
                point(px(x + (left - reach) * z), px(well_y)),
                size(px((layout::ACTION_ICON + 2.0 * reach) * z), px(WELL_HEIGHT * z)),
            ),
        ));
    }
    hits.push((Control::Actions, Bounds::new(point(px(x), px(well_y)), size(px(w), px(WELL_HEIGHT * z)))));
}

impl Dock {
    pub(super) fn actions_click(&self, i: usize, cx: &mut App) {
        if let Some(key) = well_key(&self.view, i) {
            kind::send(Command::Run(key.id.clone()), cx);
        }
    }

    pub(super) fn action_key_id(&self, i: usize) -> Option<String> {
        well_key(&self.view, i).map(|k| k.id.clone())
    }

    /// Keeps an open preview alive while the pointer stays on the well or the preview card.
    pub(super) fn actions_pointer(&mut self, hit: Option<Control>, at: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.actions.open {
            return;
        }
        let inside = matches!(hit, Some(Control::Action(_) | Control::Actions))
            || self.actions.bounds.is_some_and(|b| b.contains(&at));
        if inside {
            self.actions_cancel_timer();
        } else {
            self.actions_leave(cx);
        }
    }

    pub(super) fn actions_open_now(&mut self, cx: &mut Context<Self>) {
        self.actions_cancel_timer();
        if !self.actions.open {
            self.actions.open = true;
            cx.notify();
        }
    }

    /// The pointer left the well and the preview.
    pub(super) fn actions_leave(&mut self, cx: &mut Context<Self>) {
        if self.actions.open && self.preview_mode(cx) != PreviewMode::Click && !self.actions.closing {
            self.actions.closing = true;
            self.notch.set_timer(TIMER_PREVIEW, CLOSE_DELAY_MS);
        }
    }

    pub(super) fn actions_cancel_timer(&mut self) {
        if std::mem::take(&mut self.actions.closing) {
            self.notch.kill_timer(TIMER_PREVIEW);
        }
    }

    pub(super) fn actions_timer(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_PREVIEW);
        if std::mem::take(&mut self.actions.closing) && self.preview_mode(cx) != PreviewMode::Click {
            self.actions_close(cx);
        }
    }

    pub(super) fn actions_open(&self) -> bool {
        self.actions.open
    }

    pub(super) fn actions_close(&mut self, cx: &mut Context<Self>) {
        self.actions_cancel_timer();
        if std::mem::take(&mut self.actions.open) {
            cx.notify();
        }
    }

    /// The well's bare icons, and their hit areas (window px).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn actions_well(
        &self,
        well: Div,
        carve: Div,
        x: f32,
        well_y: f32,
        w: f32,
        theme: &Theme,
        hits: &mut Vec<(Control, Bounds<Pixels>)>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let view = self.view.actions.as_ref()?;
        let z = theme.tokens().ui_scale;
        let c = &theme.tokens().colors;
        let dark = Theme::of(cx).is_dark();
        let mut el = well.id("actions").role(Role::Group).aria_label(t(cx, kind::SPEC.label));
        let mut count = 0;
        for (i, key) in view.settings.well().enumerate() {
            count += 1;
            let control = Control::Action(i);
            let left = layout::actions_icon_x(i);
            let on = key.is_on(&view.state, dark) && view.settings.highlight;
            let hot = self.hot(control);
            let grow = animate(
                ("actions-scale", i),
                if hot { 1.12 } else { 1.0 },
                zuno_ui::motion::Transition::enter(cx),
                window,
                cx,
            );
            let id = |name: &str| SharedString::from(format!("actions-{name}:{}", key.id));
            let lit = animate(id("on"), f32::from(u8::from(on)), zuno_ui::motion::Transition::spring(cx), window, cx);
            let held = animate(
                id("held"),
                f32::from(u8::from(self.active(control))),
                zuno_ui::motion::Transition::hover(cx),
                window,
                cx,
            );
            let pop = 1.0 + 0.8 * (lit * (1.0 - lit)).max(0.0);
            let icon = layout::ACTION_ICON * grow * pop * (1.0 - 0.14 * held);
            let lit = lit.clamp(0.0, 1.0);
            let ink = zuno_ui::style::mix(hsla(c.text_secondary), hsla(c.accent), lit);
            // A key that is on sits on a soft light of the accent.
            let plate = layout::ACTION_ICON + 8.0;
            if lit > 0.0 {
                el = el.child(
                    div()
                        .absolute()
                        .left(px((left + layout::ACTION_ICON / 2.0 - plate / 2.0) * z))
                        .top(px((WELL_HEIGHT - plate) / 2.0 * z))
                        .size(px(plate * z))
                        .rounded(px(theme.corners(7.0) * z))
                        .bg(hsla(c.accent).opacity(0.14))
                        .opacity(lit),
                );
            }
            el = el.child(
                div()
                    .id(("actions-key", i))
                    .role(Role::Button)
                    .aria_label(kind::action_name(&key.action, cx))
                    .absolute()
                    .left(px((left + layout::ACTION_ICON / 2.0 - icon / 2.0) * z))
                    .top(px((WELL_HEIGHT - icon) / 2.0 * z))
                    .child(kind::glyph(key.glyph(), icon, ink, theme)),
            );
        }
        push_actions_hits(count, x, well_y, w, z, hits);
        Some(el.child(carve).into_any_element())
    }

    /// The preview under the well: its element, the region it needs and whether it is moving.
    /// `anchor` is the well's centre and `top` the dock's lower edge, window px.
    pub(super) fn render_actions_preview(
        &mut self,
        anchor: f32,
        top: f32,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Card> {
        let view: View = self.view.actions.clone()?;
        let id: zuno_shell::gpui::ElementId = "actions-preview".into();
        if !self.flyouts.shows(Kind::Actions) {
            self.actions.bounds = None;
            return None;
        }
        let z = theme.tokens().ui_scale;
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let width = WIDTH * z;
        let at = flyout::slot(anchor, width, top, self.screen_width(window), z);
        let status = view.settings.status.then(|| kind::status(&view.state, Some(false), cx));
        let dock = cx.entity().downgrade();
        let on_menu: crate::widgets::TargetMenuAction = Rc::new(move |_, target, _, cx| {
            let _ = dock.update(cx, |dock, cx| dock.open_well_menu(WidgetKind::ZunoActions, target, anchor, cx));
        });
        let keys =
            kind::grid("dock-key", &view, kind::Metrics::PREVIEW, None, &kind::press(), &on_menu, theme, window, cx);
        let height = self
            .actions
            .height
            .get_or_insert_with(|| zuno_ui::style::bounds_state(&"actions-preview-size".into(), window, cx))
            .clone();
        let measured = height.read(cx).map_or(super::tokens::FALLBACK_ACTIONS_H * z, |b| f32::from(b.size.height));
        let card = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(s(14.0))
            .p(s(zuno_core::tokens::sizes::preview::PAD))
            .text_color(hsla(c.text_primary))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(s(6.0))
                    .child(
                        div()
                            .flex_none()
                            .text_size(s(12.0))
                            .font_weight(theme.semibold())
                            .child(t(cx, "widgets.zunoActions.title")),
                    )
                    .children(status.map(|line: SharedString| {
                        div().min_w_0().truncate().text_size(s(10.0)).text_color(hsla(c.text_tertiary)).child(line)
                    })),
            )
            .child(keys);
        let element = div()
            .id(id)
            .w(px(width))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_well_menu(WidgetKind::ZunoActions, None, anchor, cx);
                }),
            )
            .child(zuno_ui::style::measured(card, &height).w_full());
        let card = Bounds::new(at, size(px(width), px(measured)));
        self.actions.bounds = Some(Bounds::new(point(at.x, px(top)), size(px(width), card.bottom() - px(top))));
        Some(Card::new(element.into_any_element(), card, theme))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::menu::widget_of;

    fn hit_at(hits: &[(Control, Bounds<Pixels>)], x: f32, y: f32) -> Option<Control> {
        let p = point(px(x), px(y));
        hits.iter().find(|(_, b)| b.contains(&p)).map(|(c, _)| *c)
    }

    #[test]
    fn actions_well_hits_keys_and_falls_back_on_well_padding() {
        let w = 118.0;
        let mut hits = Vec::new();
        push_actions_hits(4, 200.0, 7.0, w, 1.0, &mut hits);
        // Key centers hit Control::Action(i).
        for i in 0..4 {
            let cx = 200.0 + layout::actions_icon_x(i) + layout::ACTION_ICON / 2.0;
            assert_eq!(hit_at(&hits, cx, 20.0), Some(Control::Action(i)));
            assert_eq!(hit_at(&hits, cx, 20.0).and_then(widget_of), Some(WidgetKind::ZunoActions));
        }
        // Left and right outer padding fall back to Control::Actions -> WidgetKind::ZunoActions.
        assert_eq!(hit_at(&hits, 201.0, 20.0), Some(Control::Actions));
        assert_eq!(hit_at(&hits, 200.0 + w - 1.0, 20.0), Some(Control::Actions));
        assert_eq!(hit_at(&hits, 201.0, 20.0).and_then(widget_of), Some(WidgetKind::ZunoActions));
        // Every pixel across the full well resolves to WidgetKind::ZunoActions.
        for dx in 0..w as usize {
            assert_eq!(hit_at(&hits, 200.0 + dx as f32 + 0.5, 20.0).and_then(widget_of), Some(WidgetKind::ZunoActions));
        }
    }
}
