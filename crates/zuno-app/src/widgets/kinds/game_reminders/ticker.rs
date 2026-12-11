//! One timer for every surface that shows the widget: each draw asks for the next moment its text
//! or rotation changes, the earliest wins, and nothing is armed once no surface draws.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use zuno_shell::gpui::{App, Global, Task};

#[derive(Default)]
struct Ticker {
    at: Option<Instant>,
    task: Option<Task<()>>,
    /// Rotation instant a hovered surface is holding.
    held: HashMap<String, i64>,
    /// Game the desktop board is filtered to, per surface.
    filters: HashMap<String, String>,
}

impl Global for Ticker {}

/// Redraws the windows `seconds` from now.
pub fn wake_in(seconds: i64, cx: &mut App) {
    // A little late rather than early, so the second has turned when the surfaces look.
    let wait = Duration::from_secs(seconds.max(1) as u64) + Duration::from_millis(50);
    let at = Instant::now() + wait;
    let ticker = cx.default_global::<Ticker>();
    if ticker.at.is_some_and(|armed| armed > Instant::now() && armed <= at) {
        return;
    }
    ticker.at = Some(at);
    let task = cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(|cx| {
            cx.default_global::<Ticker>().at = None;
            cx.refresh_windows();
        });
    });
    cx.default_global::<Ticker>().task = Some(task);
}

/// The instant the rotation of surface `key` reads: frozen while `hold`, else `now`.
pub fn rotation_time(key: &str, hold: bool, now: i64, cx: &mut App) -> i64 {
    let held = &mut cx.default_global::<Ticker>().held;
    if hold {
        *held.entry(key.to_string()).or_insert(now)
    } else {
        held.remove(key);
        now
    }
}

pub fn filter(key: &str, cx: &mut App) -> Option<String> {
    cx.default_global::<Ticker>().filters.get(key).cloned()
}

pub fn set_filter(key: &str, game: Option<String>, cx: &mut App) {
    let filters = &mut cx.default_global::<Ticker>().filters;
    match game {
        Some(game) => filters.insert(key.to_string(), game),
        None => filters.remove(key),
    };
    cx.refresh_windows();
}
