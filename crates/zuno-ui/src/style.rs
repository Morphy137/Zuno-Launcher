//! Building blocks shared by the components: pointer state per element, keyed focus handles,
//! the keyboard focus ring and colour helpers.

use std::time::{Duration, Instant};

use zuno_shell::gpui::{
    App, Bounds, Div, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement as _, Pixels, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div,
};

use crate::{
    motion::{Transition, child_id, lerp},
    theme::{Theme, hsla},
};

/// Pointer state of one element, kept across frames under its id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pointer {
    pub hovered: bool,
    pub pressed: bool,
}

/// The pointer state keyed by `id`.
pub fn pointer(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Pointer> {
    window.use_keyed_state(child_id(id, "pointer"), cx, |_, _| Pointer::default())
}

/// Tracks hover and press of `el` into `state` (the view redraws on every change).
pub fn track_pointer(el: Stateful<Div>, state: &Entity<Pointer>) -> Stateful<Div> {
    let (hover, down, up, up_out) = (state.clone(), state.clone(), state.clone(), state.clone());
    let set = |state: &Entity<Pointer>, cx: &mut App, f: &dyn Fn(&mut Pointer)| {
        state.update(cx, |p, cx| {
            let before = *p;
            f(p);
            if *p != before {
                cx.notify();
            }
        })
    };
    el.on_hover(move |hovered, _, cx| {
        let hovered = *hovered;
        set(&hover, cx, &|p| {
            p.hovered = hovered;
            p.pressed &= hovered;
        })
    })
    .on_mouse_down(MouseButton::Left, move |_, _, cx| set(&down, cx, &|p| p.pressed = true))
    .on_mouse_up(MouseButton::Left, move |_, _, cx| set(&up, cx, &|p| p.pressed = false))
    .on_mouse_up_out(MouseButton::Left, move |_, _, cx| set(&up_out, cx, &|p| p.pressed = false))
}

/// A focus handle that lives as long as the element `id` is rendered.
pub fn focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window.use_keyed_state(child_id(id, "focus"), cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone()
}

/// Focused through the keyboard: when the focus ring shows (CSS `:focus-visible`).
pub fn focus_visible(handle: &FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

/// The 2 px accent outline of a focused control, `offset` px outside it (negative: inside).
pub fn focus_ring(theme: &Theme, radius: Pixels, offset: f32) -> impl IntoElement {
    // Like CSS `outline-offset`: the 2 px line starts `offset` px out, leaving a gap before it.
    let o = theme.px(offset + 2.0);
    div()
        .absolute()
        .top(-o)
        .left(-o)
        .right(-o)
        .bottom(-o)
        .rounded(radius + o)
        .border(theme.px(2.0))
        .border_color(hsla(theme.tokens().colors.accent))
}

/// Window bounds of an element from the last frame, kept under `id` (anchors for overlays).
pub fn bounds_state(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Option<Bounds<Pixels>>> {
    window.use_keyed_state(child_id(id, "bounds"), cx, |_, _| None)
}

/// Wraps `child` so its window bounds land in `state` every frame (no redraw).
pub fn measured(child: impl IntoElement, state: &Entity<Option<Bounds<Pixels>>>) -> Div {
    let state = state.clone();
    div()
        .on_children_prepainted(move |bounds, _, cx| {
            if let Some(b) = bounds.first().copied() {
                state.update(cx, |s, _| *s = Some(b));
            }
        })
        .child(child)
}

/// Open/close progress of an overlay keyed by `id`: fades in fast on the enter curve and out
/// faster on the exit curve. `None` once it is closed and the exit has finished.
pub fn presence(id: &ElementId, open: bool, window: &mut Window, cx: &mut App) -> Option<f32> {
    let transition = if open { Transition::enter(cx) } else { Transition::exit(cx) };
    let t =
        crate::motion::animate_from(child_id(id, "presence"), 0.0, f32::from(u8::from(open)), transition, window, cx);
    (open || t > 0.001).then_some(t)
}

/// Whether the overlay `id` opened since the last frame (to move focus into it once).
pub fn just_opened(id: &ElementId, open: bool, window: &mut Window, cx: &mut App) -> bool {
    let was = window.use_keyed_state(child_id(id, "was-open"), cx, |_, _| false);
    let before = *was.read(cx);
    if before != open {
        was.update(cx, |w, _| *w = open);
    }
    open && !before
}

/// `a` → `b` by `t`, per RGBA channel (like a CSS colour transition).
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let (a, b) = (a.to_rgb(), b.to_rgb());
    zuno_shell::gpui::Rgba { r: lerp(a.r, b.r, t), g: lerp(a.g, b.g, t), b: lerp(a.b, b.b, t), a: lerp(a.a, b.a, t) }
        .into()
}

/// One soft press-and-settle (`pressBounce` in `motion.ts`): down to 92 % at 35 % of the
/// normal duration on the standard curve, back to rest on the enter curve, no overshoot.
pub fn press_scale(elapsed: Duration, normal: Duration, theme: &Theme) -> f32 {
    if normal.is_zero() || elapsed >= normal {
        return 1.0;
    }
    let t = elapsed.as_secs_f32() / normal.as_secs_f32();
    let m = &theme.tokens().motion;
    if t < 0.35 { lerp(1.0, 0.92, m.standard.ease(t / 0.35)) } else { lerp(0.92, 1.0, m.enter.ease((t - 0.35) / 0.65)) }
}

/// When the last press of `id` started; [`press_bounce`] turns it into a scale.
pub fn press_clock(id: &ElementId, window: &mut Window, cx: &mut App) -> Entity<Option<Instant>> {
    window.use_keyed_state(child_id(id, "press-clock"), cx, |_, _| None)
}

/// The current press scale of `clock`, requesting frames while it plays.
pub fn press_bounce(clock: &Entity<Option<Instant>>, window: &mut Window, cx: &mut App) -> f32 {
    let theme = Theme::of(cx);
    let normal =
        Transition::token(cx, zuno_core::tokens::DurationToken::Normal, zuno_core::tokens::EasingToken::Enter).duration;
    let Some(start) = *clock.read(cx) else { return 1.0 };
    let scale = press_scale(start.elapsed(), normal, theme);
    if start.elapsed() < normal {
        window.request_animation_frame();
    }
    scale
}

/// Restarts the press of `clock`.
pub fn press(clock: &Entity<Option<Instant>>, cx: &mut App) {
    clock.update(cx, |c, cx| {
        *c = Some(Instant::now());
        cx.notify();
    });
}

#[cfg(test)]
mod tests {
    use zuno_core::{config::Appearance, theme::Theme as Palette, tokens::ResolvedTheme};

    use super::*;

    #[test]
    fn press_dips_to_92_and_returns() {
        let theme = Theme::new(ResolvedTheme::resolve(&Palette::resolve("frost"), &Appearance::default(), true), &[]);
        let normal = Duration::from_millis(280);
        assert_eq!(press_scale(Duration::ZERO, normal, &theme), 1.0);
        let low = (0..280).map(|ms| press_scale(Duration::from_millis(ms), normal, &theme)).fold(1.0f32, f32::min);
        assert!((low - 0.92).abs() < 0.01, "{low}");
        assert_eq!(press_scale(normal, normal, &theme), 1.0);
        assert_eq!(press_scale(Duration::from_millis(50), Duration::ZERO, &theme), 1.0);
    }

    #[test]
    fn mix_interpolates_channels() {
        let black: Hsla = zuno_shell::gpui::black();
        let white: Hsla = zuno_shell::gpui::white();
        let mid = mix(black, white, 0.5).to_rgb();
        assert!((mid.r - 0.5).abs() < 1e-3 && (mid.a - 1.0).abs() < 1e-3);
        assert_eq!(mix(black, white, 0.0).to_rgb().r, 0.0);
    }
}
