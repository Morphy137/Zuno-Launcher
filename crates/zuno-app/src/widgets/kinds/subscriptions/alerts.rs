//! Charge reminders as Windows toasts (the shared helper). Armed only while a subscription asks
//! for one; it wakes at the next local midnight, in short stretches so a sleeping PC or a daylight
//! saving change is caught.

use std::time::Duration;

use zuno_core::widgets::{
    self, WidgetKind,
    subs::{money, remind},
};
use zuno_shell::gpui::{App, Global, Task};
use zuno_ui::i18n::{plural, t, t_with};

use crate::{state::Store, toast};

#[derive(Default)]
struct Alerts {
    next: Option<Task<()>>,
}

impl Global for Alerts {}

/// The longest stretch between date checks.
const DATE_CHECK: Duration = Duration::from_secs(5 * 60);

fn seconds_into_day() -> u64 {
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    u64::from(now.wHour) * 3600 + u64::from(now.wMinute) * 60 + u64::from(now.wSecond)
}

/// How long to wait before looking at the date again: until just past midnight, in stretches.
fn wait(into_day: u64) -> Duration {
    Duration::from_secs((86_400 - into_day.min(86_399) + 2).min(DATE_CHECK.as_secs()))
}

/// Called at start and after every config change.
pub fn sync(cx: &mut App) {
    let config = &Store::of(cx).config;
    let entries = config
        .widget_active(WidgetKind::Subscriptions)
        .then(|| config.subscriptions().map(|(e, _)| e.to_vec()))
        .flatten()
        .unwrap_or_default();
    if !entries.iter().any(|e| e.active() && e.remind.is_some()) {
        cx.default_global::<Alerts>().next = None;
        return;
    }
    let today = widgets::today();
    let mut sent = remind::Sent::load();
    let (due, changed) = remind::due(&entries, today, &mut sent);
    for item in &due {
        let when = if item.days <= 0 {
            t(cx, "widgets.subscriptions.today")
        } else {
            plural(cx, "subs.toast.inDays", item.days as u64, &[])
        };
        let body = t_with(
            cx,
            "subs.toast.body",
            &[("name", &item.name), ("when", &when), ("price", &money::format(item.price, &item.currency))],
        );
        if let Err(e) = toast::show(&t(cx, "widgets.subscriptions"), &body) {
            eprintln!("notification not shown: {e}");
        }
    }
    if changed {
        sent.save();
    }
    // Waking again is cheap, and does nothing when the date has not changed.
    let task = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(wait(seconds_into_day())).await;
            if widgets::today() != today {
                break;
            }
        }
        cx.update(sync);
    });
    cx.default_global::<Alerts>().next = Some(task);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_date_is_checked_in_short_stretches_and_just_after_midnight() {
        assert_eq!(wait(0), DATE_CHECK);
        assert_eq!(wait(86_400 - 100), Duration::from_secs(102));
        assert_eq!(wait(90_000), Duration::from_secs(3));
    }
}
