//! The dock's hover timing, fallback preview heights and entrance staggers, named once. Values
//! are the tuned ones: change them here, never as literals at the call sites. Layout values
//! shared with the hub and the widgets live in `zuno_core::tokens::sizes`.

use std::time::Duration;

/// The pointer's time to travel from a well (or a preview, a card) into what opens from it.
pub const LEAVE_GRACE_MS: u32 = 250;
/// The same for the Open apps preview and the Zuno actions flyout, whose wells are wider.
#[cfg_attr(not(any(feature = "open-apps", feature = "zuno-actions")), allow(dead_code))]
pub const WIDE_LEAVE_GRACE_MS: u32 = 300;
/// A hover label outlives its control this long, so it can glide to the next one.
pub const TIP_GRACE_MS: u32 = 140;

/// Resting this long on a well opens its preview. Discord, Agent usage, Game reminders,
/// Subscriptions, Agents, GitHub, Service status and Open apps open at once.
#[cfg_attr(not(feature = "media"), allow(dead_code))]
pub const MEDIA_OPEN_MS: u32 = 450;
#[cfg_attr(not(feature = "focus"), allow(dead_code))]
pub const FOCUS_OPEN_MS: u32 = 150;
#[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
pub const ACTIONS_OPEN_MS: u32 = 120;
/// Resting this long on a control shows its label.
pub const TOOLTIP_OPEN_MS: u32 = 100;
/// Resting this long on an app opens its app card (T5).
pub const APP_CARD_OPEN_MS: u32 = 900;

/// A preview card's open takes this many `fast` beats: a little longer than its close, so the
/// fade is seen from its first frames instead of landing almost opaque.
pub const PREVIEW_OPEN_BEATS: f32 = 1.2;
/// A preview card waits at most this long for the dock window to grow before it opens anyway.
pub const PREVIEW_ROOM_WAIT: Duration = Duration::from_millis(100);

/// Height of a measured preview before its first layout, unscaled px.
pub const FALLBACK_PREVIEW_H: f32 = 220.0;
/// The same for the Zuno actions flyout.
#[cfg_attr(not(feature = "zuno-actions"), allow(dead_code))]
pub const FALLBACK_ACTIONS_H: f32 = 170.0;

/// Entrance stagger of the controls after a reveal: app slots step by `APP_STEP` up to `MAX`,
/// then the parts follow left to right.
pub mod stagger {
    use super::Duration;

    pub const MAX: Duration = Duration::from_millis(130);
    pub const APP_STEP_MS: u64 = 22;
    pub const ADD_SLOT: Duration = Duration::from_millis(20);
    pub const RENEWAL: Duration = Duration::from_millis(60);
    pub const RUNNING: Duration = Duration::from_millis(70);
    /// Focus, Agent usage, Open apps, Discord, Game reminders, Agents, GitHub, Service status.
    pub const WELL: Duration = Duration::from_millis(75);
    pub const MEDIA: Duration = Duration::from_millis(80);
    pub const ACTIONS: Duration = Duration::from_millis(90);

    /// Stagger of app slot `i`.
    pub fn app(i: usize) -> Duration {
        Duration::from_millis(i as u64 * APP_STEP_MS).min(MAX)
    }
}
