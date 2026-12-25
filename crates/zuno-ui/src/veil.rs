//! The wash that answers the pointer over an element without a state of its own: it fades in and
//! out by itself, and costs nothing while the pointer is elsewhere.

use std::time::Instant;

use zuno_shell::gpui::{
    App, BorderStyle, Bounds, Corners, DispatchPhase, Element, ElementId, GlobalElementId, Hitbox, HitboxBehavior,
    Hsla, InspectorElementId, LayoutId, MouseExitEvent, MouseMoveEvent, Pixels, Position, Style, Window, px, quad,
    relative,
};

use crate::motion::{self, Transition, Tween};

/// Fills the element it is put in while the pointer is over it.
pub struct Veil {
    corners: Corners<Pixels>,
    wash: Hsla,
    line: Option<Hsla>,
}

impl Veil {
    pub fn new(corners: Corners<Pixels>, wash: Hsla, line: Option<Hsla>) -> Self {
        Self { corners, wash, line }
    }
}

impl Element for Veil {
    type RequestLayoutState = ();
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        Some("veil".into())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style { position: Position::Absolute, ..Style::default() };
        style.inset.top = px(0.0).into();
        style.inset.left = px(0.0).into();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) -> Hitbox {
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let hovered = hitbox.is_hovered(window);
        let transition = Transition::hover(cx);
        let now = Instant::now();
        let Some(id) = id else { return };
        let (shown, running) = window.with_element_state(id, |tween: Option<Tween>, _| {
            let mut tween = tween.unwrap_or_else(|| Tween::settled(0.0));
            tween.retarget(f32::from(u8::from(hovered)), transition, now);
            ((tween.value_at(now), tween.is_running(now)), tween)
        });
        if shown > 0.001 {
            let line = self.line.map_or(self.wash.opacity(0.0), |line| line.opacity(shown));
            let width = if self.line.is_some() { px(1.0) } else { px(0.0) };
            window.paint_quad(quad(
                bounds,
                self.corners,
                self.wash.opacity(shown),
                width,
                line,
                BorderStyle::default(),
            ));
        }
        if running {
            motion::frame(window, cx);
        }
        let view = window.current_view();
        let (moved, left) = (hitbox.clone(), hitbox.clone());
        window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && moved.is_hovered(window) != hovered {
                cx.notify(view);
            }
        });
        window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && left.is_hovered(window) != hovered {
                cx.notify(view);
            }
        });
    }
}
