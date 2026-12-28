//! What marks one item of a group (the chosen page, the lit entry of a menu, the focused control):
//! instead of going out in one place and on in another, it glides there and takes its new size.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use zuno_shell::gpui::{
    self, AnyElement, App, AvailableSpace, Bounds, Element, ElementId, Entity, FocusHandle, Global, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Position, RenderOnce, Style, Window, WindowId, point, px,
    relative, size,
};

use crate::motion::{self, Transition, Tween};

/// Where a marker is on its way to, in window px.
pub struct Track<K> {
    item: Option<K>,
    /// Left, top, width and height.
    sides: [Tween; 4],
}

impl<K> Default for Track<K> {
    fn default() -> Self {
        Self { item: None, sides: [Tween::settled(0.0); 4] }
    }
}

fn sides(b: Bounds<Pixels>) -> [f32; 4] {
    [b.origin.x, b.origin.y, b.size.width, b.size.height].map(f32::from)
}

impl<K: PartialEq> Track<K> {
    /// The place to draw at now for `item`, whose own place is `to`, and whether it still moves.
    /// Only another item makes it glide; an item that is moved (a scroll, a new layout) takes its
    /// marker with it.
    fn step(
        &mut self,
        item: K,
        to: Bounds<Pixels>,
        glide: bool,
        transition: Transition,
        now: Instant,
    ) -> (Bounds<Pixels>, bool) {
        let to = sides(to);
        let same = self.item.as_ref() == Some(&item);
        let known = self.item.replace(item).is_some();
        if same {
            for (side, to) in self.sides.iter_mut().zip(to) {
                side.shift(to);
            }
        } else if known && glide {
            for (side, to) in self.sides.iter_mut().zip(to) {
                side.retarget(to, transition, now);
            }
        } else {
            self.sides = to.map(Tween::settled);
        }
        let [x, y, w, h] = self.sides.map(|side| px(side.value_at(now)));
        let running = self.sides.iter().any(|side| side.is_running(now));
        (Bounds::new(point(x, y), size(w.max(px(0.0)), h.max(px(0.0)))), running)
    }
}

/// How far the focus ring glides; it appears at a control that is farther away.
const RING_REACH: f32 = 420.0;

/// The focus ring of each window.
#[derive(Default)]
struct Rings(HashMap<WindowId, Track<FocusHandle>>);

impl Global for Rings {}

enum Follow {
    Item { track: Entity<Track<u64>>, item: u64, glide: bool },
    Focus,
}

/// `child` over the item it is put in, gliding from the item that had it.
pub struct Marker {
    follow: Follow,
    transition: Transition,
    child: AnyElement,
}

/// The marker of the group `id`, on `item` now. Put it in the item, or in a box as large as the
/// item before the others so it passes behind them; the box must not clip.
pub fn marker(
    id: impl Into<ElementId>,
    item: u64,
    child: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Marker {
    let track = window.use_keyed_state(id.into(), cx, |_, _| Track::default());
    Marker {
        follow: Follow::Item { track, item, glide: true },
        transition: Transition::enter(cx),
        child: child.into_any_element(),
    }
}

/// A [`marker`] for code that builds elements without a window at hand.
#[derive(IntoElement)]
pub struct Lit {
    id: ElementId,
    item: u64,
    child: AnyElement,
}

impl Lit {
    pub fn new(id: impl Into<ElementId>, item: usize, child: impl IntoElement) -> Self {
        Self { id: id.into(), item: item as u64, child: child.into_any_element() }
    }
}

impl RenderOnce for Lit {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        marker(self.id, self.item, self.child, window, cx)
    }
}

impl Marker {
    /// Appears at its item instead of gliding there.
    pub fn appear(mut self, appear: bool) -> Self {
        if let Follow::Item { glide, .. } = &mut self.follow {
            *glide = !appear;
        }
        self
    }

    /// The marker of whatever has the keyboard focus.
    pub(crate) fn focus(transition: Transition, child: impl IntoElement) -> Self {
        Self { follow: Follow::Focus, transition, child: child.into_any_element() }
    }
}

impl Element for Marker {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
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
        cx: &mut App,
    ) {
        let now = Instant::now();
        let transition = self.transition;
        let (at, running) = match &self.follow {
            Follow::Item { track, item, glide } => {
                track.update(cx, |track, _| track.step(*item, bounds, *glide, transition, now))
            }
            Follow::Focus => match window.focused(cx) {
                Some(focus) => {
                    let id = window.window_handle().window_id();
                    let track = cx.default_global::<Rings>().0.entry(id).or_default();
                    let from = track.sides.map(|side| side.value_at(now));
                    let to = sides(bounds);
                    let near = (from[0] - to[0]).hypot(from[1] - to[1]) <= RING_REACH;
                    track.step(focus, bounds, near, transition, now)
                }
                None => (bounds, false),
            },
        };
        self.child.prepaint_as_root(at.origin, at.size.map(AvailableSpace::Definite), window, cx);
        if running {
            motion::frame(window, cx);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// Entrance of the entries of a list one after the other.
#[derive(Clone, Copy, Debug)]
pub struct Cascade {
    elapsed: Duration,
    step: Duration,
    enter: Transition,
}

/// Entries that wait for the ones before them; the rest come with the last of these.
const CASCADE: usize = 6;

impl Cascade {
    fn new(elapsed: Duration, enter: Transition) -> Self {
        Self { elapsed, step: enter.duration / 8, enter }
    }

    /// How far entry `index` has come in: 0 out of sight, 1 at rest.
    pub fn at(&self, index: usize) -> f32 {
        let wait = self.step * index.min(CASCADE) as u32;
        if self.enter.duration.is_zero() {
            return 1.0;
        }
        self.elapsed.checked_sub(wait).map_or(0.0, |elapsed| self.enter.progress(elapsed))
    }

    fn running(&self) -> bool {
        self.elapsed < self.enter.duration + self.step * CASCADE as u32
    }
}

/// The entrance of the list `id` from the first frame that draws it, `enter` for each entry.
pub fn cascade(id: impl Into<ElementId>, enter: Transition, window: &mut Window, cx: &mut App) -> Cascade {
    cascade_reset(id, enter, false, window, cx)
}

/// Like [`cascade`], restarting the entrance clock when `reset` is true (e.g. a menu or dropdown
/// reopening while its keyed state is still alive).
pub fn cascade_reset(
    id: impl Into<ElementId>,
    enter: Transition,
    reset: bool,
    window: &mut Window,
    cx: &mut App,
) -> Cascade {
    let state = window.use_keyed_state(id.into(), cx, |_, _| Instant::now());
    let start = if reset {
        let now = Instant::now();
        state.update(cx, |s, _| *s = now);
        now
    } else {
        *state.read(cx)
    };
    let cascade = Cascade::new(start.elapsed(), enter);
    if !cascade.enter.duration.is_zero() && cascade.running() {
        motion::frame(window, cx);
    }
    cascade
}

#[cfg(test)]
mod tests {
    use zuno_core::tokens::CubicBezier;

    use super::*;

    const LINEAR: Transition = Transition { duration: Duration::from_millis(100), easing: CubicBezier::LINEAR };
    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn at(x: f32, y: f32, w: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(20.0)))
    }

    #[test]
    fn it_glides_to_another_item_and_moves_with_its_own() {
        let start = Instant::now();
        let mut track = Track::default();
        assert_eq!(track.step(1, at(0.0, 0.0, 40.0), true, LINEAR, start), (at(0.0, 0.0, 40.0), false));
        // Scrolled: the item takes it along.
        assert_eq!(track.step(1, at(0.0, 50.0, 40.0), true, LINEAR, start), (at(0.0, 50.0, 40.0), false));
        assert_eq!(track.step(2, at(100.0, 50.0, 80.0), true, LINEAR, start).0, at(0.0, 50.0, 40.0));
        let (half, running) = track.step(2, at(100.0, 50.0, 80.0), true, LINEAR, start + MS(50));
        assert!((f32::from(half.origin.x) - 50.0).abs() < 0.01 && (f32::from(half.size.width) - 60.0).abs() < 0.01);
        assert!(running);
        // Back half way there: from where it is.
        let back = track.step(1, at(0.0, 50.0, 40.0), true, LINEAR, start + MS(50)).0;
        assert_eq!(back, half);
        assert_eq!(track.step(1, at(0.0, 50.0, 40.0), true, LINEAR, start + MS(150)), (at(0.0, 50.0, 40.0), false));
        assert_eq!(track.step(3, at(9.0, 9.0, 9.0), false, LINEAR, start + MS(160)), (at(9.0, 9.0, 9.0), false));
    }

    #[test]
    fn entries_come_in_one_after_the_other_and_the_rest_together() {
        let cascade = |ms| Cascade::new(MS(ms), LINEAR);
        assert!(cascade(40).at(0) > cascade(40).at(1) && cascade(40).at(1) > cascade(40).at(3));
        assert_eq!(cascade(90).at(CASCADE), cascade(90).at(200));
        assert!(!cascade(200).running() && cascade(200).at(200) == 1.0);
        assert_eq!(Cascade::new(Duration::ZERO, Transition { duration: Duration::ZERO, ..LINEAR }).at(9), 1.0);
    }

    #[gpui::test]
    fn cascade_reset_restarts_entrance_clock(cx: &mut gpui::TestAppContext) {
        use std::{cell::Cell, rc::Rc};
        use zuno_shell::gpui::{AnyWindowHandle, Context, Render, VisualTestContext, div, px, size};

        struct View {
            reset: Rc<Cell<bool>>,
            last: Rc<Cell<Option<Cascade>>>,
        }
        impl Render for View {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let c = cascade_reset("menu-items", LINEAR, self.reset.replace(false), window, cx);
                self.last.set(Some(c));
                div()
            }
        }

        let reset = Rc::new(Cell::new(false));
        let last = Rc::new(Cell::new(None));
        let window = cx.add_window(|_, _| View { reset: reset.clone(), last: last.clone() });
        let handle: AnyWindowHandle = window.into();
        let mut vcx = VisualTestContext::from_window(handle, cx);
        vcx.simulate_resize(size(px(200.), px(100.)));
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        let first = last.get().unwrap();
        assert!(first.running());

        std::thread::sleep(MS(60));
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        let advanced = last.get().unwrap();
        assert!(advanced.elapsed >= MS(50), "expected elapsed >= 50ms, got {:?}", advanced.elapsed);

        reset.set(true);
        vcx.update(|window, cx| window.draw(cx).clear(cx));
        let restarted = last.get().unwrap();
        assert!(restarted.elapsed < MS(50), "expected reset elapsed < 50ms, got {:?}", restarted.elapsed);
        assert!(restarted.running());
    }

    #[test]
    fn track_snaps_on_first_render_and_resize() {
        let start = Instant::now();
        let mut track = Track::default();
        // First render snaps silently with zero motion.
        let (b, running) = track.step(1, at(12.0, 24.0, 80.0), true, LINEAR, start);
        assert_eq!(b, at(12.0, 24.0, 80.0));
        assert!(!running);
        // Resize (same item, new position and width) snaps silently with zero motion.
        let (b, running) = track.step(1, at(12.0, 24.0, 140.0), true, LINEAR, start + MS(16));
        assert_eq!(b, at(12.0, 24.0, 140.0));
        assert!(!running);
        // Switching items with motion off snaps immediately.
        let (b, running) = track.step(2, at(200.0, 24.0, 60.0), true, Transition::INSTANT, start + MS(32));
        assert_eq!(b, at(200.0, 24.0, 60.0));
        assert!(!running);
    }
}
