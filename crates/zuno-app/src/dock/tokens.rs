//! The dock's hover timing, show/hide beats and fallback preview heights, named once. Values
//! are the tuned ones: change them here, never as literals at the call sites. Layout values
//! shared with the hub and the widgets live in `zuno_core::tokens::sizes`.

use std::time::Duration;

use zuno_core::config::PreviewMode;

/// The pointer's time to travel from a well (or a preview, a card) into what opens from it.
pub const LEAVE_GRACE_MS: u32 = 250;
/// The same for the Open apps preview and the Zuno actions flyout, whose wells are wider.
#[cfg_attr(not(any(feature = "open-apps", feature = "zuno-actions")), allow(dead_code))]
pub const WIDE_LEAVE_GRACE_MS: u32 = 300;
/// A hover label outlives its control this long, so it can glide to the next one.
pub const TIP_GRACE_MS: u32 = 140;

/// Resting this long on a well opens its preview when no preview is already open.
pub const PREVIEW_FAST_MS: u32 = 120;
/// Default cold hover-intent delay (matches the Windows 11 taskbar preview delay).
pub const PREVIEW_NORMAL_MS: u32 = 400;
/// Resting this long on another well swaps the open preview to it; kept below [`LEAVE_GRACE_MS`]
/// so the open preview is still up when the swap happens.
pub const PREVIEW_SWITCH_FAST_MS: u32 = 80;
/// Resting this long on another well swaps the open preview to it; kept below [`LEAVE_GRACE_MS`]
/// so the open preview is still up when the swap happens.
pub const PREVIEW_SWITCH_NORMAL_MS: u32 = 150;
/// Resting this long on a control shows its label.
pub const TOOLTIP_OPEN_MS: u32 = 100;
/// Resting this long on an app opens its app card (T5).
pub const APP_CARD_OPEN_MS: u32 = 900;

/// Cold hover-intent delay in milliseconds for `mode`, or `None` in click-only mode.
pub fn preview_delay_ms(mode: PreviewMode) -> Option<u32> {
    match mode {
        PreviewMode::Fast => Some(PREVIEW_FAST_MS),
        PreviewMode::Normal => Some(PREVIEW_NORMAL_MS),
        PreviewMode::Click => None,
    }
}

/// Warm-switch hover delay in milliseconds for `mode`, or `None` in click-only mode.
pub fn preview_switch_delay_ms(mode: PreviewMode) -> Option<u32> {
    match mode {
        PreviewMode::Fast => Some(PREVIEW_SWITCH_FAST_MS),
        PreviewMode::Normal => Some(PREVIEW_SWITCH_NORMAL_MS),
        PreviewMode::Click => None,
    }
}

/// A preview card waits at most this long for the dock window to grow before it opens anyway.
pub const PREVIEW_ROOM_WAIT: Duration = Duration::from_millis(100);

/// The dock's show and hide. Lengths are beats of the theme's motion tokens, so reduced motion
/// shortens them (and takes the bounce away) and motion off makes them instant; the ms noted are
/// Frost's.
pub mod show {
    use super::super::motion::Spring;

    /// The capsule the dock grows out of: its body is this many dock heights wide and this
    /// fraction of the dock's height tall, at the dock's centre.
    pub const CAPSULE_WIDTH: f32 = 1.0;
    pub const CAPSULE_HEIGHT: f32 = 0.9;
    /// The stretch to the full width: `normal` × 0.9 (252 ms), passing it by 2 % of the way at
    /// half of it, back and settled at the end.
    pub const BEATS: f32 = 0.9;
    pub const SPRING: Spring = Spring::new(0.02, 0.5);
    /// The capsule fades in over `normal` × 0.25 (70 ms) as it appears.
    pub const FADE_IN_BEATS: f32 = 0.25;
    /// The content fades in from this fraction of the stretch, over one `fast` beat (190 ms).
    pub const CONTENT_FROM: f32 = 0.4;
    /// Hiding is the quick reverse without bounce: back to the capsule in `fast` × 1.05
    /// (200 ms); the content is gone by half of it and the surface fades out over the last part.
    pub const HIDE_BEATS: f32 = 1.05;
    pub const HIDE_CONTENT: f32 = 0.5;
    pub const HIDE_FADE_FROM: f32 = 0.55;
}

/// A preview card's open and close in `fast` beats (Frost: 190 ms), like [`show`].
pub mod preview {
    use super::super::motion::Spring;

    /// The dot a preview opens from, page px.
    pub const DOT: f32 = 9.0;
    /// The dot shows in `fast` × 0.2 (38 ms) just below the well.
    pub const DOT_FADE_BEATS: f32 = 0.2;
    /// It drops to the card's top in `fast` × 0.55 (105 ms), passing it by 8 % of the drop
    /// at 55 % of that and coming back.
    pub const DROP_BEATS: f32 = 0.55;
    pub const DROP_SPRING: Spring = Spring::new(0.08, 0.55);
    /// On the way back up (this far into the drop) it grows into the card in `fast` × 0.75 (142 ms),
    /// passing the card's size by 2 %: the whole open takes about 210 ms.
    pub const EXPAND_AT: f32 = 0.65;
    pub const EXPAND_BEATS: f32 = 0.75;
    pub const EXPAND_SPRING: Spring = Spring::new(0.02, 0.6);
    /// The content fades in over the open's last 40 %.
    pub const CONTENT_FROM: f32 = 0.6;
    /// Closing in `fast` × 0.75 (142 ms), no bounce: the content leaves in the first 35 %, the
    /// card shrinks to the dot in the first 60 %, which rises into the well from 45 % and fades
    /// out from 40 %.
    pub const CLOSE_BEATS: f32 = 0.75;
    pub const CLOSE_CONTENT: f32 = 0.35;
    pub const CLOSE_SHRINK: f32 = 0.6;
    pub const CLOSE_RISE_FROM: f32 = 0.45;
    pub const CLOSE_FADE_FROM: f32 = 0.4;
}

/// Height of a measured preview before its first layout, unscaled px.
pub const FALLBACK_PREVIEW_H: f32 = 220.0;
/// The same for the Zuno actions flyout.
#[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
pub const FALLBACK_ACTIONS_H: f32 = 170.0;
