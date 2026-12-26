//! Layout geometry (pure): a window's screen frame ⇄ a saved [`WindowLayout`], with DPI scaling
//! and the fallback to the primary monitor. All values are physical pixels (Per-Monitor-V2).

use crate::config::WindowLayout;

/// Screen rectangle in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Frame {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    /// Largest difference of any edge or size, to compare frames with a tolerance.
    pub fn max_delta(&self, other: &Frame) -> i32 {
        [self.x - other.x, self.y - other.y, self.width - other.width, self.height - other.height]
            .into_iter()
            .map(i32::abs)
            .max()
            .unwrap_or(0)
    }

    pub fn contains(&self, other: &Frame) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.width >= other.x + other.width
            && self.y + self.height >= other.y + other.height
    }

    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }
}

/// One connected monitor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Display {
    /// Stable id (`QueryDisplayConfig` target device path; the GDI name when that is unknown).
    pub id: String,
    pub primary: bool,
    pub bounds: Frame,
    /// Bounds minus the taskbar and app bars.
    pub work: Frame,
    pub dpi: u32,
    /// `HMONITOR` of this display; 0 outside Windows.
    pub handle: isize,
}

/// Where a saved layout lands on the current displays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// Index into the displays the layout was resolved against.
    pub display: usize,
    /// Visible frame in screen coordinates.
    pub frame: Frame,
    pub maximized: bool,
    /// The saved monitor is gone: the primary one was used instead.
    pub fallback: bool,
}

/// Displays in the order users number them: primary first, then left to right, top to bottom.
pub fn sort_displays(displays: &mut [Display]) {
    displays.sort_by_key(|d| (!d.primary, d.bounds.x, d.bounds.y));
}

/// Saves `frame` (the visible frame, screen coordinates) relative to `display`'s work area.
pub fn capture(frame: Frame, maximized: bool, display: &Display) -> WindowLayout {
    WindowLayout {
        monitor: display.id.clone(),
        dpi: display.dpi,
        x: frame.x - display.work.x,
        y: frame.y - display.work.y,
        width: frame.width,
        height: frame.height,
        maximized,
    }
}

/// Places a saved layout on the current displays: its own monitor when connected, else the
/// primary one; scaled when the DPI differs; kept inside the work area so it never lands
/// off-screen after a resolution or monitor change.
pub fn resolve(layout: &WindowLayout, displays: &[Display]) -> Option<Resolved> {
    let (index, fallback) = match displays.iter().position(|d| d.id.eq_ignore_ascii_case(&layout.monitor)) {
        Some(i) => (i, false),
        None => (displays.iter().position(|d| d.primary).unwrap_or(0), true),
    };
    let display = displays.get(index)?;
    let from = if layout.dpi == 0 { display.dpi } else { layout.dpi };
    let scale = |v: i32| scale(v, from, display.dpi);
    let work = display.work;
    let width = scale(layout.width).clamp(1, work.width.max(1));
    let height = scale(layout.height).clamp(1, work.height.max(1));
    let x = scale(layout.x).clamp(0, (work.width - width).max(0));
    let y = scale(layout.y).clamp(0, (work.height - height).max(0));
    Some(Resolved {
        display: index,
        frame: Frame::new(work.x + x, work.y + y, width, height),
        maximized: layout.maximized,
        fallback,
    })
}

/// `v` at `from` DPI expressed at `to` DPI, rounded half away from zero.
pub fn scale(v: i32, from: u32, to: u32) -> i32 {
    if from == to || from == 0 {
        return v;
    }
    (f64::from(v) * f64::from(to) / f64::from(from)).round() as i32
}

/// The display holding most of `frame` (its centre), else the primary one.
pub fn display_for(frame: Frame, displays: &[Display]) -> Option<usize> {
    let (cx, cy) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    displays
        .iter()
        .position(|d| d.bounds.contains_point(cx, cy))
        .or_else(|| displays.iter().position(|d| d.primary))
        .or((!displays.is_empty()).then_some(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1920×1080 primary at 100 % with a 48 px taskbar.
    fn primary() -> Display {
        Display {
            id: r"\\?\DISPLAY#AAA0001#1&1&0&UID1#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}".into(),
            primary: true,
            bounds: Frame::new(0, 0, 1920, 1080),
            work: Frame::new(0, 0, 1920, 1032),
            dpi: 96,
            handle: 1,
        }
    }

    /// 3840×2160 at 150 % left of the primary (negative coordinates).
    fn left_4k() -> Display {
        Display {
            id: r"\\?\DISPLAY#BBB0002#1&1&0&UID2#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}".into(),
            primary: false,
            bounds: Frame::new(-3840, -540, 3840, 2160),
            work: Frame::new(-3840, -540, 3840, 2088),
            dpi: 144,
            handle: 2,
        }
    }

    fn layout(monitor: &str, dpi: u32, x: i32, y: i32, width: i32, height: i32) -> WindowLayout {
        WindowLayout { monitor: monitor.into(), dpi, x, y, width, height, maximized: false }
    }

    #[test]
    fn capture_then_resolve_round_trips_on_the_same_display() {
        let displays = [primary(), left_4k()];
        let frame = Frame::new(-3000, -400, 1800, 1200);
        let saved = capture(frame, false, &displays[1]);
        assert_eq!((saved.x, saved.y, saved.dpi), (840, 140, 144));
        let back = resolve(&saved, &displays).unwrap();
        assert_eq!(back, Resolved { display: 1, frame, maximized: false, fallback: false });
    }

    #[test]
    fn scales_when_the_monitor_dpi_changed() {
        let mut d = primary();
        // Saved at 100 %, now at 150 % (2880×1620 physical work area).
        d.dpi = 144;
        d.work = Frame::new(0, 0, 2880, 1548);
        let r = resolve(&layout(&d.id, 96, 100, 50, 800, 600), std::slice::from_ref(&d)).unwrap();
        assert_eq!(r.frame, Frame::new(150, 75, 1200, 900));
        // 125 %.
        d.dpi = 120;
        let r = resolve(&layout(&d.id, 96, 100, 50, 800, 600), std::slice::from_ref(&d)).unwrap();
        assert_eq!(r.frame, Frame::new(125, 63, 1000, 750));
        // And back down: saved at 150 %, now 100 %.
        assert_eq!(scale(1201, 144, 96), 801);
        assert_eq!(scale(-15, 144, 96), -10);
    }

    #[test]
    fn missing_monitor_falls_back_to_the_primary_and_stays_on_screen() {
        let displays = [left_4k(), primary()];
        // Saved on a 150 % monitor that is no longer connected.
        let saved = layout("gone", 144, 2400, 1500, 1800, 1200);
        let r = resolve(&saved, &displays).unwrap();
        assert!(r.fallback);
        assert_eq!(r.display, 1);
        // Scaled to 96 DPI (1200×800 at 1600,1000), then pulled inside the 1920×1032 work area.
        assert_eq!(r.frame, Frame::new(720, 232, 1200, 800));
    }

    #[test]
    fn oversized_windows_shrink_to_the_work_area() {
        let r = resolve(&layout(&primary().id, 96, -20, -10, 2500, 1400), &[primary()]).unwrap();
        assert_eq!(r.frame, Frame::new(0, 0, 1920, 1032));
    }

    #[test]
    fn monitor_ids_compare_case_insensitively_and_unknown_dpi_means_native() {
        let id = primary().id.to_uppercase();
        let r = resolve(&layout(&id, 0, 10, 10, 300, 200), &[left_4k(), primary()]).unwrap();
        assert!(!r.fallback);
        assert_eq!(r.frame, Frame::new(10, 10, 300, 200));
    }

    #[test]
    fn maximized_keeps_its_restore_rect() {
        let mut saved = layout(&primary().id, 96, 40, 30, 1000, 700);
        saved.maximized = true;
        let r = resolve(&saved, &[primary()]).unwrap();
        assert!(r.maximized);
        assert_eq!(r.frame, Frame::new(40, 30, 1000, 700));
    }

    #[test]
    fn no_displays_resolves_to_nothing() {
        assert!(resolve(&layout("x", 96, 0, 0, 10, 10), &[]).is_none());
    }

    #[test]
    fn displays_sort_primary_first_then_left_to_right() {
        let mut list = vec![left_4k(), primary()];
        sort_displays(&mut list);
        assert!(list[0].primary);
        assert_eq!(display_for(Frame::new(-1000, 0, 400, 300), &list), Some(1));
        assert_eq!(display_for(Frame::new(9000, 0, 10, 10), &list), Some(0), "off-screen → primary");
    }
}
