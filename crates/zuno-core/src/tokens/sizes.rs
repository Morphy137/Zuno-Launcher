//! Fixed component sizes and the layout values every widget surface shares, logical px.
//!
//! Owner rule: no component resizes with its content. Sizes are fixed (per widget size or per
//! setting) and content adapts to them (truncates with an ellipsis); only the dock bar grows,
//! with the number of wells. A value used by more than one component lives here, once.

use super::{Rgba, Shadow};

/// Height of a dock well.
pub const WELL_HEIGHT: f32 = 34.0;
/// Standard outer horizontal padding inside a dock well.
pub const WELL_PAD_X: f32 = 8.0;
/// Compact outer horizontal padding for icon-leading dock wells.
pub const WELL_PAD_COMPACT: f32 = 7.0;
/// Standard horizontal gap between sections inside a dock well.
pub const WELL_GAP: f32 = 7.0;
/// Tight horizontal gap between sections inside a dock well.
pub const WELL_GAP_TIGHT: f32 = 6.0;

/// Fixed icon-stack slot shared by multi-icon dock wells (Open apps, Agent usage): constant
/// 42 px width holding up to 3 icons whose size adapts to the count (1 → 26 px, 2 → 23 px,
/// 3 → 20 px) with an opaque cutout ring when overlapping.
pub mod well_stack {
    pub const WIDTH: f32 = 42.0;
    pub const MAX: usize = 3;
    pub const RING: f32 = 2.0;

    /// Icon side length, horizontal step between icons, and left inset inside [`WIDTH`].
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Layout {
        pub icon: f32,
        pub step: f32,
        pub start_x: f32,
    }

    pub const fn layout(count: usize) -> Layout {
        match count {
            0 | 1 => Layout { icon: 26.0, step: 0.0, start_x: (WIDTH - 26.0) / 2.0 },
            2 => Layout { icon: 23.0, step: 13.0, start_x: (WIDTH - (23.0 + 13.0)) / 2.0 },
            _ => Layout { icon: 20.0, step: 11.0, start_x: 0.0 },
        }
    }
}

/// A tile of the folded widgets panel (the rail): every tile is this square.
pub const RAIL_TILE: f32 = 48.0;

/// Previews under the dock wells: the shared card every kind's content sits in.
pub mod preview {
    /// Width of the narrow previews (Music, Focus, Discord, GitHub, Service status).
    pub const NARROW: f32 = 260.0;
    /// Width of the regular previews (lists, calendars, usage, actions).
    pub const REGULAR: f32 = 300.0;
    /// Inside padding of the card.
    pub const PAD: f32 = 12.0;
    /// Corner radius of the card.
    pub const RADIUS: f32 = 10.0;
    /// Height of the Agent usage preview, whatever the data: padding, header, hours, two rows of
    /// models, the token mix and the gaps between them.
    pub const USAGE_HEIGHT: f32 = 205.0;
}

/// Gap between the dock and what opens under it (previews, the app card, the capsule label).
pub const POPUP_GAP: f32 = 8.0;

/// Popups under the dock keep this far from the screen edges.
pub const SCREEN_MARGIN: f32 = 8.0;

/// A count or short value badge on an icon: fixed height, a minimum and a maximum width.
pub mod badge {
    pub const HEIGHT: f32 = 16.0;
    pub const MIN_WIDTH: f32 = 16.0;
    pub const MAX_WIDTH: f32 = 30.0;
    /// Counts above this show as `99+`.
    pub const MAX_COUNT: usize = 99;
}

/// A drop shadow's height above what it falls on: offset and CSS blur.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elevation {
    pub y: f32,
    pub blur: f32,
}

impl Elevation {
    /// A dock preview card.
    pub const PREVIEW: Self = Self { y: 10.0, blur: 28.0 };
    /// The dock's app card (T5).
    pub const APP_CARD: Self = Self { y: 12.0, blur: 28.0 };
    /// The dock's capsule label (T3).
    pub const CAPSULE: Self = Self { y: 6.0, blur: 16.0 };
    /// A widget card on the desktop.
    pub const DESKTOP: Self = Self { y: 4.0, blur: 12.0 };
    /// A widget card lifted while it is dragged in the panel.
    pub const LIFTED: Self = Self { y: 10.0, blur: 16.0 };

    pub const fn shadow(self, color: Rgba) -> Shadow {
        Shadow::new(0.0, self.y, self.blur, color)
    }
}

/// `n` as a badge text: `99+` past [`badge::MAX_COUNT`].
pub fn badge_count(n: usize) -> String {
    if n > badge::MAX_COUNT { format!("{}+", badge::MAX_COUNT) } else { n.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badge_counts_cap() {
        assert_eq!(badge_count(7), "7");
        assert_eq!(badge_count(99), "99");
        assert_eq!(badge_count(100), "99+");
    }

    #[test]
    fn elevations_are_plain_drop_shadows() {
        let s = Elevation::PREVIEW.shadow(Rgba::TRANSPARENT);
        assert_eq!((s.x, s.y, s.blur, s.spread, s.inset), (0.0, 10.0, 28.0, 0.0, false));
    }

    #[test]
    fn well_stack_layout_adapts_within_fixed_width() {
        let one = well_stack::layout(1);
        let two = well_stack::layout(2);
        let three = well_stack::layout(3);
        assert_eq!(well_stack::layout(0), one);
        assert_eq!(well_stack::layout(5), three);
        assert!(one.icon > two.icon && two.icon > three.icon);
        assert_eq!((one.icon, one.start_x), (26.0, 8.0));
        assert_eq!((two.icon, two.step, two.start_x), (23.0, 13.0, 3.0));
        assert_eq!((three.icon, three.step, three.start_x), (20.0, 11.0, 0.0));
        assert_eq!(two.start_x * 2.0 + two.icon + two.step, well_stack::WIDTH);
        assert_eq!(three.icon + 2.0 * three.step, well_stack::WIDTH);
    }
}
