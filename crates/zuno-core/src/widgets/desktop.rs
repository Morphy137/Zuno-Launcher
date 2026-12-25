//! Desktop widgets: a widget dragged out of the panel lives on the desktop in its own window. The
//! config keeps where (per display, logical px from the display's top-left, so a DPI change keeps
//! the place), its size and whether it is locked. The widget's settings stay in the panel list
//! (`Config::widgets`), so a build that does not know desktop widgets simply shows it in the panel.
//!
//! Geometry is pure and in physical px (Per-Monitor-V2), like `placement::layout`.

use serde::{Deserialize, Deserializer, Serialize};

use super::WidgetKind;
use crate::placement::layout::{Display, Frame};

/// Card size preset of a desktop widget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WidgetSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// Height of a Small card in the hub panel and the gap between cards, logical px.
pub const PANEL_UNIT: f32 = 84.0;
pub const PANEL_GAP: f32 = 10.0;
/// Width of any card in the hub panel, logical px.
pub const PANEL_WIDTH: f32 = 239.0;

impl WidgetSize {
    pub const ALL: [WidgetSize; 3] = [WidgetSize::Small, WidgetSize::Medium, WidgetSize::Large];

    /// Card width of `kind`: its own presets when its card is not a panel card (Open apps' large
    /// card is a table and needs more room).
    pub fn width_for(self, kind: WidgetKind) -> f32 {
        match (kind, self) {
            (WidgetKind::OpenApps | WidgetKind::GameReminders, WidgetSize::Large) => 500.0,
            (WidgetKind::Subscriptions, WidgetSize::Small) => 240.0,
            (WidgetKind::Subscriptions, WidgetSize::Medium) => 460.0,
            (WidgetKind::Subscriptions, WidgetSize::Large) => 552.0,
            (WidgetKind::AgentUsage, WidgetSize::Small) => 260.0,
            (WidgetKind::AgentUsage, WidgetSize::Medium) => 500.0,
            (WidgetKind::AgentUsage, WidgetSize::Large) => 600.0,
            (WidgetKind::Agents, WidgetSize::Small) => 280.0,
            (WidgetKind::Agents, WidgetSize::Medium) => 364.0,
            (WidgetKind::Agents, WidgetSize::Large) => 440.0,
            // The designed card is 340 px; Small is the panel card and Large is 120 % of it.
            (WidgetKind::Discord, WidgetSize::Small) => 240.0,
            (WidgetKind::Discord, WidgetSize::Medium) => 340.0,
            (WidgetKind::Discord, WidgetSize::Large) => 408.0,
            (WidgetKind::Github, WidgetSize::Small) => 240.0,
            (WidgetKind::Github, WidgetSize::Medium) => 400.0,
            (WidgetKind::Github, WidgetSize::Large) => 520.0,
            _ => self.width(),
        }
    }

    /// Fixed card height of `kind` in logical px at 100 % interface size.
    pub fn height_for(self, kind: WidgetKind) -> f32 {
        match (kind, self) {
            (WidgetKind::Media, WidgetSize::Small) => 260.0,
            (WidgetKind::Media, WidgetSize::Medium) => 300.0,
            (WidgetKind::Media, WidgetSize::Large) => 374.0,
            (WidgetKind::RunningSets, WidgetSize::Small) => 132.0,
            (WidgetKind::RunningSets, WidgetSize::Medium) => 200.0,
            (WidgetKind::RunningSets, WidgetSize::Large) => 264.0,
            (WidgetKind::Subscriptions, WidgetSize::Small) => 224.0,
            (WidgetKind::Subscriptions, WidgetSize::Medium) => 480.0,
            (WidgetKind::Subscriptions, WidgetSize::Large) => 576.0,
            (WidgetKind::AgentUsage, WidgetSize::Small) => 224.0,
            (WidgetKind::AgentUsage, WidgetSize::Medium) => 600.0,
            (WidgetKind::AgentUsage, WidgetSize::Large) => 700.0,
            (WidgetKind::OpenApps, WidgetSize::Small) => 176.0,
            (WidgetKind::OpenApps, WidgetSize::Medium) => 236.0,
            (WidgetKind::OpenApps, WidgetSize::Large) => 480.0,
            (WidgetKind::Focus, WidgetSize::Small) => 168.0,
            (WidgetKind::Focus, WidgetSize::Medium) => 190.0,
            (WidgetKind::Focus, WidgetSize::Large) => 390.0,
            (WidgetKind::GameReminders, WidgetSize::Small) => 88.0,
            (WidgetKind::GameReminders, WidgetSize::Medium) => 204.0,
            (WidgetKind::GameReminders, WidgetSize::Large) => 480.0,
            (WidgetKind::ZunoActions, WidgetSize::Small) => 132.0,
            (WidgetKind::ZunoActions, WidgetSize::Medium) => 148.0,
            (WidgetKind::ZunoActions, WidgetSize::Large) => 232.0,
            (WidgetKind::Agents, WidgetSize::Small) => 260.0,
            (WidgetKind::Agents, WidgetSize::Medium) => 400.0,
            (WidgetKind::Agents, WidgetSize::Large) => 560.0,
            (WidgetKind::Discord, WidgetSize::Small) => 60.0,
            (WidgetKind::Discord, WidgetSize::Medium) => 340.0,
            (WidgetKind::Discord, WidgetSize::Large) => 408.0,
            (WidgetKind::Github, WidgetSize::Small) => 184.0,
            (WidgetKind::Github, WidgetSize::Medium) => 420.0,
            (WidgetKind::Github, WidgetSize::Large) => 640.0,
        }
    }

    /// Fixed card `(width, height)` of `kind` in logical px at 100 % interface size.
    pub fn size_for(self, kind: WidgetKind) -> (f32, f32) {
        (self.width_for(kind), self.height_for(kind))
    }

    /// Height of any card of this size in the hub panel, logical px at 100 % interface size. One
    /// unit is [`PANEL_UNIT`]; Medium and Large take the room of two and three Small cards with
    /// their gaps, so columns of different widgets line up.
    pub fn panel_height(self) -> f32 {
        let units = match self {
            WidgetSize::Small => 1.0,
            WidgetSize::Medium => 2.0,
            WidgetSize::Large => 3.0,
        };
        units * PANEL_UNIT + (units - 1.0) * PANEL_GAP
    }

    /// Card width in logical px at 100 % interface size (Medium is the panel's card width).
    pub fn width(self) -> f32 {
        match self {
            WidgetSize::Small => 208.0,
            WidgetSize::Medium => 240.0,
            WidgetSize::Large => 300.0,
        }
    }
}

/// One widget on the desktop. A kind appears at most once (it left the panel).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopWidget {
    pub kind: WidgetKind,
    /// `Display::id` of the display it was left on.
    #[serde(default)]
    pub display: String,
    /// Card top-left from the display's top-left, logical px of that display.
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub size: WidgetSize,
    #[serde(default)]
    pub locked: bool,
}

/// Reads the list skipping entries this build does not understand and duplicates of a kind.
pub(crate) fn lenient<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<DesktopWidget>, D::Error> {
    let raw = Vec::<serde_json::Value>::deserialize(deserializer)?;
    let mut out: Vec<DesktopWidget> = Vec::new();
    for value in raw {
        if let Ok(widget) = serde_json::from_value::<DesktopWidget>(value)
            && widget.x.is_finite()
            && widget.y.is_finite()
            && out.iter().all(|w| w.kind != widget.kind)
        {
            out.push(widget);
        }
    }
    Ok(out)
}

fn scale_of(display: &Display) -> f32 {
    if display.dpi == 0 { 1.0 } else { display.dpi as f32 / 96.0 }
}

/// The saved display, else the primary (first) one.
fn display_for<'a>(id: &str, displays: &'a [Display]) -> Option<&'a Display> {
    displays.iter().find(|d| d.id == id).or_else(|| displays.iter().find(|d| d.primary)).or(displays.first())
}

/// Moves `rect` the least so it lies inside `area` (top-left wins when it is larger).
pub fn clamp_into(rect: Frame, area: Frame) -> (i32, i32) {
    let x = rect.x.min(area.x + area.width - rect.width).max(area.x);
    let y = rect.y.min(area.y + area.height - rect.height).max(area.y);
    (x, y)
}

/// Physical top-left of a card of `size` (physical px) placed as saved, kept inside the work area
/// of its display (or of the primary one when that display is gone). Returns the display's scale.
pub fn resolve(widget: &DesktopWidget, size: (i32, i32), displays: &[Display]) -> Option<(i32, i32, f32)> {
    let display = display_for(&widget.display, displays)?;
    let scale = scale_of(display);
    let x = display.bounds.x + (widget.x * scale).round() as i32;
    let y = display.bounds.y + (widget.y * scale).round() as i32;
    let (x, y) = clamp_into(Frame::new(x, y, size.0, size.1), display.work);
    Some((x, y, scale))
}

/// The display a card at physical `rect` belongs to (the one holding its centre, else the
/// nearest) and its top-left there in logical px: what [`DesktopWidget`] saves.
pub fn locate(rect: Frame, displays: &[Display]) -> Option<(String, f32, f32)> {
    let (cx, cy) = (rect.x + rect.width / 2, rect.y + rect.height / 2);
    let distance = |f: &Frame| {
        let dx = (f.x - cx).max(cx - (f.x + f.width)).max(0);
        let dy = (f.y - cy).max(cy - (f.y + f.height)).max(0);
        i64::from(dx) * i64::from(dx) + i64::from(dy) * i64::from(dy)
    };
    let display = displays.iter().min_by_key(|d| distance(&d.bounds))?;
    let scale = scale_of(display);
    Some((display.id.clone(), (rect.x - display.bounds.x) as f32 / scale, (rect.y - display.bounds.y) as f32 / scale))
}

/// Gentle snapping while a card moves: within `threshold` px an edge lands `gap` px inside the
/// work area or `gap` px beside another widget, or lines up with that widget's edge. Physical px.
pub fn snap(rect: Frame, work: Frame, others: &[Frame], threshold: i32, gap: i32) -> (i32, i32) {
    let near = |a0: i32, a1: i32, b0: i32, b1: i32| a0 < b1 + threshold + gap && b0 < a1 + threshold + gap;
    let mut xs = vec![work.x + gap, work.x + work.width - gap - rect.width];
    let mut ys = vec![work.y + gap, work.y + work.height - gap - rect.height];
    for o in others {
        if near(rect.y, rect.y + rect.height, o.y, o.y + o.height) {
            xs.extend([o.x + o.width + gap, o.x - gap - rect.width, o.x, o.x + o.width - rect.width]);
        }
        if near(rect.x, rect.x + rect.width, o.x, o.x + o.width) {
            ys.extend([o.y + o.height + gap, o.y - gap - rect.height, o.y, o.y + o.height - rect.height]);
        }
    }
    let pick = |at: i32, candidates: &[i32]| {
        candidates.iter().copied().filter(|c| (c - at).abs() <= threshold).min_by_key(|c| (c - at).abs()).unwrap_or(at)
    };
    (pick(rect.x, &xs), pick(rect.y, &ys))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(id: &str, primary: bool, bounds: Frame, dpi: u32) -> Display {
        let work = Frame::new(bounds.x, bounds.y, bounds.width, bounds.height - 48);
        Display { id: id.into(), primary, bounds, work, dpi, handle: 0 }
    }

    fn widget(display: &str, x: f32, y: f32) -> DesktopWidget {
        DesktopWidget {
            kind: WidgetKind::Media,
            display: display.into(),
            x,
            y,
            size: WidgetSize::Medium,
            locked: false,
        }
    }

    #[test]
    fn positions_are_logical_per_display() {
        let displays = [
            display("a", true, Frame::new(0, 0, 1920, 1080), 96),
            display("b", false, Frame::new(1920, 0, 2560, 1440), 120),
        ];
        assert_eq!(resolve(&widget("b", 100.0, 40.0), (330, 200), &displays), Some((2045, 50, 1.25)));
        let (id, x, y) = locate(Frame::new(2045, 50, 330, 200), &displays).unwrap();
        assert_eq!((id.as_str(), x, y), ("b", 100.0, 40.0));
    }

    #[test]
    fn a_missing_display_falls_back_to_the_primary_and_stays_visible() {
        let displays = [display("a", true, Frame::new(0, 0, 1920, 1080), 96)];
        // Saved far right on a display that is gone: clamped inside the primary's work area.
        assert_eq!(resolve(&widget("gone", 2400.0, 1000.0), (264, 140), &displays), Some((1656, 892, 1.0)));
        assert_eq!(resolve(&widget("a", -50.0, 10.0), (264, 140), &displays), Some((0, 10, 1.0)));
        assert_eq!(resolve(&widget("a", 0.0, 0.0), (10, 10), &[]), None);
    }

    #[test]
    fn locate_takes_the_display_under_the_centre_or_the_nearest() {
        let displays = [
            display("a", true, Frame::new(0, 0, 1920, 1080), 96),
            display("b", false, Frame::new(1920, 0, 1920, 1080), 96),
        ];
        assert_eq!(locate(Frame::new(1900, 10, 100, 100), &displays).unwrap().0, "b");
        assert_eq!(locate(Frame::new(-500, 10, 100, 100), &displays).unwrap().0, "a");
    }

    #[test]
    fn snaps_to_work_area_edges_and_other_widgets() {
        let work = Frame::new(0, 0, 1920, 1032);
        // Near the left edge: lands 12 px inside.
        assert_eq!(snap(Frame::new(20, 300, 264, 140), work, &[], 16, 12), (12, 300));
        // Near the bottom edge.
        assert_eq!(snap(Frame::new(600, 875, 264, 140), work, &[], 16, 12), (600, 880));
        // Below another widget: stacks 12 px under it and lines up its left edge.
        let other = Frame::new(1600, 100, 264, 140);
        assert_eq!(snap(Frame::new(1590, 258, 264, 140), work, &[other], 16, 12), (1600, 252));
        // Far from everything: unchanged.
        assert_eq!(snap(Frame::new(800, 500, 264, 140), work, &[other], 16, 12), (800, 500));
        // A widget on another row does not pull horizontally.
        assert_eq!(snap(Frame::new(1590, 700, 264, 140), work, &[other], 16, 12), (1590, 700));
    }

    #[test]
    fn unknown_duplicate_or_broken_entries_are_skipped() {
        #[derive(Deserialize)]
        struct Holder {
            #[serde(deserialize_with = "lenient")]
            list: Vec<DesktopWidget>,
        }
        let json = r#"{ "list": [
            { "kind": "media", "display": "a", "x": 10, "y": 20 },
            { "kind": "weather", "x": 0, "y": 0 },
            { "kind": "media", "x": 1, "y": 1 },
            { "kind": "subscriptions", "x": 5, "y": 6, "size": "large", "locked": true, "future": 1 }
        ] }"#;
        let holder: Holder = serde_json::from_str(json).unwrap();
        assert_eq!(holder.list.len(), 2);
        assert_eq!(holder.list[0].size, WidgetSize::Medium);
        assert!(holder.list[1].locked && holder.list[1].size == WidgetSize::Large);
    }

    #[test]
    fn fixed_sizes_cover_every_kind_and_grow_monotonically() {
        for kind in WidgetKind::ALL {
            let small = WidgetSize::Small.size_for(kind);
            let medium = WidgetSize::Medium.size_for(kind);
            let large = WidgetSize::Large.size_for(kind);
            for (size, (w, h)) in [(WidgetSize::Small, small), (WidgetSize::Medium, medium), (WidgetSize::Large, large)]
            {
                assert!(w > 0.0 && h > 0.0, "{kind:?}/{size:?} must have positive dimensions, got ({w}, {h})");
                assert_eq!((w, h), (size.width_for(kind), size.height_for(kind)));
            }
            assert!(
                small.0 < medium.0 && medium.0 < large.0,
                "{kind:?} widths must grow: {small:?} {medium:?} {large:?}"
            );
            assert!(
                small.1 < medium.1 && medium.1 < large.1,
                "{kind:?} heights must grow: {small:?} {medium:?} {large:?}"
            );
        }
        assert_eq!(WidgetSize::Small.size_for(WidgetKind::Github), (240.0, 184.0));
        assert_eq!(WidgetSize::Large.size_for(WidgetKind::GameReminders), (500.0, 480.0));
    }
}
