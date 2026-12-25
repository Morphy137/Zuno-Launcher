//! How the widgets panel moves: cards that come and go open and close their room so the ones below
//! follow, and the bottom edge of a card is dragged from one size to the next.

use std::time::Instant;

use zuno_core::{
    hub::WidgetView,
    widgets::{WidgetKind, WidgetSize},
};
use zuno_shell::gpui::Pixels;
use zuno_ui::motion::{Transition, Tween};

struct Slot {
    view: WidgetView,
    grow: Tween,
    leaving: bool,
}

/// A widget of the panel now.
#[derive(Clone)]
pub struct Placed {
    pub view: WidgetView,
    /// The share of its room it takes: 0 when gone, 1 at rest.
    pub grow: f32,
    /// No longer in the panel: it closes where it was and takes no input.
    pub leaving: bool,
}

/// The widgets of the panel, and the ones on their way out. The first list is at rest.
#[derive(Default)]
pub struct Shelf(Option<Vec<Slot>>);

impl Shelf {
    /// Follows the list to show; also tells whether anything still opens or closes.
    pub fn step(&mut self, views: Vec<WidgetView>, transition: Transition, now: Instant) -> (Vec<Placed>, bool) {
        let first = self.0.is_none();
        let mut old = self.0.take().unwrap_or_default();
        // Each one that left stays behind the widget it followed.
        let mut gone: Vec<(Option<WidgetKind>, Slot)> = Vec::new();
        for index in (0..old.len()).rev() {
            if !views.iter().any(|v| v.kind() == old[index].view.kind()) {
                let previous = index.checked_sub(1).map(|i| old[i].view.kind());
                gone.push((previous, old.remove(index)));
            }
        }
        let mut slots: Vec<Slot> = views
            .into_iter()
            .map(|view| match old.iter().position(|s| s.view.kind() == view.kind()) {
                Some(at) => Slot { view, ..old.swap_remove(at) },
                None => Slot { view, grow: Tween::settled(if first { 1.0 } else { 0.0 }), leaving: false },
            })
            .collect();
        for slot in &mut slots {
            slot.leaving = false;
            slot.grow.retarget(1.0, transition, now);
        }
        // Nearest the top first, so a run of them keeps its order.
        for (previous, mut slot) in gone.into_iter().rev() {
            slot.leaving = true;
            slot.grow.retarget(0.0, transition, now);
            if !slot.grow.is_running(now) {
                continue;
            }
            let at = previous.and_then(|k| slots.iter().position(|s| s.view.kind() == k)).map_or(0, |i| i + 1);
            slots.insert(at, slot);
        }
        let running = slots.iter().any(|s| s.grow.is_running(now));
        let placed = slots
            .iter()
            .map(|s| Placed { view: s.view.clone(), grow: s.grow.value_at(now), leaving: s.leaving })
            .collect();
        self.0 = Some(slots);
        (placed, running)
    }

    pub fn reset(&mut self) {
        self.0 = None;
    }
}

/// Travel past the middle of two sizes before the card takes the other one.
const HOLD: f32 = 10.0;
/// How far the edge follows a pointer that is between two sizes, and how soon it gives in.
const GIVE: f32 = 14.0;
const STIFF: f32 = 40.0;

/// The bottom edge of a card held by the pointer. Lengths are logical px.
#[derive(Clone, Copy, Debug)]
pub struct Resize {
    pub kind: WidgetKind,
    /// Where the pointer took it.
    start: Pixels,
    from: f32,
    pub size: WidgetSize,
    /// How far the pointer pulls the edge off the size.
    pub pull: f32,
}

impl Resize {
    pub fn new(kind: WidgetKind, size: WidgetSize, start: Pixels) -> Self {
        Self { kind, start, from: size.panel_height(), size, pull: 0.0 }
    }

    /// Follows the pointer to `y`; `unit` is the width of a logical px.
    pub fn moved(&mut self, y: Pixels, unit: Pixels) {
        let wanted = self.from + (y - self.start) / unit;
        let off = |size: WidgetSize| (wanted - size.panel_height()).abs();
        for size in WidgetSize::ALL {
            if off(size) + 2.0 * HOLD < off(self.size) {
                self.size = size;
            }
        }
        let past = wanted - self.size.panel_height();
        self.pull = past.signum() * GIVE * (1.0 - (-past.abs() / STIFF).exp());
    }
}

/// The next larger (`by` 1) or smaller (`by` -1) size, if there is one.
pub fn neighbour(size: WidgetSize, by: isize) -> Option<WidgetSize> {
    let at = WidgetSize::ALL.iter().position(|s| *s == size)?;
    WidgetSize::ALL.get(at.checked_add_signed(by)?).copied()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use zuno_core::tokens::CubicBezier;
    use zuno_shell::gpui::px;

    use super::*;

    const LINEAR: Transition = Transition { duration: Duration::from_millis(100), easing: CubicBezier::LINEAR };

    fn kinds(placed: &[Placed]) -> Vec<(WidgetKind, bool)> {
        placed.iter().map(|p| (p.view.kind(), p.leaving)).collect()
    }

    #[test]
    fn widgets_open_and_close_their_room_in_place() {
        use WidgetKind::{Media, OpenApps, RunningSets};
        let sets = || WidgetView::RunningSets { sets: Vec::new() };
        let start = Instant::now();
        let mut shelf = Shelf::default();
        let (rest, running) = shelf.step(vec![WidgetView::Media, sets(), WidgetView::OpenApps], LINEAR, start);
        assert!(!running && rest.iter().all(|p| p.grow == 1.0), "the first list is at rest");
        let without = || vec![WidgetView::Media, WidgetView::OpenApps];
        shelf.step(without(), LINEAR, start);
        let (half, running) = shelf.step(without(), LINEAR, start + Duration::from_millis(50));
        assert_eq!(kinds(&half), [(Media, false), (RunningSets, true), (OpenApps, false)]);
        assert!(running && (half[1].grow - 0.5).abs() < 1e-3);
        let (gone, running) = shelf.step(without(), LINEAR, start + Duration::from_millis(100));
        assert_eq!(kinds(&gone), [(Media, false), (OpenApps, false)]);
        assert!(!running);
        let (back, running) = shelf.step(vec![sets(), WidgetView::Media, WidgetView::OpenApps], LINEAR, start);
        assert!(running && back[0].grow == 0.0 && back[1].grow == 1.0);
    }

    #[test]
    fn a_pulled_edge_steps_from_size_to_size() {
        let mut edge = Resize::new(WidgetKind::Media, WidgetSize::Small, px(100.0));
        edge.moved(px(140.0), px(1.0));
        assert_eq!(edge.size, WidgetSize::Small);
        assert!(edge.pull > 0.0 && edge.pull < GIVE);
        edge.moved(px(160.0), px(1.0));
        assert_eq!(edge.size, WidgetSize::Medium);
        assert!(edge.pull < 0.0, "it still lags behind the size it took");
        // Back over the middle: it holds until the pointer means it.
        edge.moved(px(145.0), px(1.0));
        assert_eq!(edge.size, WidgetSize::Medium);
        edge.moved(px(130.0), px(1.0));
        assert_eq!(edge.size, WidgetSize::Small);
        edge.moved(px(900.0), px(2.0));
        assert_eq!(edge.size, WidgetSize::Large);
        assert!(edge.pull <= GIVE);
    }

    #[test]
    fn sizes_have_neighbours() {
        assert_eq!(neighbour(WidgetSize::Small, 1), Some(WidgetSize::Medium));
        assert_eq!(neighbour(WidgetSize::Small, -1), None);
        assert_eq!(neighbour(WidgetSize::Large, 1), None);
    }
}
