//! Charge reminders: a subscription that asks to be announced `remind` days ahead is announced
//! once per charge, the first time that window is reached (a Zuno that was off announces it on
//! start). What was announced is kept across restarts so nothing repeats.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::Subscription;
use crate::widgets::Date;

/// A reminder to show now.
#[derive(Clone, Debug, PartialEq)]
pub struct Due {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub currency: String,
    pub date: Date,
    pub days: i64,
}

/// The charge date each subscription was last announced for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Sent(BTreeMap<String, Date>);

impl Sent {
    fn file() -> Option<std::path::PathBuf> {
        crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("subscription-reminders.json"))
    }

    pub fn load() -> Self {
        Self::file()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(file) = Self::file() else { return };
        let Ok(json) = serde_json::to_vec(self) else { return };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::fsutil::write_atomic(&file, &json);
    }
}

/// The reminders due on `today`, marked as sent; entries that no longer ask for one are forgotten.
/// Whether `sent` changed is in the second value.
pub fn due(entries: &[Subscription], today: Date, sent: &mut Sent) -> (Vec<Due>, bool) {
    let before = sent.clone();
    sent.0.retain(|id, _| entries.iter().any(|e| &e.id == id && e.active() && e.remind.is_some()));
    let mut out = Vec::new();
    for entry in entries.iter().filter(|e| e.active()) {
        let Some(ahead) = entry.remind else { continue };
        let next = entry.next_renewal(today);
        let days = next.ordinal() - today.ordinal();
        if days <= i64::from(ahead) && sent.0.get(&entry.id) != Some(&next) {
            sent.0.insert(entry.id.clone(), next);
            out.push(Due {
                id: entry.id.clone(),
                name: entry.name.clone(),
                price: entry.price,
                currency: entry.currency.clone(),
                date: next,
                days,
            });
        }
    }
    out.sort_by_key(|d| (d.date, d.name.to_lowercase()));
    let changed = *sent != before;
    (out, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Date {
        Date::parse(text).unwrap()
    }

    fn sub(id: &str, date: &str, remind: Option<u32>) -> Subscription {
        Subscription { id: id.into(), name: id.into(), remind, ..Subscription::blank(d(date)) }
    }

    #[test]
    fn a_charge_is_announced_once_when_its_window_opens() {
        let entries = [sub("a", "2026-12-13", Some(3)), sub("b", "2026-12-13", None)];
        let mut sent = Sent::default();
        assert!(due(&entries, d("2026-12-09"), &mut sent).0.is_empty());
        let (now, changed) = due(&entries, d("2026-12-10"), &mut sent);
        assert_eq!(now.iter().map(|x| (x.id.as_str(), x.days)).collect::<Vec<_>>(), [("a", 3)]);
        assert!(changed);
        // Not again the same day, nor the next one.
        assert!(due(&entries, d("2026-12-10"), &mut sent).0.is_empty());
        assert!(due(&entries, d("2026-12-11"), &mut sent).0.is_empty());
        // The next cycle announces again.
        assert_eq!(due(&entries, d("2027-01-10"), &mut sent).0.len(), 1);
    }

    #[test]
    fn a_zuno_that_was_off_announces_late_and_dropped_entries_are_forgotten() {
        let mut entries = vec![sub("a", "2026-12-13", Some(3))];
        let mut sent = Sent::default();
        assert_eq!(due(&entries, d("2026-12-12"), &mut sent).0.len(), 1);
        entries[0].paused = true;
        assert!(due(&entries, d("2026-12-13"), &mut sent).0.is_empty());
        assert_eq!(sent, Sent::default());
    }
}
