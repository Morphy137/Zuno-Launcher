//! What changed between two refreshes that is worth a toast: CI failing on my PR, a review
//! requested, changes requested, an approval, a merge. The first refresh after start only records.

use super::model::{Ci, Pr, Review, Snapshot};
use crate::widgets::{GithubSettings, quiet::is_quiet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    CiFailed,
    ReviewRequested,
    ChangesRequested,
    Approved,
    Merged,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub kind: Kind,
    pub number: u32,
    pub title: String,
    pub repo: String,
    pub url: String,
    /// Who asked (a review request): the author.
    pub who: String,
}

fn event(kind: Kind, pr: &Pr) -> Event {
    Event {
        kind,
        number: pr.number,
        title: pr.title.clone(),
        repo: pr.repo.clone(),
        url: pr.url.clone(),
        who: pr.author.clone(),
    }
}

fn approved(review: Review) -> bool {
    matches!(review, Review::Approved | Review::Ready)
}

/// Events of the change from `previous` to `next` the settings ask for, none during quiet hours.
pub fn events(previous: &Snapshot, next: &Snapshot, settings: &GithubSettings, minute: u16) -> Vec<Event> {
    if is_quiet(settings.quiet, minute) {
        return Vec::new();
    }
    let mut out = Vec::new();
    if settings.notify_review_requested {
        out.extend(
            next.reviews
                .iter()
                .filter(|pr| previous.reviews.iter().all(|p| p.id != pr.id))
                .map(|pr| event(Kind::ReviewRequested, pr)),
        );
    }
    for pr in &next.mine {
        // Only changes of a pull request seen before count: one the user just opened is not news.
        let Some(before) = previous.mine.iter().find(|p| p.id == pr.id) else { continue };
        if settings.notify_ci_fails && pr.ci == Ci::Failing && before.ci != Ci::Failing {
            out.push(event(Kind::CiFailed, pr));
        }
        if settings.notify_changes_requested
            && pr.review == Review::ChangesRequested
            && before.review != Review::ChangesRequested
        {
            out.push(event(Kind::ChangesRequested, pr));
        }
        if settings.notify_approved && approved(pr.review) && !approved(before.review) {
            out.push(event(Kind::Approved, pr));
        }
    }
    if settings.notify_merged {
        out.extend(next.merged.iter().filter(|m| previous.merged.iter().all(|p| p.id != m.id)).map(|m| Event {
            kind: Kind::Merged,
            number: m.number,
            title: m.title.clone(),
            repo: m.repo.clone(),
            url: m.url.clone(),
            who: String::new(),
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::model::Merged;

    fn pr(id: &str, ci: Ci, review: Review) -> Pr {
        Pr { id: id.into(), number: 1, title: id.into(), repo: "a/b".into(), ci, review, ..Pr::default() }
    }

    fn snapshot(reviews: Vec<Pr>, mine: Vec<Pr>) -> Snapshot {
        Snapshot { reviews, mine, ..Snapshot::default() }
    }

    #[test]
    fn each_change_gives_its_event_once() {
        let settings = GithubSettings { notify_merged: true, quiet: None, ..GithubSettings::default() };
        let before = snapshot(
            vec![pr("r1", Ci::None, Review::Waiting)],
            vec![pr("m1", Ci::Running, Review::Waiting), pr("m2", Ci::Passing, Review::Waiting)],
        );
        let mut after = snapshot(
            vec![pr("r1", Ci::None, Review::Waiting), pr("r2", Ci::None, Review::Waiting)],
            vec![
                pr("m1", Ci::Failing, Review::ChangesRequested),
                pr("m2", Ci::Passing, Review::Ready),
                pr("m3", Ci::Failing, Review::Waiting),
            ],
        );
        after.merged.push(Merged { id: "g".into(), number: 9, ..Merged::default() });
        let kinds: Vec<(Kind, String)> =
            events(&before, &after, &settings, 600).into_iter().map(|e| (e.kind, e.title)).collect();
        assert_eq!(
            kinds,
            [
                (Kind::ReviewRequested, "r2".into()),
                (Kind::CiFailed, "m1".into()),
                (Kind::ChangesRequested, "m1".into()),
                (Kind::Approved, "m2".into()),
                (Kind::Merged, String::new()),
            ]
        );
        assert!(events(&after, &after, &settings, 600).is_empty(), "nothing changed, nothing to say");
    }

    #[test]
    fn switched_off_options_and_quiet_hours_stay_silent() {
        let before = snapshot(vec![], vec![pr("m1", Ci::Running, Review::Waiting)]);
        let after = snapshot(vec![pr("r1", Ci::None, Review::Waiting)], vec![pr("m1", Ci::Failing, Review::Waiting)]);
        let off = GithubSettings {
            notify_ci_fails: false,
            notify_review_requested: false,
            quiet: None,
            ..GithubSettings::default()
        };
        assert!(events(&before, &after, &off, 0).is_empty());
        let night = GithubSettings {
            quiet: Some(crate::widgets::QuietHours { start: 22 * 60, end: 8 * 60 }),
            ..GithubSettings::default()
        };
        assert!(events(&before, &after, &night, 23 * 60).is_empty());
        assert_eq!(events(&before, &after, &night, 9 * 60).len(), 2);
    }
}
