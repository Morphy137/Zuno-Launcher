//! Drag-to-reorder of widget wells directly inside the dock: pressing on any well arms a drag,
//! travelling 5 px lifts the well under the pointer (closing hover overlays and cancelling clicks),
//! sibling wells reflow smoothly with a spring FLIP offset using a strictly monotonic slot center
//! rule (zero ping-pong for heterogeneous well widths), and releasing settles the well into its
//! final slot and saves `dock.widgetOrder`.

use std::time::{Duration, Instant};

use zuno_core::widgets::WidgetKind;
use zuno_shell::gpui::{Context, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Window};

use super::{
    Dock, Mode, layout,
    motion::{self, MotionExt as _, Spring},
};

/// Pointer travel (unscaled px) before a press on a dock well becomes a drag.
pub const DRAG_THRESHOLD: f32 = 5.0;

/// Sibling reflow spring: matches the dock's crisp tactile motion (no overshoot in reduced motion).
const REORDER_SPRING: Spring = Spring::new(0.08, 0.5);

#[derive(Clone, Debug)]
pub struct WellDrag {
    pub kind: WidgetKind,
    pub active: bool,
    pub start_x: f32,
    pub start_y: f32,
    /// Offset from the well's left edge to the pointer X at mouse-down (screen-canvas logical px).
    pub grab_x: f32,
    /// Clamped live left edge of the dragged well (screen-canvas logical px).
    pub drag_x: f32,
    /// Visible dock wells at mouse-down, before any provisional reordering.
    pub initial_order: Vec<WidgetKind>,
    /// Live provisional order of visible dock wells during the drag.
    pub order: Vec<WidgetKind>,
    /// Screen-canvas X bounds of the entire widget wells strip.
    pub strip_lo: f32,
    pub strip_hi: f32,
    /// Width of the dragged well (screen-canvas logical px).
    pub dragged_w: f32,
}

/// Pure, strictly monotonic slot selection for heterogeneous-width wells.
///
/// For each candidate slot `i` (`0..=remaining.len()`), the center of the dragged well when placed
/// at `i` is `strip_lo + sum_{j < i}(remaining[j].w + gap) + dragged_w / 2.0`. Because this
/// depends only on the `(n - 1)` non-dragged siblings and increases strictly by `remaining[i].w +
/// gap` at every step, picking the slot whose center is closest to `drag_cx` is invariant to the
/// dragged well's current index — guaranteeing zero jump on start and zero ping-pong oscillation.
pub fn target_slot(drag_cx: f32, strip_lo: f32, gap: f32, dragged: WidgetKind, widths: &[(WidgetKind, f32)]) -> usize {
    let dragged_w = widths.iter().find(|(k, _)| *k == dragged).map_or(0.0, |(_, w)| *w);
    let mut prefix = strip_lo;
    let mut best_slot = 0;
    let mut best_dist = (prefix + dragged_w / 2.0 - drag_cx).abs();
    let mut slot = 0;
    for &(kind, w) in widths {
        if kind == dragged {
            continue;
        }
        slot += 1;
        prefix += w + gap;
        let center = prefix + dragged_w / 2.0;
        let dist = (center - drag_cx).abs();
        if dist < best_dist {
            best_dist = dist;
            best_slot = slot;
        }
    }
    best_slot
}

impl Dock {
    pub(super) fn well_drag_active(&self) -> bool {
        self.well_drag.as_ref().is_some_and(|d| d.active)
    }

    pub(super) fn active_well_drag(&self) -> Option<&WellDrag> {
        self.well_drag.as_ref().filter(|d| d.active)
    }

    pub(super) fn well_offset(&self, kind: WidgetKind, now: Instant) -> f32 {
        self.well_offsets.get(&kind).map_or(0.0, |v| v.at(now))
    }

    pub(super) fn well_offsets_running(&self, now: Instant) -> bool {
        self.well_offsets.values().any(|v| v.running(now))
    }

    pub(super) fn prune_well_offsets(&mut self, now: Instant) {
        self.well_offsets.retain(|_, v| v.running(now));
    }

    /// Arms a well drag on left mouse-down; stays inactive until pointer travel crosses the threshold.
    pub(super) fn arm_well_drag(
        &mut self,
        kind: WidgetKind,
        at: Point<Pixels>,
        window: &Window,
        cx: &zuno_shell::gpui::App,
    ) {
        let row = self.row(cx);
        let wells: Vec<(WidgetKind, layout::Part)> = row.wells().collect();
        if wells.len() < 2 {
            return;
        }
        let Some((_, part)) = wells.iter().find(|(k, _)| *k == kind) else { return };
        let z = self.zoom(cx);
        let full = self.full_outline(&row, window, cx);
        let content_left = full.left + full.shoulder;
        let first = wells.first().expect("len >= 2").1;
        let last = wells.last().expect("len >= 2").1;
        let strip_lo = content_left + first.x * z;
        let strip_hi = content_left + (last.x + last.width) * z;
        let now = Instant::now();
        let well_x = content_left + part.x * z + self.well_offset(kind, now);
        let dragged_w = part.width * z;
        let start_x = f32::from(at.x);
        let start_y = f32::from(at.y);
        let grab_x = start_x - well_x;
        let initial_order: Vec<WidgetKind> = wells.into_iter().map(|(k, _)| k).collect();
        let max_x = (strip_hi - dragged_w).max(strip_lo);
        self.well_drag = Some(WellDrag {
            kind,
            active: false,
            start_x,
            start_y,
            grab_x,
            drag_x: well_x.clamp(strip_lo, max_x),
            initial_order: initial_order.clone(),
            order: initial_order,
            strip_lo,
            strip_hi,
            dragged_w,
        });
    }

    /// Window-level pointer move handler mounted while `well_drag` is armed or active.
    pub(super) fn well_drag_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.well_drag.is_none() {
            return;
        }
        if e.pressed_button != Some(MouseButton::Left) {
            self.finish_well_drag(window, cx);
            return;
        }
        let at = self.on_screen(e.position);
        let z = self.zoom(cx);
        let now = Instant::now();
        let just_activated = {
            let Some(drag) = self.well_drag.as_mut() else { return };
            if !drag.active {
                let (dx, dy) = (f32::from(at.x) - drag.start_x, f32::from(at.y) - drag.start_y);
                if dx.hypot(dy) < DRAG_THRESHOLD * z {
                    return;
                }
                drag.active = true;
                true
            } else {
                false
            }
        };
        if just_activated {
            if let Some(kind) = self.well_drag.as_ref().map(|d| d.kind) {
                self.well_offsets.remove(&kind);
            }
            self.pressed = None;
            self.pointer_on = None;
            self.hovered = None;
            self.close_drag_overlays(cx);
        }

        let old_row = self.row(cx);
        let old_wells: Vec<(WidgetKind, layout::Part)> = old_row.wells().collect();
        let (kind, drag_x, current_slot, widths, strip_lo) = {
            let Some(drag) = self.well_drag.as_mut() else { return };
            if old_wells.len() != drag.order.len() || !old_wells.iter().any(|(k, _)| *k == drag.kind) {
                // Visible wells changed externally mid-drag (e.g. a timer finished): cancel cleanly.
                self.cancel_well_drag(window, cx);
                return;
            }
            let max_x = (drag.strip_hi - drag.dragged_w).max(drag.strip_lo);
            drag.drag_x = (f32::from(at.x) - drag.grab_x).clamp(drag.strip_lo, max_x);
            let widths: Vec<(WidgetKind, f32)> = old_wells.iter().map(|(k, p)| (*k, p.width * z)).collect();
            let current = drag.order.iter().position(|k| *k == drag.kind).unwrap_or(0);
            (drag.kind, drag.drag_x, current, widths, drag.strip_lo)
        };

        let dragged_w = self.well_drag.as_ref().map_or(0.0, |d| d.dragged_w);
        let new_slot = target_slot(drag_x + dragged_w / 2.0, strip_lo, layout::GAP * z, kind, &widths);
        if new_slot != current_slot {
            let old_full = self.full_outline(&old_row, window, cx);
            let old_left = old_full.left + old_full.shoulder;
            if let Some(drag) = self.well_drag.as_mut() {
                let item = drag.order.remove(current_slot);
                let insert_at = new_slot.min(drag.order.len());
                drag.order.insert(insert_at, item);
            }
            let new_row = self.row(cx);
            let new_full = self.full_outline(&new_row, window, cx);
            let new_left = new_full.left + new_full.shoulder;
            let m = self.theme(cx).tokens().motion.clone();
            let curve = motion::Curve::new(Duration::ZERO, m.duration_fast(), m.spring(REORDER_SPRING));
            for (k, new_part) in new_row.wells() {
                if k == kind {
                    continue;
                }
                let Some((_, old_part)) = old_wells.iter().find(|(ok, _)| *ok == k) else { continue };
                let old_x = old_left + old_part.x * z;
                let new_x = new_left + new_part.x * z;
                if (old_x - new_x).abs() > 0.01 {
                    let prev_offset = self.well_offset(k, now);
                    let mut value = motion::Value::new(prev_offset + (old_x - new_x));
                    value.go(0.0, curve, now);
                    self.well_offsets.insert(k, value);
                }
            }
        }
        cx.notify();
    }

    /// Capture-phase left release handler: swallows the click when a drag was active.
    pub(super) fn well_drag_up(&mut self, _: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.well_drag_active() {
            cx.stop_propagation();
        }
        self.finish_well_drag(window, cx);
    }

    /// Finishes an armed or active well drag, settling the dragged well and persisting new order.
    pub(super) fn finish_well_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.well_drag.take() else { return };
        if !drag.active {
            return;
        }
        let now = Instant::now();
        let z = self.zoom(cx);
        let mut content = super::view::content(&self.view, cx);
        content.well_order = drag.order.clone();
        let row = layout::row(&content);
        let full = self.full_outline(&row, window, cx);
        let content_left = full.left + full.shoulder;
        if let Some(part) = row.part(layout::PartKind::from_widget_kind(drag.kind)) {
            let final_x = content_left + part.x * z;
            let dx = drag.drag_x - final_x;
            if dx.abs() > 0.5 {
                let m = self.theme(cx).tokens().motion.clone();
                let curve = motion::Curve::new(Duration::ZERO, m.duration_fast(), m.enter);
                let mut value = motion::Value::new(dx);
                value.go(0.0, curve, now);
                self.well_offsets.insert(drag.kind, value);
            }
        }
        if drag.order != drag.initial_order
            && let Some(final_idx) = drag.order.iter().position(|k| *k == drag.kind)
        {
            let kind = drag.kind;
            let visible = drag.initial_order;
            crate::hub::edit(cx, |c| c.move_dock_widget(kind, final_idx, &visible));
        }
        self.arm_leave_if_outside(cx);
        cx.notify();
    }

    /// Cancels an active well drag, animating all wells smoothly back to their saved order.
    pub(super) fn cancel_well_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.well_drag.take() else { return };
        if !drag.active {
            return;
        }
        let now = Instant::now();
        let z = self.zoom(cx);
        let mut prev_content = super::view::content(&self.view, cx);
        prev_content.well_order = drag.order.clone();
        let prev_row = layout::row(&prev_content);
        let prev_full = self.full_outline(&prev_row, window, cx);
        let prev_left = prev_full.left + prev_full.shoulder;
        let visual_positions: Vec<(WidgetKind, f32)> = prev_row
            .wells()
            .map(|(k, p)| {
                let x = if k == drag.kind { drag.drag_x } else { prev_left + p.x * z + self.well_offset(k, now) };
                (k, x)
            })
            .collect();

        let restored_row = self.row(cx);
        let restored_full = self.full_outline(&restored_row, window, cx);
        let restored_left = restored_full.left + restored_full.shoulder;
        let m = self.theme(cx).tokens().motion.clone();
        let curve = motion::Curve::new(Duration::ZERO, m.duration_fast(), m.enter);
        self.well_offsets.clear();
        for (k, part) in restored_row.wells() {
            let Some(&(_, from_x)) = visual_positions.iter().find(|(vk, _)| *vk == k) else { continue };
            let target_x = restored_left + part.x * z;
            let dx = from_x - target_x;
            if dx.abs() > 0.5 {
                let mut value = motion::Value::new(dx);
                value.go(0.0, curve, now);
                self.well_offsets.insert(k, value);
            }
        }
        self.arm_leave_if_outside(cx);
        cx.notify();
    }

    fn close_drag_overlays(&mut self, cx: &mut Context<Self>) {
        self.close_well_menu(cx);
        self.close_card(cx);
        self.close_apps_preview(cx);
        self.close_holds(cx);
        self.actions_close(cx);
        self.close_preview();
        self.focus_preview = None;
        self.notch.kill_timer(super::TIMER_FOCUS_PREVIEW);
        self.close_subs(cx);
        #[cfg(feature = "game-reminders")]
        self.close_games(cx);
        #[cfg(feature = "agents")]
        self.close_agents(cx);
        self.close_net(cx);
        self.hide_tooltip(cx);
    }

    fn arm_leave_if_outside(&self, cx: &zuno_shell::gpui::App) {
        if self.mode != Mode::Hidden && self.auto_hide(cx) && !self.sticky && !self.pointer_over_dock() {
            self.notch.set_timer(super::TIMER_LEAVE, super::LEAVE_DELAY_MS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WidgetKind::{Focus, Media, Subscriptions, ZunoActions};

    #[test]
    fn target_slot_never_jumps_on_drag_start_for_wide_and_narrow_wells() {
        let gap = 5.0;
        let strip_lo = 300.0;
        let widths = [(Media, 206.0), (Subscriptions, 90.0), (Focus, 126.0)];

        // Media starts at slot 0: resting center is strip_lo + 103.0.
        assert_eq!(target_slot(strip_lo + 103.0, strip_lo, gap, Media, &widths), 0);
        // Subscriptions starts at slot 1: resting center is strip_lo + 206 + 5 + 45.
        assert_eq!(target_slot(strip_lo + 206.0 + gap + 45.0, strip_lo, gap, Subscriptions, &widths), 1);
        // Focus starts at slot 2: resting center is strip_lo + 206 + 5 + 90 + 5 + 63.
        assert_eq!(target_slot(strip_lo + 206.0 + gap + 90.0 + gap + 63.0, strip_lo, gap, Focus, &widths), 2);
    }

    #[test]
    fn target_slot_is_strictly_monotonic_and_oscillation_free_for_heterogeneous_widths() {
        let gap = 5.0;
        let strip_lo = 200.0;
        let order_a = [(Media, 206.0), (Subscriptions, 90.0), (ZunoActions, 118.0)];
        // Same siblings after Media moved to slot 1 and slot 2.
        let order_b = [(Subscriptions, 90.0), (Media, 206.0), (ZunoActions, 118.0)];
        let order_c = [(Subscriptions, 90.0), (ZunoActions, 118.0), (Media, 206.0)];

        // Exact swap thresholds for Media (206 px) across [90, 118]:
        // slot 0 center = 200 + 103 = 303
        // slot 1 center = 200 + 95 + 103 = 398  -> threshold(0, 1) = 350.5
        // slot 2 center = 200 + 95 + 123 + 103 = 521 -> threshold(1, 2) = 459.5
        let mut prev = 0;
        for step in 0..=400 {
            let cx = 250.0 + step as f32;
            let s_a = target_slot(cx, strip_lo, gap, Media, &order_a);
            let s_b = target_slot(cx, strip_lo, gap, Media, &order_b);
            let s_c = target_slot(cx, strip_lo, gap, Media, &order_c);
            // Invariant to current slot: zero ping-pong oscillation after a swap!
            assert_eq!(s_a, s_b, "cx={cx}");
            assert_eq!(s_b, s_c, "cx={cx}");
            // Strictly non-decreasing as pointer moves right.
            assert!(s_a >= prev, "cx={cx} went from {prev} to {s_a}");
            prev = s_a;
        }
        assert_eq!(prev, 2);

        // Verify exact boundary points on both sides of the thresholds.
        assert_eq!(target_slot(350.0, strip_lo, gap, Media, &order_a), 0);
        assert_eq!(target_slot(351.0, strip_lo, gap, Media, &order_a), 1);
        assert_eq!(target_slot(351.0, strip_lo, gap, Media, &order_b), 1);
        assert_eq!(target_slot(350.0, strip_lo, gap, Media, &order_b), 0);
        assert_eq!(target_slot(459.0, strip_lo, gap, Media, &order_b), 1);
        assert_eq!(target_slot(460.0, strip_lo, gap, Media, &order_b), 2);
        assert_eq!(target_slot(460.0, strip_lo, gap, Media, &order_c), 2);
    }
}
