//! The hub window's native side (`app/src-tauri/src/surfaces.rs`): default size, where it opens
//! (under the dock until the user moved it, then where they left it, kept on screen), and the
//! rectangles of the open curtain, the close fold and the widgets-width change. The motions
//! themselves are run by the hub; this module only computes rectangles.

use zuno_core::{
    config::MainWindow,
    geometry::{self, Rect, phys},
    platform,
};

/// v6 "App window" workspace (440 px) plus the 34 px titlebar, logical px at 100 %.
pub const HEIGHT: f32 = 474.0;
pub const MIN_WIDTH: f32 = 580.0;
pub const MIN_HEIGHT: f32 = 400.0;
/// The window unfolds vertically like a curtain from this height and folds back up on close.
pub const FOLDED_HEIGHT: f64 = 40.0;
/// The open curtain also slides down this far; the close fold tucks up this far.
pub const OPEN_DROP: f64 = 10.0;
pub const CLOSE_TUCK: f64 = 8.0;
/// Gap between the dock and a hub anchored under it.
const DOCK_GAP: f64 = 8.0;

/// `rect` moved (and shrunk only if it must) to fit inside `work`.
pub fn inside(rect: Rect, work: Rect) -> Rect {
    let (width, height) = (rect.width().min(work.width()), rect.height().min(work.height()));
    let left = rect.left.min(work.right - width).max(work.left);
    let top = rect.top.min(work.bottom - height).max(work.top);
    Rect { left, top, right: left + width, bottom: top + height }
}

/// Where a window `outer_width` physical px wide opens under the dock: centred on the primary
/// monitor, the dock's body height (the taskbar's, times the interface size) plus a gap below
/// its top edge.
pub fn dock_anchor(outer_width: i32, zoom: f64) -> (i32, i32) {
    let monitor = platform::primary_monitor();
    let body = geometry::dock_height(platform::taskbar_thickness(), monitor.scale);
    let m = monitor.rect;
    (m.left + (m.width() - outer_width) / 2, m.top + phys(body + DOCK_GAP, monitor.scale * zoom))
}

/// The window of a first run, which has no saved placement: `width` × [`HEIGHT`] logical px of page
/// at interface size `zoom`, plus `frame` (the width and height around the page), size only.
pub fn default_rect(width: f32, zoom: f64, scale: f64, frame: (i32, i32)) -> Rect {
    let page = (phys(f64::from(width) * zoom, scale), phys(f64::from(HEIGHT) * zoom, scale));
    Rect { left: 0, top: 0, right: page.0 + frame.0, bottom: page.1 + frame.1 }
}

/// The saved placement converted to the current display scale, at least `min` physical px, kept
/// inside the work area of `hwnd`'s monitor.
pub fn restored(saved: MainWindow, scale: f64, min: (i32, i32), work: Rect) -> Rect {
    let ratio = if saved.scale > 0.0 { scale / saved.scale } else { 1.0 };
    let size = |v: i32| (f64::from(v) * ratio).round() as i32;
    let (width, height) = (size(saved.width).max(min.0), size(saved.height).max(min.1));
    inside(Rect { left: saved.x, top: saved.y, right: saved.x + width, bottom: saved.y + height }, work)
}

/// One frame of the open curtain at eased progress `p`: from a `folded`-px strip `drop` px above
/// `at`, growing down to `at`.
pub fn unfold(at: Rect, folded: i32, drop: i32, p: f64) -> Rect {
    let dy = lerp(-drop, 0, p);
    let height = lerp(folded.min(at.height()), at.height(), p);
    Rect { left: at.left, top: at.top + dy, right: at.right, bottom: at.top + dy + height }
}

/// One frame of the close fold at eased progress `p`: from `from` up to a `folded`-px strip
/// tucked `tuck` px above `at`.
pub fn fold(from: Rect, at: Rect, folded: i32, tuck: i32, p: f64) -> Rect {
    let top = lerp(from.top, at.top - tuck, p);
    let height = lerp(from.height(), folded.min(at.height()), p);
    Rect { left: at.left, top, right: at.right, bottom: top + height }
}

/// The window `base` grown (or shrunk) by `delta` physical px on the right, the left edge kept
/// unless the work area has no room.
pub fn widened(base: Rect, delta: i32, work: Rect) -> Rect {
    let width = (base.width() + delta).min(work.width());
    let left = base.left.min(work.right - width).max(work.left);
    Rect { left, top: base.top, right: left + width, bottom: base.bottom }
}

pub fn lerp(from: i32, to: i32, p: f64) -> i32 {
    from + (f64::from(to - from) * p).round() as i32
}

pub fn lerp_rect(from: Rect, to: Rect, p: f64) -> Rect {
    Rect {
        left: lerp(from.left, to.left, p),
        top: lerp(from.top, to.top, p),
        right: lerp(from.right, to.right, p),
        bottom: lerp(from.bottom, to.bottom, p),
    }
}

/// The width of [`rescaled`].
pub fn rescaled_width(from: Rect, frame_width: i32, scale: f64, zoom: (f64, f64), work: Rect) -> i32 {
    // Through whole page pixels, so repeated size changes never drift the size.
    let page = (f64::from(from.width() - frame_width) / (scale * zoom.0)).round();
    (phys(page * zoom.1, scale) + frame_width).min(work.width())
}

/// The window at a new interface size (`zoom` is old and new, `frame` the width and height around
/// the page): the page keeps its size in page pixels, the window stays on screen, and one that
/// hung under the dock (`anchor` is the dock's bottom at the old and new size) follows it.
pub fn rescaled(from: Rect, frame: (i32, i32), scale: f64, zoom: (f64, f64), anchor: (i32, i32), work: Rect) -> Rect {
    let width = rescaled_width(from, frame.0, scale, zoom, work);
    let page = f64::from(from.height() - frame.1) / (scale * zoom.0);
    let default = f64::from(HEIGHT);
    let page = if (page - default).abs() < 1.5 { default } else { page.round() };
    let height = (phys(page * zoom.1, scale) + frame.1).min(work.height());
    let left = from.left.min(work.right - width).max(work.left);
    let top = if (anchor.0 - from.top).abs() <= 2 { anchor.1 } else { from.top };
    let top = top.min(work.bottom - height).max(work.top);
    Rect { left, top, right: left + width, bottom: top + height }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1032 };

    #[test]
    fn rescaled_keeps_the_page_size_and_the_dock_anchor() {
        let from = Rect { left: 500, top: 60, right: 1360, bottom: 534 };
        let bigger = rescaled(from, (0, 0), 1.0, (1.0, 1.25), (60, 75), WORK);
        assert_eq!(bigger, Rect { left: 500, top: 75, right: 1575, bottom: 668 });
        assert_eq!(rescaled(bigger, (0, 0), 1.0, (1.25, 1.0), (75, 60), WORK), from);
        // Moved away from the dock: the top edge stays.
        assert_eq!(rescaled(from, (0, 0), 1.0, (1.0, 1.25), (10, 20), WORK).top, 60);
    }

    #[test]
    fn inside_moves_before_it_shrinks() {
        let r = inside(Rect { left: 1800, top: -20, right: 2660, bottom: 454 }, WORK);
        assert_eq!(r, Rect { left: 1060, top: 0, right: 1920, bottom: 474 });
        let huge = inside(Rect { left: 0, top: 0, right: 4000, bottom: 3000 }, WORK);
        assert_eq!(huge, WORK);
    }

    #[test]
    fn restored_scales_with_the_display() {
        let saved = MainWindow { x: 100, y: 80, width: 860, height: 474, scale: 1.0, maximized: false };
        let r = restored(saved, 1.5, (870, 600), WORK);
        assert_eq!((r.width(), r.height()), (1290, 711));
        let small = restored(MainWindow { width: 100, height: 100, ..saved }, 1.0, (580, 400), WORK);
        assert_eq!((small.width(), small.height()), (580, 400));
    }

    #[test]
    fn default_window_is_the_designed_size_at_any_scale() {
        let r = default_rect(860.0, 1.0, 1.0, (0, 0));
        assert_eq!((r.width(), r.height()), (860, 474));
        let r = default_rect(860.0, 1.0, 1.5, (0, 0));
        assert_eq!((r.width(), r.height()), (1290, 711));
        let r = default_rect(860.0, 1.25, 1.0, (14, 7));
        assert_eq!((r.width(), r.height()), (1089, 600));
    }

    #[test]
    fn curtain_frames_start_folded_and_end_at_rest() {
        let at = Rect { left: 10, top: 100, right: 870, bottom: 574 };
        assert_eq!(unfold(at, 40, 10, 0.0), Rect { left: 10, top: 90, right: 870, bottom: 130 });
        assert_eq!(unfold(at, 40, 10, 1.0), at);
        assert_eq!(fold(at, at, 40, 8, 0.0), at);
        assert_eq!(fold(at, at, 40, 8, 1.0), Rect { left: 10, top: 92, right: 870, bottom: 132 });
    }

    #[test]
    fn widening_keeps_the_left_edge_until_the_screen_ends() {
        let base = Rect { left: 100, top: 50, right: 760, bottom: 524 };
        assert_eq!(widened(base, 200, WORK), Rect { left: 100, top: 50, right: 960, bottom: 524 });
        let at_edge = Rect { left: 1200, top: 50, right: 1860, bottom: 524 };
        assert_eq!(widened(at_edge, 200, WORK), Rect { left: 1060, top: 50, right: 1920, bottom: 524 });
        assert_eq!(widened(base, -200, WORK), Rect { left: 100, top: 50, right: 560, bottom: 524 });
    }
}
