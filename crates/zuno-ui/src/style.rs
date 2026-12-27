//! Building blocks shared by the components: pointer state per element, keyed focus handles,
//! the keyboard focus ring and colour helpers.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use zuno_shell::gpui::{
    AbsoluteLength, App, Bounds, BoxShadow, ContentMask, Corners, Div, ElementId, Entity, FocusHandle, Global, Hsla,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement, Pixels, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window, WindowId, canvas, div, point, px, size,
};

use zuno_core::tokens::{DurationToken, EasingToken};

use crate::{
    marker::Marker,
    motion::{Transition, child_id, lerp},
    theme::{Theme, hsla},
    veil::Veil,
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

/// A drop shadow that is left out under the box it belongs to, whose surface can be seen through.
/// It fills its parent, which has that box's bounds and must not clip.
pub fn hollow_shadow(shadow: BoxShadow, radius: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let scale = window.scale_factor();
            for outside in around(bounds, radius, scale) {
                window.with_content_mask(Some(ContentMask { bounds: outside }), |window| {
                    window.paint_drop_shadows(bounds, Corners::all(radius), std::slice::from_ref(&shadow));
                });
            }
        },
    )
    .absolute()
    .size_full()
}

/// What surrounds a rounded box, as rectangles: the four sides, then its corners row by row.
fn around(bounds: Bounds<Pixels>, radius: Pixels, scale: f32) -> Vec<Bounds<Pixels>> {
    let far = px(400.0);
    let (left, top, right, bottom) = (bounds.left(), bounds.top(), bounds.right(), bounds.bottom());
    let mut parts = vec![
        Bounds::from_corners(point(left - far, top - far), point(right + far, top)),
        Bounds::from_corners(point(left - far, bottom), point(right + far, bottom + far)),
        Bounds::from_corners(point(left - far, top), point(left, bottom)),
        Bounds::from_corners(point(right, top), point(right + far, bottom)),
    ];
    let (r, row) = (f32::from(radius), 1.0 / scale);
    for i in 0..(r * scale).ceil() as usize {
        let y = i as f32 * row;
        let up = (r - y - row / 2.0).max(0.0);
        let gap = px(((r - (r * r - up * up).max(0.0).sqrt()) * scale).round() / scale);
        if gap <= px(0.0) {
            break;
        }
        for edge in [top + px(y), bottom - px(y + row)] {
            parts.push(Bounds::new(point(left, edge), size(gap, px(row))));
            parts.push(Bounds::new(point(right - gap, edge), size(gap, px(row))));
        }
    }
    parts
}

/// Opacity of a control while it is pressed.
pub const PRESSED_OPACITY: f32 = 0.65;
/// Opacity of hovered artwork and links, which take no wash.
pub const HOVERED_OPACITY: f32 = 0.85;

/// The one hover and press look of everything that answers the pointer: the wash fades, the press
/// shows at once. It costs nothing while the pointer is elsewhere.
pub trait Feedback: StatefulInteractiveElement + Styled + Sized {
    /// Wash on hover, dimmed wash while pressed, for elements without a fill of their own. The
    /// hand cursor is [`Self::pressable`]'s: use this one where a left click does nothing.
    fn reactive(mut self, theme: &Theme) -> Self
    where
        Self: ParentElement,
    {
        let c = &theme.tokens().colors;
        let (hover, pressed) = (hsla(c.subtle_hover), hsla(c.subtle_pressed));
        // The wash has the corners the element has so far: round it before.
        let set = self.style().corner_radii.clone();
        let corner = |at: Option<AbsoluteLength>| at.map_or(px(0.0), |at| at.to_pixels(px(16.0)));
        let corners = Corners {
            top_left: corner(set.top_left),
            top_right: corner(set.top_right),
            bottom_right: corner(set.bottom_right),
            bottom_left: corner(set.bottom_left),
        };
        self.active(move |s| s.bg(pressed).opacity(PRESSED_OPACITY)).child(Veil::new(corners, hover, None))
    }

    /// [`Self::reactive`] with the hand cursor.
    fn pressable(self, theme: &Theme) -> Self
    where
        Self: ParentElement,
    {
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
        let c = &theme.tokens().colors;
        let veil = Veil::new(Corners::all(radius), hsla(c.subtle_hover), Some(hsla(c.stroke_strong)));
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

/// The 2 px accent outline of a focused control, `offset` px outside it (negative: inside). It
/// glides there from the control that had the focus.
pub fn focus_ring(theme: &Theme, radius: Pixels, offset: f32) -> impl IntoElement {
    // Like CSS `outline-offset`: the 2 px line starts `offset` px out, leaving a gap before it.
    let o = theme.px(offset + 2.0);
    let ring =
        div().size_full().rounded(radius + o).border(theme.px(2.0)).border_color(hsla(theme.tokens().colors.accent));
    let transition = Transition::of(&theme.tokens().motion, DurationToken::Fast, EasingToken::Enter);
    div().absolute().top(-o).left(-o).right(-o).bottom(-o).child(Marker::focus(transition, ring))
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

/// `a` → `b` by `t`, in premultiplied RGBA space (matching CSS `color-mix` and colour transitions).
pub fn mix(a: Hsla, b: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    let (a, b) = (a.to_rgb(), b.to_rgb());
    let alpha = lerp(a.a, b.a, t);
    if alpha <= 1e-6 {
        return zuno_shell::gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }.into();
    }
    zuno_shell::gpui::Rgba {
        r: (lerp(a.r * a.a, b.r * b.a, t) / alpha).clamp(0.0, 1.0),
        g: (lerp(a.g * a.a, b.g * b.a, t) / alpha).clamp(0.0, 1.0),
        b: (lerp(a.b * a.a, b.b * b.a, t) / alpha).clamp(0.0, 1.0),
        a: alpha,
    }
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
    let theme = Theme::for_window(window, cx);
    let normal =
        Transition::token(cx, zuno_core::tokens::DurationToken::Normal, zuno_core::tokens::EasingToken::Enter).duration;
    let Some(start) = *clock.read(cx) else { return 1.0 };
    let scale = press_scale(start.elapsed(), normal, theme);
    if start.elapsed() < normal {
        crate::motion::frame(window, cx);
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

    #[gpui::test]
    fn transparent_popup_probe_measures_both_content_and_slot(cx: &mut gpui::TestAppContext) {
        use gpui::{AppContext as _, point, px, size};
        let vcx = cx.add_empty_window();
        let content = vcx.update(|_, cx| cx.new(|_| None));
        for height in [185., 269., 120.] {
            let slot = vcx.update(|_, cx| cx.new(|_| None));
            vcx.draw(point(px(0.), px(0.)), size(px(800.), px(400.)), |_, _| {
                let popup = div().w(px(394.)).h(px(height));
                div()
                    .size_full()
                    .flex()
                    .justify_center()
                    .items_start()
                    .pt(px(32.))
                    .child(measured(measured(popup, &content), &slot).opacity(0.0))
            });
            vcx.update(|_, cx| {
                let expected = Bounds::new(point(px(203.), px(32.)), size(px(394.), px(height)));
                assert_eq!(*content.read(cx), Some(expected));
                assert_eq!(*slot.read(cx), Some(expected));
            });
        }
    }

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
        assert_eq!(mix(black, white, -0.5).to_rgb().r, 0.0);
        assert_eq!(mix(black, white, 1.5).to_rgb().r, 1.0);
    }

    #[test]
    fn mix_premultiplied_avoids_brightness_spike_between_translucent_tint_and_dark() {
        let tint: Hsla = zuno_shell::gpui::Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }.into();
        let dark: Hsla =
            zuno_shell::gpui::Rgba { r: 0x2A as f32 / 255.0, g: 0x2A as f32 / 255.0, b: 0x2F as f32 / 255.0, a: 1.0 }
                .into();

        // Premultiplied RGB (the energy contributed over any dark surface) must move
        // monotonically from tint (0.05) to dark (~0.165), never spiking mid-transition.
        let mut prev_premul = tint.to_rgb().r * tint.to_rgb().a;
        let mut prev_alpha = tint.to_rgb().a;
        for t in [0.25, 0.5, 0.75, 1.0] {
            let c = mix(tint, dark, t).to_rgb();
            let premul_r = c.r * c.a;
            let premul_g = c.g * c.a;
            let premul_b = c.b * c.a;
            assert!(c.a > prev_alpha, "alpha must rise monotonically at t={t}: {} <= {prev_alpha}", c.a);
            assert!(premul_r >= prev_premul - 1e-4, "premul_r dropped at t={t}: {premul_r} < {prev_premul}");
            assert!(premul_r <= dark.to_rgb().r + 1e-4, "brightness spiked at t={t}: {premul_r}");
            assert!(premul_g <= dark.to_rgb().g + 1e-4, "brightness spiked at t={t}: {premul_g}");
            assert!(premul_b <= dark.to_rgb().b + 1e-4, "brightness spiked at t={t}: {premul_b}");
            prev_premul = premul_r;
            prev_alpha = c.a;
        }
    }

    #[test]
    fn mix_transparent_to_color_preserves_rgb() {
        let target: Hsla = zuno_shell::gpui::Rgba { r: 0.4, g: 0.6, b: 0.9, a: 0.8 }.into();
        let clear = target.opacity(0.0);
        assert_eq!(mix(clear, target, 0.0).to_rgb().a, 0.0);
        for t in [0.25, 0.5, 0.75] {
            let c = mix(clear, target, t).to_rgb();
            assert!((c.r - 0.4).abs() < 1e-3, "r drifted at t={t}: {}", c.r);
            assert!((c.g - 0.6).abs() < 1e-3, "g drifted at t={t}: {}", c.g);
            assert!((c.b - 0.9).abs() < 1e-3, "b drifted at t={t}: {}", c.b);
            assert!((c.a - 0.8 * t).abs() < 1e-3, "a wrong at t={t}: {}", c.a);
        }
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
