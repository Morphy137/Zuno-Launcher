//! Recorded-shape answers of the GitHub API, for tests and for screenshots of the widget without
//! an account (a debug build with `ZUNO_GITHUB_FIXTURE=1`). Times are relative to `now`
//! (`@AGO:<seconds>@`), so "3 h ago" stays 3 h ago. They go through the same parsers as real
//! answers.

use super::{
    api,
    model::{CheckState, Ci, Extras, Pr, Review, Run, Snapshot},
};
use crate::{
    net::{
        http::Response,
        time::{DAY, date_of},
    },
    widgets::GithubSettings,
};

const PULLS: &str = r#"{ "data": {
  "viewer": { "login": "octo-dev" },
  "review": { "nodes": [
    { "id": "R1", "number": 142, "title": "Dock clamp on resize", "url": "https://github.com/octo-dev/zuno-launcher/pull/142",
      "isDraft": false, "createdAt": "@AGO:7200@", "updatedAt": "@AGO:7000@", "additions": 86, "deletions": 12, "headRefName": "fix/dock-clamp",
      "mergeable": "MERGEABLE", "reviewDecision": "REVIEW_REQUIRED", "author": { "login": "ana" },
      "repository": { "nameWithOwner": "octo-dev/zuno-launcher" }, "comments": { "totalCount": 4 }, "reviewRequests": { "totalCount": 1 },
      "latestReviews": { "nodes": [] }, "commits": { "nodes": [] } },
    { "id": "R2", "number": 139, "title": "Add tooltip delay", "url": "https://github.com/octo-dev/zuno-launcher/pull/139",
      "isDraft": false, "createdAt": "@AGO:86400@", "updatedAt": "@AGO:80000@", "additions": 24, "deletions": 3, "headRefName": "feature/tooltip-delay",
      "mergeable": "MERGEABLE", "reviewDecision": "REVIEW_REQUIRED", "author": { "login": "jun" },
      "repository": { "nameWithOwner": "octo-dev/zuno-launcher" }, "comments": { "totalCount": 1 }, "reviewRequests": { "totalCount": 1 },
      "latestReviews": { "nodes": [] }, "commits": { "nodes": [] } }
  ] },
  "mine": { "nodes": [
    { "id": "M1", "number": 144, "title": "Widget registry v2", "url": "https://github.com/octo-dev/zuno-launcher/pull/144", "isDraft": false,
      "createdAt": "@AGO:20000@", "updatedAt": "@AGO:10800@", "additions": 310, "deletions": 40, "headRefName": "feature/widget-registry",
      "mergeable": "MERGEABLE", "reviewDecision": "CHANGES_REQUESTED", "author": { "login": "octo-dev" },
      "repository": { "nameWithOwner": "octo-dev/zuno-launcher" }, "comments": { "totalCount": 2 }, "reviewRequests": { "totalCount": 0 },
      "latestReviews": { "nodes": [ { "state": "CHANGES_REQUESTED", "author": { "login": "ana" } } ] },
      "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "FAILURE", "contexts": { "nodes": [
        { "__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:10900@", "completedAt": "@AGO:10828@" },
        { "__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:10828@", "completedAt": "@AGO:10804@" },
        { "__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "FAILURE", "startedAt": "@AGO:10804@", "completedAt": "@AGO:10681@", "title": "2 tests failed in registry.rs", "summary": "x" },
        { "__typename": "CheckRun", "name": "deploy", "status": "QUEUED", "conclusion": null }
      ] } } } } ] } },
    { "id": "M2", "number": 148, "title": "Focus scenes", "url": "https://github.com/octo-dev/zuno-launcher/pull/148", "isDraft": false,
      "createdAt": "@AGO:9000@", "updatedAt": "@AGO:2400@", "additions": 120, "deletions": 30, "headRefName": "feature/focus-scenes",
      "mergeable": "MERGEABLE", "reviewDecision": "REVIEW_REQUIRED", "author": { "login": "octo-dev" },
      "repository": { "nameWithOwner": "octo-dev/zuno-launcher" }, "comments": { "totalCount": 0 }, "reviewRequests": { "totalCount": 1 },
      "latestReviews": { "nodes": [ { "state": "APPROVED", "author": { "login": "ana" } } ] },
      "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "PENDING", "contexts": { "nodes": [
        { "__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:2300@", "completedAt": "@AGO:2240@" },
        { "__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:2240@", "completedAt": "@AGO:2220@" },
        { "__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:2220@", "completedAt": "@AGO:2100@" },
        { "__typename": "CheckRun", "name": "deploy", "status": "IN_PROGRESS", "conclusion": null, "startedAt": "@AGO:2100@" }
      ] } } } } ] } },
    { "id": "M3", "number": 150, "title": "Docs: decisions refresh", "url": "https://github.com/octo-dev/zuno-docs/pull/150", "isDraft": false,
      "createdAt": "@AGO:90000@", "updatedAt": "@AGO:86400@", "additions": 20, "deletions": 3, "headRefName": "docs/decisions",
      "mergeable": "MERGEABLE", "reviewDecision": "APPROVED", "author": { "login": "octo-dev" },
      "repository": { "nameWithOwner": "octo-dev/zuno-docs" }, "comments": { "totalCount": 0 }, "reviewRequests": { "totalCount": 0 },
      "latestReviews": { "nodes": [ { "state": "APPROVED", "author": { "login": "ana" } } ] },
      "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "SUCCESS", "contexts": { "nodes": [
        { "__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:86000@", "completedAt": "@AGO:85940@" },
        { "__typename": "CheckRun", "name": "lint", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:85940@", "completedAt": "@AGO:85920@" },
        { "__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "@AGO:85920@", "completedAt": "@AGO:85800@" }
      ] } } } } ] } }
  ] },
  "merged": { "nodes": [] },
  "issues": { "issueCount": 4 }
} }"#;

const RUNS: &str = r#"{ "workflow_runs": [
  { "id": 9001, "display_title": "Widget registry v2", "path": ".github/workflows/ci.yml", "head_branch": "feature/widget-registry",
    "status": "completed", "conclusion": "failure", "created_at": "@AGO:10900@", "html_url": "https://github.com/octo-dev/zuno-launcher/actions/runs/9001" }
] }"#;

const JOBS: &str = r#"{ "jobs": [
  { "name": "build", "status": "completed", "conclusion": "success", "started_at": "@AGO:10900@", "completed_at": "@AGO:10828@", "steps": [] },
  { "name": "lint", "status": "completed", "conclusion": "success", "started_at": "@AGO:10828@", "completed_at": "@AGO:10804@", "steps": [] },
  { "name": "test", "status": "completed", "conclusion": "failure", "started_at": "@AGO:10804@", "completed_at": "@AGO:10681@", "steps": [ { "name": "cargo test", "conclusion": "failure" } ] },
  { "name": "deploy", "status": "queued", "conclusion": null, "started_at": null, "completed_at": null }
] }"#;

/// `YYYY-MM-DDThh:mm:ssZ` of unix seconds.
fn stamp(unix: i64) -> String {
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        date_of(unix.div_euclid(DAY)),
        unix.rem_euclid(DAY) / 3600,
        unix.rem_euclid(3600) / 60,
        unix.rem_euclid(60)
    )
}

/// Replaces every `@AGO:<seconds>@` with the timestamp that long before `now`.
fn dated(text: &str, now: i64) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("@AGO:") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 5..];
        let Some(end) = after.find('@') else { break };
        let secs: i64 = after[..end].parse().unwrap_or(0);
        out.push_str(&stamp(now - secs));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn ok(body: String) -> Response {
    Response { status: 200, headers: Vec::new(), body: body.into_bytes() }
}

/// The calendar answer: a year of days with a streak of 14 ending today and 312 contributions.
fn slow(now: i64) -> String {
    let today = now.div_euclid(DAY);
    let mut days = Vec::new();
    let mut total = 0u32;
    for back in (0..364).rev() {
        let day = today - back;
        // A deterministic scatter, busier on weekdays, with a run of 14 days up to today.
        let noise = ((day * 2_654_435_761).rem_euclid(97)) as u32;
        let mut count = if noise < 40 { 0 } else { 1 + noise % 6 };
        if back < 14 {
            count = count.max(1 + (day.rem_euclid(5)) as u32);
        } else if back == 14 {
            count = 0;
        }
        total += count;
        days.push(format!(r#"{{ "date": "{}", "contributionCount": {count} }}"#, date_of(day)));
    }
    let weeks: Vec<String> =
        days.chunks(7).map(|week| format!(r#"{{ "contributionDays": [{}] }}"#, week.join(","))).collect();
    format!(
        r#"{{ "data": {{ "viewer": {{
          "repositories": {{ "nodes": [
            {{ "nameWithOwner": "octo-dev/zuno-launcher", "pushedAt": "{}", "primaryLanguage": {{ "name": "Rust" }} }},
            {{ "nameWithOwner": "octo-dev/zuno-docs", "pushedAt": "{}", "primaryLanguage": {{ "name": "Markdown" }} }},
            {{ "nameWithOwner": "octo-dev/agent-sync", "pushedAt": "{}", "primaryLanguage": {{ "name": "TypeScript" }} }},
            {{ "nameWithOwner": "octo-dev/dotfiles", "pushedAt": "{}", "primaryLanguage": {{ "name": "Shell" }} }},
            {{ "nameWithOwner": "octo-dev/playground", "pushedAt": "{}", "primaryLanguage": {{ "name": "Python" }} }} ] }},
          "repositoriesContributedTo": {{ "nodes": [] }},
          "contributionsCollection": {{ "contributionCalendar": {{ "totalContributions": {total}, "weeks": [{}] }} }} }} }} }}"#,
        stamp(now - 10_800),
        stamp(now - DAY),
        stamp(now - 2 * DAY),
        stamp(now - 14 * DAY),
        stamp(now - 30 * DAY),
        weeks.join(",")
    )
}

/// Everything a refresh gives, built from the recorded answers.
pub fn load(now: i64, settings: &GithubSettings) -> (Snapshot, Extras, Option<Run>) {
    let snapshot = api::parse_pulls(&ok(dated(PULLS, now)), settings, now).expect("fixture pulls parse");
    let extras = api::parse_slow(&ok(slow(now)), now).expect("fixture calendar parses");
    let heads = api::parse_runs(dated(RUNS, now).as_bytes()).expect("fixture runs parse");
    let jobs = api::parse_jobs(dated(JOBS, now).as_bytes()).expect("fixture jobs parse");
    let run =
        api::latest_run(&heads, &settings.workflow).map(|head| api::assemble_run("octo-dev/zuno-launcher", head, jobs));
    (snapshot, extras, run)
}

/// [`load`] a while later: a review done and another asked, the failing pull request fixed and the
/// run almost over. For looking at how the surfaces move.
pub fn load_later(now: i64, settings: &GithubSettings) -> (Snapshot, Extras, Option<Run>) {
    let (mut snapshot, extras, mut run) = load(now, settings);
    if let Some(done) = snapshot.reviews.pop() {
        let asked = Pr {
            id: "R3".into(),
            number: 151,
            title: "Snap widgets to the grid".into(),
            url: "https://github.com/octo-dev/zuno-launcher/pull/151".into(),
            author: "mira".into(),
            updated: now - 40,
            ..done
        };
        snapshot.reviews.insert(0, asked.clone());
        snapshot.reviews.push(Pr { id: "R4".into(), number: 152, author: "leo".into(), ..asked });
    }
    if let Some(pr) = snapshot.mine.iter_mut().find(|p| p.id == "M1") {
        (pr.ci, pr.review, pr.updated) = (Ci::Passing, Review::Approved, now - 30);
        pr.checks.iter_mut().for_each(|c| c.state = CheckState::Passed);
    }
    snapshot.mine.rotate_left(1);
    snapshot.issues += 1;
    if let Some(run) = &mut run {
        run.state = CheckState::Running;
        for job in &mut run.jobs {
            let running = job.name == "deploy";
            (job.state, job.detail) = (if running { CheckState::Running } else { CheckState::Passed }, String::new());
        }
    }
    (snapshot, extras, run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::streak;

    #[test]
    fn the_fixtures_match_the_designed_numbers() {
        let now = 1_797_000_000;
        let (snapshot, extras, run) = load(now, &GithubSettings::default());
        assert_eq!((snapshot.reviews.len(), snapshot.mine.len(), snapshot.issues), (2, 3, 4));
        assert_eq!(snapshot.ci_counts(), (1, 1, 1));
        assert_eq!(snapshot.mine[0].review, Review::ChangesRequested);
        assert_eq!(snapshot.mine[1].review, Review::Partial { approved: 1, total: 2 });
        assert_eq!((snapshot.mine[2].ci, snapshot.mine[2].review), (Ci::Passing, Review::Ready));
        assert_eq!(snapshot.reviews[0].updated, now - 7000);
        let run = run.unwrap();
        assert_eq!((run.workflow.as_str(), run.jobs.len()), ("ci.yml", 4));
        let graph = extras.graph.unwrap();
        assert_eq!(streak::current(&graph, now.div_euclid(DAY)), 14);
        assert!(graph.total > 200, "{}", graph.total);
        assert_eq!(extras.repos.len(), 5);
    }

    #[test]
    fn the_later_fixture_moves_on() {
        let settings = GithubSettings::default();
        let (before, _, _) = load(1_797_000_000, &settings);
        let (after, _, run) = load_later(1_797_000_120, &settings);
        assert_eq!((before.reviews.len(), after.reviews.len()), (2, 3));
        assert_eq!(after.ci_counts(), (2, 1, 0));
        assert_eq!(run.unwrap().state, CheckState::Running);
    }

    #[test]
    fn relative_times_are_substituted() {
        assert_eq!(dated("a @AGO:60@ b", 120), "a 1970-01-01T00:01:00Z b");
        assert_eq!(dated("no marks", 5), "no marks");
    }
}
