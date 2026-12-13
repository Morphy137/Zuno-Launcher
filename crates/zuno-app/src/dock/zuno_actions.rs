//! The Zuno actions well and its hover preview with every key. The well's keys are dock controls
//! (the dock hit-tests them); the preview is a small card under the well whose keys take their own
//! clicks. One-shot timers on the notch open and close it; nothing runs otherwise.

use zuno_core::{
    config::Config,
    dock::view::DockView,
    widgets::zuno_actions::{Command, Key, View},
};
use zuno_shell::gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, point, px, size,
};
use zuno_ui::{Theme, i18n::t, motion::animate, theme::hsla};

use super::{Control, Dock, Mode, flyout::Kind, layout};
use crate::{state::Store, widgets::kinds::zuno_actions as kind};

/// Notch timer of the preview (open dwell and leave grace).
pub const TIMER_PREVIEW: usize = 20;
const OPEN_DELAY_MS: u32 = 120;
const CLOSE_DELAY_MS: u32 = 300;
/// Preview width, page px.
const WIDTH: f32 = 300.0;
/// Between the dock and the preview.
const GAP: f32 = 10.0;

#[derive(Default)]
pub struct Preview {
    open: bool,
    /// What the pending timer will do.
    pending: Option<bool>,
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

/// The dock needs the room below it for the preview.
pub fn needs_room(config: &Config) -> bool {
    config.zuno_actions().is_some()
}

fn well_key(view: &DockView, i: usize) -> Option<&Key> {
    view.actions.as_ref()?.settings.well().nth(i)
}

/// The dock switched sets: the widget elsewhere shows the new one.
pub fn section_changed(cx: &mut App) {
    if Store::of(cx).config.zuno_actions().is_some() {
        kind::send(Command::Refresh, cx);
    }
}

impl Dock {
    pub(super) fn actions_click(&self, i: usize, cx: &mut App) {
        if let Some(key) = well_key(&self.view, i).filter(|k| k.action.available()) {
            kind::send(Command::Run(key.id.clone()), cx);
        }
    }

    pub(super) fn actions_right_click(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(Control::Action(i)) = self.hit(at)
            && let Some(id) = well_key(&self.view, i).map(|k| k.id.clone())
        {
            self.actions_close(cx);
            kind::send(Command::Edit(Some(id)), cx);
        }
    }

    /// Follows the pointer: opens on a well key, stays while it is on the well or the preview.
    pub(super) fn actions_pointer(&mut self, hit: Option<Control>, at: Point<Pixels>, cx: &mut Context<Self>) {
        let inside = matches!(hit, Some(Control::Action(_)))
            || (self.actions.open && self.actions.bounds.is_some_and(|b| b.contains(&at)));
        if inside {
            if self.actions.open {
                self.cancel_preview_timer();
            } else if self.actions.pending != Some(true) {
                // A preview is already open: this one takes over without the intent delay.
                let delay = if self.flyouts.visible() { 1 } else { OPEN_DELAY_MS };
                self.arm_preview_timer(true, delay);
            }
        } else {
            self.actions_leave(cx);
        }
    }

    /// The pointer left the well and the preview.
    pub(super) fn actions_leave(&mut self, _cx: &mut Context<Self>) {
        if !self.actions.open {
            self.cancel_preview_timer();
        } else if self.actions.pending != Some(false) {
            self.arm_preview_timer(false, CLOSE_DELAY_MS);
        }
    }

    fn arm_preview_timer(&mut self, open: bool, ms: u32) {
        self.actions.pending = Some(open);
        self.notch.set_timer(TIMER_PREVIEW, ms);
    }

    fn cancel_preview_timer(&mut self) {
        if self.actions.pending.take().is_some() {
            self.notch.kill_timer(TIMER_PREVIEW);
        }
    }

    pub(super) fn actions_timer(&mut self, cx: &mut Context<Self>) {
        self.notch.kill_timer(TIMER_PREVIEW);
        match self.actions.pending.take() {
            Some(true) if self.mode == Mode::Expanded => {
                self.hide_tooltip(cx);
                self.actions.open = true;
            }
            Some(_) => self.actions.open = false,
            None => return,
        }
        cx.notify();
    }

    pub(super) fn actions_open(&self) -> bool {
        self.actions.open
    }

    pub(super) fn actions_close(&mut self, cx: &mut Context<Self>) {
        self.cancel_preview_timer();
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
        for (i, key) in view.settings.well().enumerate() {
            let control = Control::Action(i);
            let left = layout::actions_icon_x(i);
            let on = key.is_on(&view.state, dark) && view.settings.highlight;
            let available = key.action.available();
            let hot = available && self.hot(control);
            let grow = animate(
                ("actions-scale", i),
                if hot { 1.12 } else { 1.0 },
                zuno_ui::motion::Transition::enter(cx),
                window,
                cx,
            );
            let icon = layout::ACTION_ICON * grow;
            let ink = if on { hsla(c.accent) } else { hsla(c.text_secondary) };
            el = el.child(
                div()
                    .id(("actions-key", i))
                    .role(Role::Button)
                    .aria_label(kind::action_name(&key.action, cx))
                    .absolute()
                    .left(px((left + layout::ACTION_ICON / 2.0 - icon / 2.0) * z))
                    .top(px((layout::WELL_H - icon) / 2.0 * z))
                    .opacity(if available { 1.0 } else { 0.45 })
                    .child(kind::glyph(key.glyph(), icon, ink, theme)),
            );
            let reach = layout::ACTION_GAP / 2.0;
            hits.push((
                control,
                Bounds::new(
                    point(px(x + (left - reach) * z), px(well_y)),
                    size(px((layout::ACTION_ICON + 2.0 * reach) * z), px(layout::WELL_H * z)),
                ),
            ));
        }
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
        cx: &mut App,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        let view: View = self.view.actions.clone()?;
        let id: zuno_shell::gpui::ElementId = "actions-preview".into();
        if !self.flyouts.shows(Kind::Actions) || self.mode != Mode::Expanded {
            self.actions.bounds = None;
            return None;
        }
        let z = theme.tokens().ui_scale;
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let width = WIDTH * z;
        let max = (self.window_width(window) - width - 8.0).max(8.0);
        let left = layout::snap((anchor - width / 2.0).clamp(8.0, max), window.scale_factor());
        let status = view.settings.status.then(|| kind::status(&view.state, Some(false), cx));
        let keys = kind::grid("dock-key", &view, kind::Metrics::PREVIEW, &kind::press(), theme, window, cx);
        let height = self
            .actions
            .height
            .get_or_insert_with(|| zuno_ui::style::bounds_state(&"actions-preview-size".into(), window, cx))
            .clone();
        let measured = height.read(cx).map_or(170.0 * z, |b| f32::from(b.size.height));
        let mut shadows = vec![theme.ring(c.stroke_strong)];
        shadows.push(theme.shadow(&zuno_core::tokens::Shadow::inset(0.0, 1.0, 0.0, c.highlight)));
        shadows.extend(theme.popup_shadows(10.0, 28.0, c.shadow_popup));
        let card = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(s(14.0))
            .p(s(14.0))
            .rounded(s(10.0))
            .bg(theme.gradient(&theme.tokens().gradients.popup))
            .shadow(shadows)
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
            .absolute()
            .left(px(left))
            .top(px(top + GAP * z))
            .w(px(width))
            .child(zuno_ui::style::measured(card, &height).w_full())
            .into_any_element();
        let bounds = Bounds::new(point(px(left), px(top)), size(px(width), px(measured + GAP * z)));
        self.actions.bounds = Some(bounds);
        Some((element, bounds))
    }
}
