//! One timer for every surface that shows the widget: each draw asks for the next moment its text
//! or rotation changes, the earliest wins, and nothing is armed once no surface draws.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use zuno_core::widgets::{WidgetKind, games::engine};
use zuno_shell::gpui::{App, Global, Task};

use crate::widgets::live;

#[derive(Default)]
struct Ticker {
    at: Option<Instant>,
    task: Option<Task<()>>,
    /// Place in the rotation a hovered surface is holding.
    held: HashMap<String, usize>,
    /// Game the desktop board is filtered to, per surface.
    filters: HashMap<String, String>,
}

impl Global for Ticker {}

/// Redraws the surfaces that show the widget `seconds` from now.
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
            live::changed(WidgetKind::GameReminders, cx);
        });
    });
    cx.default_global::<Ticker>().task = Some(task);
}

/// Which of the `len` rotation entries surface `key` shows. While `hold`, its place is kept rather
/// than its time, so completing the shown reminder brings up the next one.
pub fn index(key: &str, hold: bool, len: usize, now: i64, seconds: u32, cx: &mut App) -> usize {
    let current = engine::rotation_index(len, now, seconds);
    let held = &mut cx.default_global::<Ticker>().held;
    if !hold {
        held.remove(key);
        return current;
    }
    let place = held.entry(key.to_string()).or_insert(current);
    *place %= len.max(1);
    *place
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
    live::changed(WidgetKind::GameReminders, cx);
}
