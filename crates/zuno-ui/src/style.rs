//! Building blocks shared by the components: pointer state per element, keyed focus handles,
//! the keyboard focus ring and colour helpers.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use zuno_shell::gpui::{
    App, Bounds, Div, ElementId, Entity, FocusHandle, Global, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, WindowId, div,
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

/// Opacity of a control while it is pressed.
pub const PRESSED_OPACITY: f32 = 0.65;
/// Opacity of hovered artwork and links, which take no wash.
pub const HOVERED_OPACITY: f32 = 0.85;

/// The one hover and press look of everything that answers the pointer. It follows GPUI's own
/// hover and active state, so it costs nothing while the pointer is elsewhere.
pub trait Feedback: StatefulInteractiveElement + Styled + Sized {
    /// Wash on hover, dimmed wash while pressed, for elements without a fill of their own. The
    /// hand cursor is [`Self::pressable`]'s: use this one where a left click does nothing.
    fn reactive(self, theme: &Theme) -> Self {
        let c = &theme.tokens().colors;
        let (hover, pressed) = (hsla(c.subtle_hover), hsla(c.subtle_pressed));
        self.hover(move |s| s.bg(hover)).active(move |s| s.bg(pressed).opacity(PRESSED_OPACITY))
    }

    /// [`Self::reactive`] with the hand cursor.
    fn pressable(self, theme: &Theme) -> Self {
        self.reactive(theme).cursor_pointer()
    }

    /// Hover and press of artwork and links: they dim instead of taking a wash.
    fn dimming(self) -> Self {
        self.cursor_pointer().hover(|s| s.opacity(HOVERED_OPACITY)).active(|s| s.opacity(PRESSED_OPACITY))
    }

    /// The look for elements with a fill of their own (cards, tiles, pictures): a wash and a
    /// hairline lie over the content. `group` must be unique among siblings and ancestors; call it
    /// after the children so the veil is on top.
    fn veiled(self, group: impl Into<SharedString>, radius: Pixels, theme: &Theme) -> Self
    where
        Self: ParentElement,
    {
        let group: SharedString = group.into();
        let c = &theme.tokens().colors;
        let (wash, line) = (hsla(c.subtle_hover), hsla(c.stroke_strong));
        let veil = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .rounded(radius)
            .border_1()
            .border_color(line.opacity(0.0))
            .group_hover(group.clone(), move |s| s.bg(wash).border_color(line));
        self.group(group).active(|s| s.opacity(PRESSED_OPACITY)).child(veil)
    }
}

impl<T: StatefulInteractiveElement + Styled + Sized> Feedback for T {}

#[derive(Clone, Default)]
struct AnchorEntry {
    bounds: Option<Bounds<Pixels>>,
    focus: Option<FocusHandle>,
}

/// Window bounds and focus handles of elements keyed by `(WindowId, ElementId)`.
/// Recorded during render/prepaint so event handlers and spatial navigation can read them.
#[derive(Default)]
pub struct ElementAnchors {
    entries: HashMap<(WindowId, ElementId), AnchorEntry>,
}

impl Global for ElementAnchors {}

impl ElementAnchors {
    fn set_focus(&mut self, window_id: WindowId, id: ElementId, focus: FocusHandle) {
        self.entries.entry((window_id, id)).or_default().focus = Some(focus);
    }

    fn set_bounds(&mut self, window_id: WindowId, id: ElementId, bounds: Bounds<Pixels>) {
        self.entries.entry((window_id, id)).or_default().bounds = Some(bounds);
    }

    fn bounds(&self, window_id: WindowId, id: &ElementId) -> Option<Bounds<Pixels>> {
        self.entries.get(&(window_id, id.clone()))?.bounds
    }

    fn focus(&self, window_id: WindowId, id: &ElementId) -> Option<FocusHandle> {
        self.entries.get(&(window_id, id.clone()))?.focus.clone()
    }

    fn clear_window(&mut self, window_id: WindowId) {
        self.entries.retain(|(wid, _), _| *wid != window_id);
    }
}

/// A focus handle that lives as long as the element `id` is rendered.
pub fn focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    let handle =
        window.use_keyed_state(child_id(id, "focus"), cx, |_, cx| cx.focus_handle().tab_stop(true)).read(cx).clone();
    cx.default_global::<ElementAnchors>().set_focus(window.window_handle().window_id(), id.clone(), handle.clone());
    handle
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

/// Wraps `child` so its window bounds land in `state` and [`ElementAnchors`] every frame.
pub fn measured_anchor(
    id: &ElementId,
    child: impl IntoElement,
    state: &Entity<Option<Bounds<Pixels>>>,
    window: &Window,
) -> Div {
    let state = state.clone();
    let window_id = window.window_handle().window_id();
    let id = id.clone();
    div()
        .on_children_prepainted(move |bounds, _, cx| {
            if let Some(b) = bounds.first().copied() {
                state.update(cx, |s, _| *s = Some(b));
                cx.default_global::<ElementAnchors>().set_bounds(window_id, id.clone(), b);
            }
        })
        .child(child)
}

/// Window bounds of `id` in `window` from the last painted frame.
pub fn anchor_bounds(id: &ElementId, window: &Window, cx: &App) -> Option<Bounds<Pixels>> {
    cx.try_global::<ElementAnchors>()?.bounds(window.window_handle().window_id(), id)
}

/// Focus handle of `id` in `window` as of the last rendered frame.
pub fn anchor_focus(id: &ElementId, window: &Window, cx: &App) -> Option<FocusHandle> {
    cx.try_global::<ElementAnchors>()?.focus(window.window_handle().window_id(), id)
}

/// Drops all recorded anchors for `window_id`.
pub fn clear_anchors(window_id: WindowId, cx: &mut App) {
    cx.default_global::<ElementAnchors>().clear_window(window_id);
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

/// OpenType features of changing numbers (countdowns, costs, token counts, percentages, sizes):
/// tabular digits, so a value keeps its width while it ticks. Measure such text with the same
/// features ([`crate::theme::Theme::numeric_font`]).
pub fn tabular() -> zuno_shell::gpui::FontFeatures {
    static TNUM: std::sync::LazyLock<zuno_shell::gpui::FontFeatures> =
        std::sync::LazyLock::new(|| zuno_shell::gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])));
    TNUM.clone()
}

/// The shared numeric text style on any element: tabular digits.
pub trait Numeric: Styled + Sized {
    fn numeric(self) -> Self {
        self.font_features(tabular())
    }
}

impl<E: Styled> Numeric for E {}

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

    #[test]
    fn element_anchors_isolate_by_window_and_clear() {
        let w1 = WindowId::from(1u64);
        let w2 = WindowId::from(2u64);
        let id: ElementId = "tile-a".into();
        let b1 = Bounds::new(
            zuno_shell::gpui::point(zuno_shell::gpui::px(10.0), zuno_shell::gpui::px(20.0)),
            zuno_shell::gpui::size(zuno_shell::gpui::px(100.0), zuno_shell::gpui::px(80.0)),
        );
        let b2 = Bounds::new(
            zuno_shell::gpui::point(zuno_shell::gpui::px(30.0), zuno_shell::gpui::px(40.0)),
            zuno_shell::gpui::size(zuno_shell::gpui::px(120.0), zuno_shell::gpui::px(90.0)),
        );

        let mut anchors = ElementAnchors::default();
        anchors.set_bounds(w1, id.clone(), b1);
        anchors.set_bounds(w2, id.clone(), b2);
        assert_eq!(anchors.bounds(w1, &id), Some(b1));
        assert_eq!(anchors.bounds(w2, &id), Some(b2));
        assert_eq!(anchors.bounds(w1, &"missing".into()), None);

        anchors.clear_window(w1);
        assert_eq!(anchors.bounds(w1, &id), None);
        assert_eq!(anchors.bounds(w2, &id), Some(b2));
    }
}
