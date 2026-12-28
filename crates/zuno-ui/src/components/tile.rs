//! Hub grid tiles (`Tile.svelte`, `SetTile.svelte`): an app, folder or script, or a set shown as
//! a Windows 11 Start folder (2×2 mini icons). Hover and keyboard focus raise the tile onto a
//! card and grow its icon; a click plays one press. The context menu opens on right click, the
//! Menu key or Shift+F10.

use std::{rc::Rc, time::Instant};

use zuno_core::tokens::{DurationToken, EasingToken, TileMetrics};
use zuno_shell::gpui::{
    self, AnyElement, App, Bounds, ElementId, Entity, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, point, prelude::FluentBuilder as _,
};

use super::{AppIcon, Glyph, ItemKind};
use crate::{
    actions::{Activate, CONTEXT, ShowContextMenu},
    i18n::t,
    motion::{Transition, animate, child_id, frame},
    style::{
        bounds_state, focus_handle, focus_ring, focus_visible, measured_anchor, pointer, press, press_bounce,
        press_clock, track_pointer,
    },
    theme::{TextSize, Theme, hsla},
};

/// Opens the context menu at a window position.
pub type ContextHandler = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;

/// Launch state badge on the icon.
#[derive(Clone, Debug, PartialEq)]
pub enum TileStatus {
    Busy(SharedString),
    Done(SharedString),
    Failed(SharedString),
}

impl TileStatus {
    fn label(&self) -> &SharedString {
        match self {
            Self::Busy(l) | Self::Done(l) | Self::Failed(l) => l,
        }
    }
}

/// What the tile shows inside its card.
enum Face {
    Item { kind: ItemKind, icon: Option<SharedString>, status: Option<TileStatus>, missing: bool },
    Set { preview: Vec<(ItemKind, Option<SharedString>)> },
}

#[derive(IntoElement)]
pub struct Tile {
    id: ElementId,
    name: SharedString,
    face: Face,
    metrics: Option<TileMetrics>,
    labels: Option<bool>,
    on_open: Option<super::Handler>,
    on_context: Option<ContextHandler>,
}

impl Tile {
    /// An app, folder or script tile; `icon` is the stem of its cached icon files.
    pub fn item(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        kind: ItemKind,
        icon: Option<SharedString>,
    ) -> Self {
        Self::new(id, name, Face::Item { kind, icon, status: None, missing: false })
    }

    /// A set folder previewing up to four items.
    pub fn set(
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        preview: Vec<(ItemKind, Option<SharedString>)>,
    ) -> Self {
        Self::new(id, name, Face::Set { preview: preview.into_iter().take(4).collect() })
    }

    fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, face: Face) -> Self {
        Self { id: id.into(), name: name.into(), face, metrics: None, labels: None, on_open: None, on_context: None }
    }

    /// Fixed metrics (and always labelled) instead of Personalization › Layout.
    pub fn metrics(mut self, metrics: TileMetrics) -> Self {
        self.metrics = Some(metrics);
        self.labels = Some(true);
        self
    }

    pub fn status(mut self, status: Option<TileStatus>) -> Self {
        if let Face::Item { status: s, .. } = &mut self.face {
            *s = status;
        }
        self
    }

    /// The target is gone: dimmed, with "Not found on this PC" in its name.
    pub fn missing(mut self, missing: bool) -> Self {
        if let Face::Item { missing: m, .. } = &mut self.face {
            *m = missing;
        }
        self
    }

    pub fn on_open(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(handler));
        self
    }

    pub fn on_context(mut self, handler: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static) -> Self {
        self.on_context = Some(Rc::new(handler));
        self
    }
}

const ITEM_LINE: f32 = 18.0;
const SET_LINE: f32 = 20.0;

fn label_gap(m: &TileMetrics) -> f32 {
    // The compact small tile has just 38 px below its icon for two lines and the gap.
    (m.height - m.icon - 2.0 * ITEM_LINE).clamp(0.0, 6.0)
}

fn tile_label(name: SharedString, is_set: bool, theme: &Theme) -> gpui::Div {
    let label = div().max_w_full().flex_none().text_center();
    if is_set {
        label.line_height(theme.px(SET_LINE)).truncate().child(name)
    } else {
        label.line_height(theme.px(ITEM_LINE)).line_clamp(2).child(name)
    }
}

impl RenderOnce for Tile {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id.clone();
        let pointer_state = pointer(&id, window, cx);
        let p = *pointer_state.read(cx);
        let focus = focus_handle(&id, window, cx);
        let ring = focus_visible(&focus, window);
        let raised = p.hovered || ring;
        let card = animate(child_id(&id, "card"), f32::from(u8::from(raised)), Transition::hover(cx), window, cx);
        let grow = animate(child_id(&id, "grow"), f32::from(u8::from(raised)), Transition::enter(cx), window, cx);
        let clock = press_clock(&id, window, cx);
        // It gives under the pointer, and bounces once it opens.
        let held = animate(child_id(&id, "held"), f32::from(u8::from(p.pressed)), Transition::hover(cx), window, cx);
        let pressed = press_bounce(&clock, window, cx) * (1.0 - 0.06 * held);
        let wave = matches!(self.face, Face::Item { .. }).then(|| wave(&clock, window, cx)).flatten();
        let bounds = bounds_state(&id, window, cx);
        let missing_text = t(cx, "item.missing");

        let theme = Theme::for_window(window, cx);
        let layout = theme.tokens().layout;
        let m = self.metrics.unwrap_or(layout.tile);
        let labelled = self.labels.unwrap_or(layout.labels);
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let radius = theme.radius_control();
        let scale = (1.0 + 0.1 * grow) * pressed;
        let is_set = matches!(self.face, Face::Set { .. });

        let (title, visual, dimmed) = match self.face {
            Face::Item { kind, icon, status, missing } => {
                let title = [
                    Some(self.name.clone()),
                    missing.then(|| missing_text.clone()),
                    status.as_ref().map(|s| s.label().clone()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" — ");
                (title, item_visual(theme, m.icon, scale, wave, kind, icon, status), missing)
            }
            Face::Set { preview } => (self.name.to_string(), set_visual(theme, &m, scale, preview), false),
        };

        let mut card_shadows = vec![theme.ring(c.card_stroke)];
        card_shadows.extend(theme.shadows(&theme.tokens().shadows.card));
        let mut tile = div()
            .id(id.clone())
            .relative()
            .w(s(m.width))
            .h(s(m.height))
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(s(label_gap(&m)))
            .px(s(4.0))
            .rounded(radius)
            .text_size(theme.text_size(TextSize::Body))
            .text_color(hsla(c.text_primary))
            .track_focus(&focus)
            .key_context(CONTEXT)
            .role(Role::Button)
            .aria_label(SharedString::from(title))
            .when(dimmed, |el| el.opacity(0.5))
            .when(card > 0.001, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .bg(theme.gradient(&theme.tokens().gradients.card))
                        .shadow(card_shadows)
                        .opacity(card),
                )
            })
            .child(visual)
            .when(labelled, |el| el.child(tile_label(self.name.clone(), is_set, theme)))
            .when(ring, |el| el.child(focus_ring(theme, radius, -1.0)));
        tile = track_pointer(tile, &pointer_state);
        if let Some(open) = self.on_open {
            let (open_key, clock_key, clock_click) = (open.clone(), clock.clone(), clock.clone());
            tile = tile
                .cursor_pointer()
                .on_click(move |_, window, cx| {
                    press(&clock_click, cx);
                    open(window, cx)
                })
                .on_action(move |_: &Activate, window, cx| {
                    press(&clock_key, cx);
                    open_key(window, cx)
                });
        }
        if let Some(context) = self.on_context {
            let (key, anchor) = (context.clone(), bounds.clone());
            tile = tile
                .on_mouse_down(MouseButton::Right, move |e, window, cx| context(e.position, window, cx))
                .on_action(move |_: &ShowContextMenu, window, cx| {
                    let at =
                        anchor.read(cx).map_or(point(gpui::px(0.), gpui::px(0.)), |b: Bounds<Pixels>| b.bottom_left());
                    key(at, window, cx)
                });
        }
        measured_anchor(&id, tile, &bounds, window)
    }
}

/// How far the ring that leaves the icon of something just opened has gone, while it goes.
fn wave(clock: &Entity<Option<Instant>>, window: &mut Window, cx: &mut App) -> Option<f32> {
    let out = Transition::token(cx, DurationToken::Slow, EasingToken::Enter);
    let elapsed = clock.read(cx).as_ref()?.elapsed();
    if elapsed >= out.duration {
        return None;
    }
    frame(window, cx);
    Some(out.progress(elapsed))
}

/// The icon in a fixed box, grown around its centre without moving the label.
fn item_visual(
    theme: &Theme,
    icon_size: f32,
    scale: f32,
    wave: Option<f32>,
    kind: ItemKind,
    icon: Option<SharedString>,
    status: Option<TileStatus>,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let grown = icon_size * scale;
    let offset = (icon_size - grown) / 2.0;
    let badge = status.map(|status| {
        let (bg, glyph) = match status {
            TileStatus::Done(_) => (hsla(c.success), Some("check")),
            TileStatus::Failed(_) => (hsla(c.danger), Some("close")),
            TileStatus::Busy(_) => (hsla(c.popup), None),
        };
        div()
            .absolute()
            .right(s(-6.0))
            .bottom(s(-4.0))
            .size(s(14.0))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(bg)
            .shadow(vec![theme.shadow(&zuno_core::tokens::Shadow {
                spread: 2.0,
                ..zuno_core::tokens::Shadow::new(0.0, 0.0, 0.0, c.popup)
            })])
            .when(glyph.is_none(), |el| el.border(s(2.0)).border_color(hsla(c.accent)))
            .when_some(glyph, |el, g| el.child(Glyph::new(g).size(10.0).color(hsla(c.text_on_accent))))
    });
    div()
        .relative()
        .flex_none()
        .size(s(icon_size))
        .children(wave.map(|t| {
            let reach = 0.42 * icon_size * t;
            let side = icon_size + 2.0 * reach;
            div()
                .absolute()
                .left(s(-reach))
                .top(s(-reach))
                .size(s(side))
                .rounded(s(side * 0.28))
                .border(s(2.0 * (1.0 - t) + 0.5))
                .border_color(hsla(c.accent).opacity(0.75 * (1.0 - t)))
        }))
        .child(div().absolute().left(s(offset)).top(s(offset)).child(AppIcon::new(kind, icon).size(grown)))
        .children(badge)
        .into_any_element()
}

/// The 2×2 folder; every length grows with `scale` so the minis grow with it.
fn set_visual(
    theme: &Theme,
    m: &TileMetrics,
    scale: f32,
    preview: Vec<(ItemKind, Option<SharedString>)>,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let sh = &theme.tokens().shadows;
    let s = |v: f32| theme.px(v * scale);
    let mut shadows = vec![theme.ring(c.stroke)];
    shadows.extend(theme.shadows(&sh.card));
    let offset = theme.px((m.folder - m.folder * scale) / 2.0);
    div()
        .relative()
        .flex_none()
        .size(theme.px(m.folder))
        .child(
            div()
                .absolute()
                .left(offset)
                .top(offset)
                .size(s(m.folder))
                .p(s(m.folder_pad))
                .flex()
                .flex_wrap()
                .content_start()
                .gap(s(3.0))
                .rounded(s(6.0))
                .bg(hsla(c.card))
                .shadow(shadows)
                .children(preview.into_iter().map(|(kind, icon)| AppIcon::new(kind, icon).size(m.mini * scale))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use zuno_core::{
        config::{Density, TileSize},
        theme::Theme as Palette,
        tokens::ResolvedTheme,
    };
    use zuno_shell::gpui::{TestAppContext, px, size};

    #[gpui::test]
    fn tile_labels_fit_their_cards(cx: &mut TestAppContext) {
        let theme = Theme::new(ResolvedTheme::of_palette(&Palette::resolve("frost")), &[]);
        let vcx = cx.add_empty_window();
        let folder = TileMetrics { width: 84., height: 78., icon: 30., folder: 0., mini: 0., folder_pad: 0., gap: 6. };
        let layouts = [TileSize::Small, TileSize::Medium, TileSize::Large].into_iter().flat_map(|tile| {
            [Density::Compact, Density::Comfortable].map(|density| TileMetrics::new(tile, true, density))
        });
        for m in layouts.chain([folder]) {
            for (name, set) in [
                ("Agents", true),
                ("Agents and engineering tools with a very long name", true),
                ("Antigravity", false),
                ("A very long application folder or script name with descenders", false),
                ("supercalifragilisticexpialidocious", false),
            ] {
                if set && m.folder == 0. {
                    continue;
                }
                let icon = if set { m.folder } else { m.icon };
                let measured = Rc::new(Cell::new(None));
                let capture = measured.clone();
                vcx.draw(point(px(0.), px(0.)), size(px(m.width), px(m.height)), |_, _| {
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .px(px(4.))
                        .gap(px(label_gap(&m)))
                        .child(div().flex_none().size(px(icon)))
                        .child(tile_label(name.into(), set, &theme).text_size(theme.text_size(TextSize::Body)))
                        .on_children_prepainted(move |children, _, _| capture.set(Some(children[1])))
                });
                let b = measured.get().unwrap();
                assert!(b.left() >= px(4.) && b.right() <= px(m.width - 4.), "{name}: {b:?}");
                assert!(b.bottom() <= px(m.height), "{name}: {b:?}");
                if set {
                    assert_eq!(b.size.height, px(SET_LINE));
                } else {
                    assert!((px(ITEM_LINE)..=px(2. * ITEM_LINE)).contains(&b.size.height), "{name}: {b:?}");
                }
            }
        }
    }
}
