//! Notifications: shows what is due and sleeps until the next one. Nothing is armed unless the
//! widget is placed and a reminder asks to be announced.

use std::time::Duration;

use zuno_core::widgets::{WidgetKind, games::engine};
use zuno_shell::gpui::{App, Global, Task};
use zuno_ui::i18n::{t, t_with};

use super::{clock, duration, edit};
use crate::state::Store;
use crate::toast;

#[derive(Default)]
struct Alerts {
    next: Option<Task<()>>,
}

impl Global for Alerts {}

/// A sleeping PC stops the timer, so a long wait is split.
const LONGEST_WAIT: i64 = 15 * 60;

/// Called at start and after every config change.
pub fn sync(cx: &mut App) {
    let clock = clock();
    let config = &Store::of(cx).config;
    let Some((due, next)) = config
        .widget_active(WidgetKind::GameReminders)
        .then(|| config.game_reminders().map(|data| engine::alerts(data, &clock)))
        .flatten()
    else {
        cx.default_global::<Alerts>().next = None;
        return;
    };
    for alert in &due {
        let left = alert.due - clock.now;
        let body = if left > 0 {
            t_with(cx, "games.toast.soon", &[("name", &alert.name), ("time", &duration(cx, left))])
        } else {
            t_with(cx, "games.toast.due", &[("name", &alert.name)])
        };
        let title =
            if alert.game_name.is_empty() { t(cx, "widgets.gameReminders") } else { alert.game_name.clone().into() };
        if let Err(e) = toast::show(&title, &body) {
            eprintln!("notification not shown: {e}");
        }
    }
    if !due.is_empty() {
        // The edit comes back here with nothing left to announce.
        edit(cx, |data| {
            let mut changed = false;
            for alert in &due {
                changed |= data.mark_notified(&alert.game, &alert.reminder, alert.due);
            }
            changed
        });
    }
    let task = next.map(|at| {
        let wait = Duration::from_secs((at - clock.now).clamp(1, LONGEST_WAIT) as u64);
        cx.spawn(async move |cx| {
            cx.background_executor().timer(wait).await;
            cx.update(sync);
        })
    });
    cx.default_global::<Alerts>().next = task;
}
