//! Drag to reorder (the Pinned grid and the widgets panel / rail), as `Main.svelte` and
//! `sortable.svelte.ts` do it: a press arms a drag, 5 px of travel starts it, the dragged entry
//! follows the pointer while the order under it changes, and the new order is saved on drop.
//! Entries that change slot glide there (FLIP with the spring token).

use std::{collections::HashMap, time::Instant};

use zuno_shell::gpui::{Pixels, Point, point, px};
use zuno_ui::motion::Transition;

/// Pointer travel before a press becomes a drag.
pub const THRESHOLD: f32 = 5.0;

/// A press or drag in progress over one list.
#[derive(Clone, Debug)]
pub struct Drag {
    pub key: String,
    /// Index when the press started.
    pub from: usize,
    pub start: Point<Pixels>,
    pub pointer: Point<Pixels>,
    /// Pointer offset inside the entry when the press started.
    pub grab: Point<Pixels>,
    pub active: bool,
    /// Provisional order while dragging.
    pub order: Vec<String>,
}

impl Drag {
    pub fn new(key: String, from: usize, start: Point<Pixels>, grab: Point<Pixels>, order: Vec<String>) -> Self {
        Self { key, from, start, pointer: start, grab, active: false, order }
    }

    /// Records a pointer move; true once it is a drag.
    pub fn moved(&mut self, to: Point<Pixels>) -> bool {
        self.pointer = to;
        if !self.active {
            let (dx, dy) = (f32::from(to.x - self.start.x), f32::from(to.y - self.start.y));
            self.active = dx.hypot(dy) >= THRESHOLD;
        }
        self.active
    }

    /// Moves the dragged key to `target`; true when the order changed.
    pub fn place(&mut self, target: usize) -> bool {
        let Some(current) = self.order.iter().position(|k| *k == self.key) else { return false };
        let target = target.min(self.order.len().saturating_sub(1));
        if target == current {
            return false;
        }
        let key = self.order.remove(current);
        self.order.insert(target, key);
        true
    }

    pub fn index(&self) -> usize {
        self.order.iter().position(|k| *k == self.key).unwrap_or(self.from)
    }
}

/// A grid of equal cells laid out left to right, `cols` per row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub cell_w: f32,
    pub cell_h: f32,
    pub gap: f32,
    pub cols: usize,
}

impl Grid {
    /// The columns that fit in `width` (CSS `repeat(auto-fill, …)`).
    pub fn new(width: f32, cell_w: f32, cell_h: f32, gap: f32) -> Self {
        let cols = (((width + gap) / (cell_w + gap)).floor() as usize).max(1);
        Self { cell_w, cell_h, gap, cols }
    }

    /// Top-left of slot `index`, relative to the grid.
    pub fn slot(&self, index: usize) -> (f32, f32) {
        let (col, row) = (index % self.cols, index / self.cols);
        (col as f32 * (self.cell_w + self.gap), row as f32 * (self.cell_h + self.gap))
    }

    /// The slot under a dragged cell whose centre is at (`cx`, `cy`), grid-relative.
    pub fn slot_at(&self, cx: f32, cy: f32, len: usize) -> usize {
        let col = ((cx / (self.cell_w + self.gap)).floor().max(0.0) as usize).min(self.cols - 1);
        let row = (cy / (self.cell_h + self.gap)).floor().max(0.0) as usize;
        (row * self.cols + col).min(len.saturating_sub(1))
    }
}

/// The slot that entry `index` of a vertical list takes while its top is dragged to `top`. The
/// entries have `heights` (in order) and `gap` between them; one gives way when the edge that
/// approaches it passes its centre, so entries of different heights never swap back and forth.
pub fn list_slot(heights: &[f32], gap: f32, index: usize, top: f32) -> usize {
    let Some(height) = heights.get(index) else { return index };
    let centre = |i: usize| heights[..i].iter().map(|h| h + gap).sum::<f32>() + heights[i] / 2.0;
    let after = (index + 1..heights.len()).take_while(|i| top + height > centre(*i)).last();
    let before = (0..index).rev().take_while(|i| top < centre(*i)).last();
    after.or(before).unwrap_or(index)
}

/// Slides entries from where they were to where they are now when their slot changes, like
/// Svelte's `animate:flip` with the spring token. Only list changes animate: a width change that
/// reflows the grid does not (see `decisions.md`).
#[derive(Default)]
pub struct Flip {
    /// Slot position of each key last frame.
    last: HashMap<String, (f32, f32)>,
    /// Keys still sliding: start offset (old − new) and start time.
    moving: HashMap<String, ((f32, f32), Instant)>,
    /// The key order last frame.
    keys: Vec<String>,
}

impl Flip {
    /// Updates for this frame's slots; returns each key's offset from its slot and whether any
    /// slide is still running. `hold` (the dragged key) never slides: it follows the pointer.
    pub fn offsets(
        &mut self,
        slots: &[(String, (f32, f32))],
        hold: Option<&str>,
        transition: Transition,
    ) -> (HashMap<String, Point<Pixels>>, bool) {
        let now = Instant::now();
        let keys: Vec<String> = slots.iter().map(|(k, _)| k.clone()).collect();
        let list_changed = keys != self.keys;
        if list_changed {
            for (key, pos) in slots {
                if Some(key.as_str()) == hold {
                    self.moving.remove(key);
                    continue;
                }
                if let Some(old) = self.last.get(key)
                    && *old != *pos
                {
                    let current = self.current(key, now, transition).unwrap_or((0.0, 0.0));
                    let from = (old.0 - pos.0 + current.0, old.1 - pos.1 + current.1);
                    self.moving.insert(key.clone(), (from, now));
                }
            }
        } else if self.last.iter().any(|(k, p)| slots.iter().any(|(sk, sp)| sk == k && sp != p)) {
            // Same list, new slots: the grid reflowed for another width. Jump, never fly.
            self.moving.clear();
        }
        self.keys = keys;
        self.last = slots.iter().cloned().collect();
        let mut out = HashMap::new();
        let mut running = false;
        self.moving.retain(|_, (_, start)| now.saturating_duration_since(*start) < transition.duration);
        for (key, _) in slots {
            if let Some(offset) = self.current(key, now, transition) {
                running = true;
                out.insert(key.clone(), point(px(offset.0), px(offset.1)));
            }
        }
        (out, running)
    }

    fn current(&self, key: &str, now: Instant, transition: Transition) -> Option<(f32, f32)> {
        let ((x, y), start) = self.moving.get(key)?;
        let t = transition.progress(now.saturating_duration_since(*start));
        Some((x * (1.0 - t), y * (1.0 - t)))
    }

    /// Lets go of the dragged `key`, which is `offset` away from its slot: it slides into it.
    pub fn release(&mut self, key: String, offset: (f32, f32)) {
        self.moving.insert(key, (offset, Instant::now()));
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// An entry of a grid, where it is and since when it comes in.
struct Known<T> {
    key: String,
    entry: T,
    at: (f32, f32),
    since: Option<Instant>,
}

/// One that is out of the grid and still fades out where it was.
pub struct Gone<T> {
    pub entry: T,
    pub at: (f32, f32),
    pub opacity: f32,
}

/// The entries of a grid that come and go: a new one fades in on its slot, one that left fades out
/// where it was while the others close its place.
pub struct Comers<T> {
    known: Option<Vec<Known<T>>>,
    gone: Vec<(T, (f32, f32), Instant)>,
}

impl<T> Default for Comers<T> {
    fn default() -> Self {
        Self { known: None, gone: Vec::new() }
    }
}

/// New entries that come in at once start one after the other, up to this many.
const CASCADE: usize = 6;

impl<T: Clone> Comers<T> {
    /// Follows the entries to show. Returns how far each one has come in, the ones on their way out
    /// and whether any of them still moves. The first list is at rest, unless it `enters`.
    pub fn step(
        &mut self,
        entries: Vec<(String, T, (f32, f32))>,
        enters: bool,
        enter: Transition,
        exit: Transition,
        now: Instant,
    ) -> (HashMap<String, f32>, Vec<Gone<T>>, bool) {
        let first = self.known.is_none();
        let mut old = self.known.take().unwrap_or_default();
        let mut new = 0;
        let known: Vec<Known<T>> = entries
            .into_iter()
            .map(|(key, entry, at)| {
                let since = match old.iter().position(|k| k.key == key) {
                    Some(i) => old.swap_remove(i).since,
                    None if first && !enters => None,
                    None => {
                        let wait = enter.duration / 8 * new.min(CASCADE) as u32;
                        new += 1;
                        Some(now + wait)
                    }
                };
                Known { key, entry, at, since }
            })
            .collect();
        self.gone.extend(old.into_iter().map(|k| (k.entry, k.at, now)));
        self.gone.retain(|(_, _, since)| now.saturating_duration_since(*since) < exit.duration);
        let gone: Vec<Gone<T>> = self
            .gone
            .iter()
            .map(|(entry, at, since)| {
                let opacity = 1.0 - exit.progress(now.saturating_duration_since(*since));
                Gone { entry: entry.clone(), at: *at, opacity }
            })
            .collect();
        let mut running = !gone.is_empty();
        let come = known
            .iter()
            .map(|k| {
                let t = k.since.map_or(1.0, |since| match now.checked_duration_since(since) {
                    Some(elapsed) => enter.progress(elapsed),
                    None => 0.0,
                });
                running |= t < 1.0;
                (k.key.clone(), t)
            })
            .collect();
        self.known = Some(known);
        (come, gone, running)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use zuno_core::tokens::CubicBezier;

    use super::*;

    fn keys(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn entries_fade_in_on_their_slot_and_out_where_they_were() {
        const LINEAR: Transition = Transition { duration: Duration::from_millis(80), easing: CubicBezier::LINEAR };
        let entries = |list: &[&str]| -> Vec<(String, (), (f32, f32))> {
            list.iter().enumerate().map(|(i, k)| (k.to_string(), (), (i as f32, 0.0))).collect()
        };
        let start = Instant::now();
        let mut comers = Comers::default();
        let (come, gone, running) = comers.step(entries(&["a", "b"]), false, LINEAR, LINEAR, start);
        assert!(come["a"] == 1.0 && gone.is_empty() && !running, "the first list is at rest");
        let (come, gone, running) = comers.step(entries(&["b", "c"]), false, LINEAR, LINEAR, start);
        assert!(come["b"] == 1.0 && come["c"] == 0.0 && gone[0].at == (0.0, 0.0) && running);
        let half = start + Duration::from_millis(40);
        let (come, gone, _) = comers.step(entries(&["b", "c"]), false, LINEAR, LINEAR, half);
        assert!((come["c"] - 0.5).abs() < 0.01 && (gone[0].opacity - 0.5).abs() < 0.01);
        let end = start + Duration::from_millis(90);
        let (come, gone, running) = comers.step(entries(&["b", "c"]), false, LINEAR, LINEAR, end);
        assert!(come["c"] == 1.0 && gone.is_empty() && !running);
    }

    #[test]
    fn a_press_becomes_a_drag_after_five_pixels() {
        let mut drag = Drag::new("a".into(), 0, point(px(10.), px(10.)), point(px(2.), px(2.)), keys(&["a", "b"]));
        assert!(!drag.moved(point(px(13.), px(13.))));
        assert!(drag.moved(point(px(14.), px(14.))));
        // Once started it stays a drag, even back at the start.
        assert!(drag.moved(point(px(10.), px(10.))));
    }

    #[test]
    fn placing_reorders_around_the_dragged_key() {
        let mut drag = Drag::new("b".into(), 1, point(px(0.), px(0.)), point(px(0.), px(0.)), keys(&["a", "b", "c"]));
        assert!(drag.place(2));
        assert_eq!(drag.order, keys(&["a", "c", "b"]));
        assert!(!drag.place(9));
        assert!(drag.place(0));
        assert_eq!(drag.order, keys(&["b", "a", "c"]));
        assert_eq!(drag.index(), 0);
    }

    #[test]
    fn grid_columns_and_slots_match_auto_fill() {
        let grid = Grid::new(500.0, 126.0, 84.0, 8.0);
        assert_eq!(grid.cols, 3);
        assert_eq!(grid.slot(4), (134.0, 92.0));
        assert_eq!(grid.slot_at(130.0 + 63.0, 92.0 + 42.0, 10), 4);
        assert_eq!(grid.slot_at(-50.0, -50.0, 10), 0);
        assert_eq!(grid.slot_at(9999.0, 0.0, 10), 2);
        assert_eq!(grid.slot_at(0.0, 9999.0, 5), 4);
        assert_eq!(Grid::new(10.0, 126.0, 84.0, 8.0).cols, 1);
    }

    #[test]
    fn an_entry_gives_way_when_the_dragged_edge_passes_its_centre() {
        let heights = [100.0, 60.0, 80.0];
        assert_eq!(list_slot(&heights, 10.0, 0, 30.0), 0, "its bottom is still over the first half of the next");
        assert_eq!(list_slot(&heights, 10.0, 0, 45.0), 1);
        assert_eq!(list_slot(&heights, 10.0, 0, 999.0), 2);
        assert_eq!(list_slot(&heights, 10.0, 2, 160.0), 2);
        assert_eq!(list_slot(&heights, 10.0, 2, 130.0), 1);
        assert_eq!(list_slot(&heights, 10.0, 2, -50.0), 0);
        // Once swapped, the same place keeps the new order.
        assert_eq!(list_slot(&[60.0, 100.0, 80.0], 10.0, 1, 45.0), 1);
    }

    #[test]
    fn flip_slides_only_when_the_list_changes() {
        let t = Transition { duration: Duration::from_millis(200), easing: CubicBezier::LINEAR };
        let mut flip = Flip::default();
        let first = vec![("a".to_string(), (0.0, 0.0)), ("b".to_string(), (100.0, 0.0))];
        assert!(!flip.offsets(&first, None, t).1);
        // Swapped: both slide from their old slot.
        let swapped = vec![("b".to_string(), (0.0, 0.0)), ("a".to_string(), (100.0, 0.0))];
        let (offsets, running) = flip.offsets(&swapped, None, t);
        assert!(running);
        assert!((f32::from(offsets["b"].x) - 100.0).abs() < 5.0);
        assert!((f32::from(offsets["a"].x) + 100.0).abs() < 5.0);
        // Same order, other positions (a reflow): no slide.
        let mut flip = Flip::default();
        flip.offsets(&first, None, t);
        let reflowed = vec![("a".to_string(), (0.0, 0.0)), ("b".to_string(), (0.0, 90.0))];
        assert!(!flip.offsets(&reflowed, None, t).1);
        // The held key never slides.
        let mut flip = Flip::default();
        flip.offsets(&first, None, t);
        let (offsets, _) = flip.offsets(&swapped, Some("b"), t);
        assert!(!offsets.contains_key("b"));
    }
}
