//! GitHub's APIs as the widget uses them: one GraphQL query for the pull requests (so CI, reviews
//! and diff size arrive in a single request), a slower one for repositories and the contribution
//! calendar, and REST (with ETag revalidation) for workflow runs and their jobs. Everything here
//! builds requests or parses answers; sending is [`crate::net::http`].

use serde::Deserialize;
use serde_json::{Value, json};

use super::model::{Check, CheckState, Ci, Contributions, Extras, Merged, Pr, RepoInfo, Review, Run, Snapshot};
use crate::{
    net::{
        http::{Request, Response},
        time::{date_of, local_day, parse_iso8601, unix_now},
    },
    widgets::{Date, GithubSettings},
};

const API: &str = "https://api.github.com";

/// What went wrong with an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    /// `401`: the token is wrong, expired or revoked.
    Unauthorized,
    /// `403` / `429` with the allowance spent; see [`crate::net::backoff::rate_limited`].
    RateLimited,
    /// `403` otherwise: the token lacks a permission.
    Forbidden,
    /// Any other failing status.
    Status(u16),
    /// The body was not what the API documents; GraphQL's own errors come as text.
    Invalid(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Unauthorized => f.write_str("token rejected"),
            ApiError::RateLimited => f.write_str("rate limited"),
            ApiError::Forbidden => f.write_str("permission missing"),
            ApiError::Status(code) => write!(f, "status {code}"),
            ApiError::Invalid(why) => write!(f, "unexpected answer: {why}"),
        }
    }
}

/// A request with the headers every call carries.
fn authed(request: Request, token: &str) -> Request {
    request
        .header("Authorization", format!("Bearer {token}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "Zuno")
}

fn graphql(token: &str, query: &str, variables: Value) -> Request {
    let body = json!({ "query": query, "variables": variables }).to_string().into_bytes();
    authed(Request::post(format!("{API}/graphql"), body), token).header("Content-Type", "application/json")
}

/// Turns a failing status into its error; `Ok` for a success.
pub fn check(response: &Response) -> Result<(), ApiError> {
    match response.status {
        200..=299 => Ok(()),
        401 => Err(ApiError::Unauthorized),
        403 | 429 if response.rate_limit().is_some_and(|l| l.remaining == 0) || response.retry_after().is_some() => {
            Err(ApiError::RateLimited)
        }
        403 => Err(ApiError::Forbidden),
        code => Err(ApiError::Status(code)),
    }
}

// ---- Who -------------------------------------------------------------------------------------------

/// `GET /user`, to check a token and learn the login.
pub fn user_request(token: &str) -> Request {
    authed(Request::get(format!("{API}/user")), token)
}

pub fn parse_user(response: &Response) -> Result<String, ApiError> {
    check(response)?;
    let value: Value = serde_json::from_slice(&response.body).map_err(|e| ApiError::Invalid(e.to_string()))?;
    value["login"].as_str().map(str::to_string).ok_or_else(|| ApiError::Invalid("no login".into()))
}

// ---- Pull requests ----------------------------------------------------------------------------------

const PULLS_QUERY: &str = "
query($review: String!, $mine: String!, $merged: String!, $issues: String!) {
  viewer { login }
  review: search(query: $review, type: ISSUE, first: 25) { nodes { ...Pr } }
  mine: search(query: $mine, type: ISSUE, first: 25) { nodes { ...Pr } }
  merged: search(query: $merged, type: ISSUE, first: 10) { nodes { ... on PullRequest { id number title url repository { nameWithOwner } } } }
  issues: search(query: $issues, type: ISSUE, first: 1) { issueCount }
}
fragment Pr on PullRequest {
  id number title url isDraft createdAt updatedAt additions deletions headRefName
  mergeable reviewDecision
  author { login }
  repository { nameWithOwner }
  comments { totalCount }
  reviewRequests { totalCount }
  latestReviews(first: 20) { nodes { state author { login } } }
  commits(last: 1) { nodes { commit { statusCheckRollup { state contexts(first: 30) { nodes {
    __typename
    ... on CheckRun { name status conclusion startedAt completedAt title summary }
    ... on StatusContext { context state }
  } } } } } }
}";

/// The search strings of one refresh, following the settings.
pub fn searches(settings: &GithubSettings) -> [String; 4] {
    let who = if settings.direct_only { "user-review-requested:@me" } else { "review-requested:@me" };
    let drafts = |allowed: bool| if allowed { "" } else { " draft:false" };
    [
        format!("is:pr is:open archived:false {who}{} sort:updated-desc", drafts(settings.review_drafts)),
        format!("is:pr is:open archived:false author:@me{} sort:updated-desc", drafts(settings.mine_drafts)),
        "is:pr is:merged author:@me sort:updated-desc".to_string(),
        "is:issue is:open archived:false assignee:@me".to_string(),
    ]
}

/// The pages on GitHub that list what each counter counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pages {
    pub reviews: String,
    pub mine: String,
    pub failing: String,
    pub issues: String,
}

/// The same searches as a refresh, as pages of the website.
pub fn pages(settings: &GithubSettings) -> Pages {
    let [review, mine, _, issues] = searches(settings);
    let page = |list: &str, query: &str| {
        let query = query.replace(':', "%3A").replace('@', "%40").replace(' ', "+");
        format!("https://github.com/{list}?q={query}")
    };
    Pages {
        reviews: page("pulls", &review),
        failing: page("pulls", &format!("{mine} status:failure")),
        mine: page("pulls", &mine),
        issues: page("issues", &issues),
    }
}

pub fn pulls_request(token: &str, settings: &GithubSettings) -> Request {
    let [review, mine, merged, issues] = searches(settings);
    graphql(token, PULLS_QUERY, json!({ "review": review, "mine": mine, "merged": merged, "issues": issues }))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawPr {
    id: String,
    number: u32,
    title: String,
    url: String,
    is_draft: bool,
    created_at: String,
    updated_at: String,
    additions: u32,
    deletions: u32,
    head_ref_name: String,
    mergeable: String,
    review_decision: Option<String>,
    author: Option<Login>,
    repository: Repository,
    comments: Count,
    review_requests: Count,
    latest_reviews: Nodes<RawReview>,
    commits: Nodes<RawCommit>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Login {
    login: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Repository {
    name_with_owner: String,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Count {
    total_count: u32,
    issue_count: u32,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawReview {
    state: String,
    author: Option<Login>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawCommit {
    commit: RawCommitInner,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawCommitInner {
    status_check_rollup: Option<Rollup>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Rollup {
    state: String,
    contexts: Nodes<RawContext>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawContext {
    name: String,
    status: String,
    conclusion: Option<String>,
    started_at: Option<String>,
    completed_at: Option<String>,
    title: Option<String>,
    summary: Option<String>,
    context: String,
    state: String,
}

fn context_check(raw: RawContext) -> Check {
    if !raw.context.is_empty() {
        // A commit status: only its state, no times.
        let state = match raw.state.as_str() {
            "SUCCESS" => CheckState::Passed,
            "FAILURE" | "ERROR" => CheckState::Failed,
            _ => CheckState::Pending,
        };
        return Check { name: raw.context, state, ..Check::default() };
    }
    let state = match (raw.status.as_str(), raw.conclusion.as_deref().unwrap_or("")) {
        ("COMPLETED", "SUCCESS" | "NEUTRAL") => CheckState::Passed,
        ("COMPLETED", "SKIPPED") => CheckState::Skipped,
        ("COMPLETED", _) => CheckState::Failed,
        ("IN_PROGRESS", _) => CheckState::Running,
        _ => CheckState::Pending,
    };
    let times =
        (raw.started_at.as_deref().and_then(parse_iso8601), raw.completed_at.as_deref().and_then(parse_iso8601));
    let secs = match times {
        (Some(start), Some(end)) if end >= start => Some((end - start) as u64),
        _ => None,
    };
    let detail = if state == CheckState::Failed {
        failure_line(raw.title.as_deref(), raw.summary.as_deref(), &raw.name)
    } else {
        String::new()
    };
    Check { name: raw.name, state, secs, detail }
}

/// The reason a check failed on one line: its title, else its summary's first line, else its name.
fn failure_line(title: Option<&str>, summary: Option<&str>, name: &str) -> String {
    let first =
        |text: Option<&str>| text.and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty())).map(str::to_string);
    let line = first(title).or_else(|| first(summary)).unwrap_or_else(|| format!("{name} failed"));
    if line.chars().count() > 90 { format!("{}…", line.chars().take(89).collect::<String>()) } else { line }
}

fn pr_of(raw: RawPr) -> Pr {
    let rollup = raw.commits.nodes.into_iter().next().and_then(|c| c.commit.status_check_rollup);
    let (ci, checks) = match rollup {
        Some(rollup) => {
            let ci = match rollup.state.as_str() {
                "SUCCESS" => Ci::Passing,
                "FAILURE" | "ERROR" => Ci::Failing,
                "PENDING" | "EXPECTED" => Ci::Running,
                _ => Ci::None,
            };
            (ci, rollup.contexts.nodes.into_iter().map(context_check).collect())
        }
        None => (Ci::None, Vec::new()),
    };
    let author = raw.author.map(|a| a.login).unwrap_or_default();
    let approved = raw
        .latest_reviews
        .nodes
        .iter()
        .filter(|r| r.state == "APPROVED" && r.author.as_ref().is_none_or(|a| a.login != author))
        .count() as u32;
    let pending = raw.review_requests.total_count;
    let clear = matches!(ci, Ci::Passing | Ci::None) && raw.mergeable == "MERGEABLE" && !raw.is_draft;
    let review = match raw.review_decision.as_deref() {
        Some("CHANGES_REQUESTED") => Review::ChangesRequested,
        Some("APPROVED") if clear => Review::Ready,
        Some("APPROVED") => Review::Approved,
        // No review required: approved and clear, or nobody was asked and nothing is in the way.
        None if approved > 0 && clear => Review::Ready,
        None if approved == 0 && pending == 0 && clear => Review::Ready,
        _ if approved + pending > 0 => Review::Partial { approved, total: approved + pending },
        _ => Review::Waiting,
    };
    Pr {
        id: raw.id,
        number: raw.number,
        title: raw.title,
        url: raw.url,
        repo: raw.repository.name_with_owner,
        author,
        draft: raw.is_draft,
        created: parse_iso8601(&raw.created_at).unwrap_or(0),
        updated: parse_iso8601(&raw.updated_at).unwrap_or(0),
        additions: raw.additions,
        deletions: raw.deletions,
        branch: raw.head_ref_name,
        comments: raw.comments.total_count,
        ci,
        checks,
        review,
    }
}

/// The GraphQL envelope: its `errors` (when `data` is missing) become an error.
fn data(response: &Response) -> Result<Value, ApiError> {
    check(response)?;
    let mut value: Value = serde_json::from_slice(&response.body).map_err(|e| ApiError::Invalid(e.to_string()))?;
    match value.get_mut("data").map(Value::take) {
        Some(data) if !data.is_null() => Ok(data),
        _ => {
            let why = value["errors"][0]["message"].as_str().unwrap_or("no data").to_string();
            let denied = value["errors"][0]["type"].as_str() == Some("FORBIDDEN");
            Err(if denied { ApiError::Forbidden } else { ApiError::Invalid(why) })
        }
    }
}

fn typed<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, ApiError> {
    serde_json::from_value(value.clone()).map_err(|e| ApiError::Invalid(e.to_string()))
}

/// The snapshot of a pulls answer, with the repositories the settings do not watch left out.
pub fn parse_pulls(response: &Response, settings: &GithubSettings, now: i64) -> Result<Snapshot, ApiError> {
    let data = data(response)?;
    let prs = |key: &str| -> Result<Vec<Pr>, ApiError> {
        let nodes: Nodes<RawPr> = typed(&data[key])?;
        Ok(nodes
            .nodes
            .into_iter()
            .filter(|p| !p.id.is_empty())
            .map(pr_of)
            .filter(|p| settings.watches(&p.repo))
            .collect())
    };
    let merged: Nodes<RawPr> = typed(&data["merged"])?;
    let issues: Count = typed(&data["issues"])?;
    Ok(Snapshot {
        login: data["viewer"]["login"].as_str().unwrap_or_default().to_string(),
        reviews: prs("review")?,
        mine: prs("mine")?,
        merged: merged
            .nodes
            .into_iter()
            .filter(|p| !p.id.is_empty() && settings.watches(&p.repository.name_with_owner))
            .map(|p| Merged {
                id: p.id,
                number: p.number,
                title: p.title,
                url: p.url,
                repo: p.repository.name_with_owner,
            })
            .collect(),
        issues: issues.issue_count,
        fetched: now,
    })
}

// ---- Repositories and the contribution calendar ---------------------------------------------------

const SLOW_QUERY: &str = "
query($from: DateTime!, $to: DateTime!) {
  viewer {
    repositories(first: 30, orderBy: { field: PUSHED_AT, direction: DESC }, ownerAffiliations: [OWNER, COLLABORATOR], isArchived: false) {
      nodes { nameWithOwner pushedAt primaryLanguage { name } }
    }
    repositoriesContributedTo(first: 20, orderBy: { field: PUSHED_AT, direction: DESC }, includeUserRepositories: false, contributionTypes: [COMMIT, PULL_REQUEST]) {
      nodes { nameWithOwner pushedAt primaryLanguage { name } }
    }
    contributionsCollection(from: $from, to: $to) { contributionCalendar { totalContributions weeks { contributionDays { date contributionCount } } } }
  }
}";

pub fn slow_request(token: &str, now: i64) -> Request {
    let stamp = |unix: i64| {
        let date = date_of(unix.div_euclid(86_400));
        format!(
            "{date}T{:02}:{:02}:{:02}Z",
            unix.rem_euclid(86_400) / 3600,
            unix.rem_euclid(3600) / 60,
            unix.rem_euclid(60)
        )
    };
    // The API allows a year at most.
    graphql(token, SLOW_QUERY, json!({ "from": stamp(now - 364 * 86_400), "to": stamp(now) }))
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawRepo {
    name_with_owner: String,
    pushed_at: String,
    primary_language: Option<Named>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Named {
    name: String,
}

pub fn parse_slow(response: &Response, now: i64) -> Result<Extras, ApiError> {
    let data = data(response)?;
    let viewer = &data["viewer"];
    let mut repos: Vec<RepoInfo> = Vec::new();
    for (key, contributed) in [("repositories", false), ("repositoriesContributedTo", true)] {
        let nodes: Nodes<RawRepo> = typed(&viewer[key])?;
        for raw in nodes.nodes.into_iter().filter(|r| !r.name_with_owner.is_empty()) {
            if repos.iter().all(|r| r.name != raw.name_with_owner) {
                repos.push(RepoInfo {
                    name: raw.name_with_owner,
                    language: raw.primary_language.map(|l| l.name).unwrap_or_default(),
                    pushed: parse_iso8601(&raw.pushed_at).unwrap_or(0),
                    contributed,
                });
            }
        }
    }
    let calendar = &viewer["contributionsCollection"]["contributionCalendar"];
    let graph = calendar["weeks"].as_array().map(|weeks| {
        let days = weeks
            .iter()
            .flat_map(|w| w["contributionDays"].as_array().into_iter().flatten())
            .filter_map(|d| {
                Some((Date::parse(d["date"].as_str()?)?.ordinal(), d["contributionCount"].as_u64()? as u32))
            })
            .collect();
        Contributions { days, total: calendar["totalContributions"].as_u64().unwrap_or(0) as u32 }
    });
    Ok(Extras { repos, graph, fetched: now })
}

// ---- Workflow runs (REST, revalidated with ETags) -------------------------------------------------

/// A run as the list gives it, before its jobs are fetched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunHead {
    pub id: u64,
    pub title: String,
    pub workflow: String,
    pub branch: String,
    pub state: CheckState,
    pub created: i64,
    pub url: String,
}

pub fn runs_request(token: &str, repo: &str, settings: &GithubSettings, login: &str) -> Request {
    let actor = if settings.only_my_branches && !login.is_empty() { format!("&actor={login}") } else { String::new() };
    authed(Request::get(format!("{API}/repos/{repo}/actions/runs?per_page=10{actor}")), token)
}

fn run_state(status: &str, conclusion: Option<&str>) -> CheckState {
    match (status, conclusion.unwrap_or("")) {
        ("completed", "success" | "neutral") => CheckState::Passed,
        ("completed", "skipped") => CheckState::Skipped,
        ("completed", _) => CheckState::Failed,
        ("in_progress", _) => CheckState::Running,
        _ => CheckState::Pending,
    }
}

/// Runs of one repository, as the API sends them.
pub fn parse_runs(body: &[u8]) -> Result<Vec<RunHead>, ApiError> {
    let value: Value = serde_json::from_slice(body).map_err(|e| ApiError::Invalid(e.to_string()))?;
    let runs = value["workflow_runs"].as_array().ok_or_else(|| ApiError::Invalid("no workflow_runs".into()))?;
    Ok(runs
        .iter()
        .filter_map(|r| {
            Some(RunHead {
                id: r["id"].as_u64()?,
                title: r["display_title"].as_str().or(r["name"].as_str()).unwrap_or_default().to_string(),
                workflow: r["path"].as_str().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_string(),
                branch: r["head_branch"].as_str().unwrap_or_default().to_string(),
                state: run_state(r["status"].as_str().unwrap_or_default(), r["conclusion"].as_str()),
                created: r["created_at"].as_str().and_then(parse_iso8601).unwrap_or(0),
                url: r["html_url"].as_str().unwrap_or_default().to_string(),
            })
        })
        .collect())
}

/// Picks the run to show: the newest, of the chosen workflow when one is set.
pub fn latest_run<'a>(runs: &'a [RunHead], workflow: &str) -> Option<&'a RunHead> {
    runs.iter().filter(|r| workflow.is_empty() || r.workflow.eq_ignore_ascii_case(workflow)).max_by_key(|r| r.created)
}

/// The newest runs of one branch, to re-run a pull request's failed jobs.
pub fn branch_runs_request(token: &str, repo: &str, branch: &str) -> Request {
    let encoded: String = branch
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    authed(Request::get(format!("{API}/repos/{repo}/actions/runs?per_page=5&branch={encoded}")), token)
}

pub fn jobs_request(token: &str, repo: &str, run: u64) -> Request {
    authed(Request::get(format!("{API}/repos/{repo}/actions/runs/{run}/jobs?per_page=30")), token)
}

pub fn parse_jobs(body: &[u8]) -> Result<Vec<Check>, ApiError> {
    let value: Value = serde_json::from_slice(body).map_err(|e| ApiError::Invalid(e.to_string()))?;
    let jobs = value["jobs"].as_array().ok_or_else(|| ApiError::Invalid("no jobs".into()))?;
    Ok(jobs
        .iter()
        .map(|j| {
            let state = run_state(j["status"].as_str().unwrap_or_default(), j["conclusion"].as_str());
            let times =
                (j["started_at"].as_str().and_then(parse_iso8601), j["completed_at"].as_str().and_then(parse_iso8601));
            let secs = match times {
                (Some(a), Some(b)) if b >= a => Some((b - a) as u64),
                _ => None,
            };
            let detail = j["steps"]
                .as_array()
                .and_then(|steps| steps.iter().find(|s| s["conclusion"].as_str() == Some("failure")))
                .and_then(|s| s["name"].as_str())
                .map(str::to_string)
                .unwrap_or_default();
            Check { name: j["name"].as_str().unwrap_or_default().to_string(), state, secs, detail }
        })
        .collect())
}

pub fn assemble_run(repo: &str, head: &RunHead, jobs: Vec<Check>) -> Run {
    Run {
        repo: repo.to_string(),
        id: head.id,
        title: head.title.clone(),
        workflow: head.workflow.clone(),
        branch: head.branch.clone(),
        state: head.state,
        created: head.created,
        url: head.url.clone(),
        jobs,
    }
}

/// Re-runs the failed jobs of a run (needs the Actions write permission).
pub fn rerun_request(token: &str, repo: &str, run: u64) -> Request {
    authed(Request::post(format!("{API}/repos/{repo}/actions/runs/{run}/rerun-failed-jobs"), Vec::new()), token)
}

/// Whether the token said the re-run was accepted (`201`).
pub fn rerun_accepted(response: &Response) -> Result<(), ApiError> {
    match response.status {
        200 | 201 | 204 => Ok(()),
        _ => check(response).and(Err(ApiError::Status(response.status))),
    }
}

/// Local calendar day today, for the streak.
pub fn today() -> i64 {
    local_day(unix_now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::http::Method;

    fn ok(body: &str) -> Response {
        Response { status: 200, headers: vec![], body: body.as_bytes().to_vec() }
    }

    const PULLS: &str = r#"{ "data": {
      "viewer": { "login": "octo-dev" },
      "review": { "nodes": [
        { "id": "R1", "number": 142, "title": "Dock clamp on resize", "url": "https://github.com/octo-dev/zuno-launcher/pull/142",
          "isDraft": false, "createdAt": "2026-12-12T12:00:00Z", "updatedAt": "2026-12-12T12:05:00Z", "additions": 86, "deletions": 12,
          "headRefName": "fix/dock-clamp", "mergeable": "MERGEABLE", "reviewDecision": "REVIEW_REQUIRED",
          "author": { "login": "ana" }, "repository": { "nameWithOwner": "octo-dev/zuno-launcher" },
          "comments": { "totalCount": 4 }, "reviewRequests": { "totalCount": 1 }, "latestReviews": { "nodes": [] }, "commits": { "nodes": [] } },
        { "id": "R2", "number": 9, "title": "Elsewhere", "url": "u", "createdAt": "2026-12-12T11:00:00Z", "updatedAt": "2026-12-12T11:00:00Z",
          "author": { "login": "jun" }, "repository": { "nameWithOwner": "other/place" } }
      ] },
      "mine": { "nodes": [
        { "id": "M1", "number": 144, "title": "Widget registry v2", "url": "https://github.com/octo-dev/zuno-launcher/pull/144", "isDraft": false,
          "createdAt": "2026-12-12T09:00:00Z", "updatedAt": "2026-12-12T11:00:00Z", "additions": 310, "deletions": 40, "headRefName": "feature/widget-registry",
          "mergeable": "MERGEABLE", "reviewDecision": "CHANGES_REQUESTED", "author": { "login": "octo-dev" },
          "repository": { "nameWithOwner": "octo-dev/zuno-launcher" }, "comments": { "totalCount": 2 }, "reviewRequests": { "totalCount": 0 },
          "latestReviews": { "nodes": [ { "state": "CHANGES_REQUESTED", "author": { "login": "ana" } } ] },
          "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "FAILURE", "contexts": { "nodes": [
            { "__typename": "CheckRun", "name": "build", "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "2026-12-12T09:10:00Z", "completedAt": "2026-12-12T09:11:12Z" },
            { "__typename": "CheckRun", "name": "test", "status": "COMPLETED", "conclusion": "FAILURE", "startedAt": "2026-12-12T09:11:12Z", "completedAt": "2026-12-12T09:13:15Z", "title": "2 tests failed in registry.rs", "summary": "x" },
            { "__typename": "CheckRun", "name": "deploy", "status": "QUEUED", "conclusion": null },
            { "__typename": "StatusContext", "context": "ci/legacy", "state": "SUCCESS" }
          ] } } } } ] } },
        { "id": "M2", "number": 150, "title": "Docs: decisions refresh", "url": "u2", "isDraft": false, "createdAt": "2026-12-12T08:00:00Z", "updatedAt": "2026-12-12T08:30:00Z",
          "additions": 20, "deletions": 3, "headRefName": "docs/decisions", "mergeable": "MERGEABLE", "reviewDecision": "APPROVED",
          "author": { "login": "octo-dev" }, "repository": { "nameWithOwner": "octo-dev/zuno-docs" }, "comments": { "totalCount": 0 }, "reviewRequests": { "totalCount": 0 },
          "latestReviews": { "nodes": [ { "state": "APPROVED", "author": { "login": "ana" } } ] },
          "commits": { "nodes": [ { "commit": { "statusCheckRollup": { "state": "SUCCESS", "contexts": { "nodes": [] } } } } ] } }
      ] },
      "merged": { "nodes": [ { "id": "G1", "number": 130, "title": "Old", "url": "u3", "repository": { "nameWithOwner": "octo-dev/zuno-launcher" } } ] },
      "issues": { "issueCount": 4 }
    } }"#;

    fn watching(repos: &[&str]) -> GithubSettings {
        GithubSettings {
            repos: repos.iter().map(|r| crate::widgets::github::Repo { name: r.to_string(), enabled: true }).collect(),
            ..GithubSettings::default()
        }
    }

    #[test]
    fn the_pulls_answer_becomes_a_snapshot() {
        let snapshot =
            parse_pulls(&ok(PULLS), &watching(&["octo-dev/zuno-launcher", "octo-dev/zuno-docs"]), 99).unwrap();
        assert_eq!((snapshot.login.as_str(), snapshot.issues, snapshot.fetched), ("octo-dev", 4, 99));
        assert_eq!(snapshot.reviews.len(), 1, "a repository that is not watched is left out");
        let review = &snapshot.reviews[0];
        assert_eq!(
            (review.number, review.author.as_str(), review.additions, review.deletions, review.comments),
            (142, "ana", 86, 12, 4)
        );
        assert_eq!(review.reference(), "zuno-launcher #142");

        let mine = &snapshot.mine[0];
        assert_eq!(
            (mine.ci, mine.review, mine.branch.as_str()),
            (Ci::Failing, Review::ChangesRequested, "feature/widget-registry")
        );
        let states: Vec<CheckState> = mine.checks.iter().map(|c| c.state).collect();
        assert_eq!(states, [CheckState::Passed, CheckState::Failed, CheckState::Pending, CheckState::Passed]);
        assert_eq!((mine.checks[0].secs, mine.checks[1].secs, mine.checks[2].secs), (Some(72), Some(123), None));
        assert_eq!(mine.failure().unwrap().detail, "2 tests failed in registry.rs");

        let ready = &snapshot.mine[1];
        assert_eq!((ready.ci, ready.review), (Ci::Passing, Review::Ready));
        assert_eq!(snapshot.merged.len(), 1);
    }

    #[test]
    fn partial_approvals_and_drafts_read_as_such() {
        let body = r#"{ "data": { "viewer": { "login": "me" }, "review": { "nodes": [] }, "issues": { "issueCount": 0 }, "merged": { "nodes": [] },
          "mine": { "nodes": [
            { "id": "A", "number": 1, "reviewDecision": "REVIEW_REQUIRED", "mergeable": "MERGEABLE", "author": { "login": "me" }, "repository": { "nameWithOwner": "a/b" },
              "reviewRequests": { "totalCount": 1 }, "latestReviews": { "nodes": [ { "state": "APPROVED", "author": { "login": "ana" } }, { "state": "APPROVED", "author": { "login": "me" } } ] } },
            { "id": "B", "number": 2, "isDraft": true, "mergeable": "MERGEABLE", "author": { "login": "me" }, "repository": { "nameWithOwner": "a/b" }, "reviewRequests": { "totalCount": 0 } }
          ] } } }"#;
        let snapshot = parse_pulls(&ok(body), &GithubSettings::default(), 0).unwrap();
        assert_eq!(
            snapshot.mine[0].review,
            Review::Partial { approved: 1, total: 2 },
            "the author's own approval never counts"
        );
        assert_eq!(snapshot.mine[1].review, Review::Waiting, "a draft is never ready");
    }

    #[test]
    fn failing_statuses_and_graphql_errors_become_errors() {
        let status = |code, headers: &[(&str, &str)]| Response {
            status: code,
            headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
            body: b"{}".to_vec(),
        };
        assert_eq!(check(&status(401, &[])), Err(ApiError::Unauthorized));
        assert_eq!(check(&status(403, &[])), Err(ApiError::Forbidden));
        assert_eq!(
            check(&status(403, &[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "5")])),
            Err(ApiError::RateLimited)
        );
        assert_eq!(check(&status(502, &[])), Err(ApiError::Status(502)));
        let errors = ok(r#"{ "errors": [ { "type": "NOT_FOUND", "message": "Could not resolve" } ], "data": null }"#);
        assert_eq!(
            parse_pulls(&errors, &GithubSettings::default(), 0),
            Err(ApiError::Invalid("Could not resolve".into()))
        );
        let forbidden = ok(r#"{ "errors": [ { "type": "FORBIDDEN", "message": "Resource not accessible" } ] }"#);
        assert_eq!(parse_pulls(&forbidden, &GithubSettings::default(), 0), Err(ApiError::Forbidden));
        assert!(matches!(parse_pulls(&ok("<html>"), &GithubSettings::default(), 0), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn counters_open_the_same_searches_on_the_website() {
        let pages = pages(&GithubSettings { direct_only: false, review_drafts: true, ..GithubSettings::default() });
        assert_eq!(
            pages.reviews,
            "https://github.com/pulls?q=is%3Apr+is%3Aopen+archived%3Afalse+review-requested%3A%40me+sort%3Aupdated-desc"
        );
        assert!(pages.failing.starts_with("https://github.com/pulls?") && pages.failing.ends_with("+status%3Afailure"));
        assert!(pages.issues.starts_with("https://github.com/issues?") && pages.issues.contains("assignee%3A%40me"));
    }

    #[test]
    fn searches_follow_the_settings() {
        let mut settings = GithubSettings::default();
        let [review, mine, merged, issues] = searches(&settings);
        assert_eq!(review, "is:pr is:open archived:false user-review-requested:@me draft:false sort:updated-desc");
        assert!(
            mine.contains("author:@me draft:false") && merged.contains("is:merged") && issues.contains("assignee:@me")
        );
        settings.direct_only = false;
        settings.review_drafts = true;
        assert_eq!(searches(&settings)[0], "is:pr is:open archived:false review-requested:@me sort:updated-desc");
    }

    #[test]
    fn requests_carry_the_token_and_the_body() {
        let request = pulls_request("tok", &GithubSettings::default());
        assert_eq!((request.method, request.url.as_str()), (Method::Post, "https://api.github.com/graphql"));
        let header = |name: &str| request.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone());
        assert_eq!(header("Authorization").as_deref(), Some("Bearer tok"));
        let body: Value = serde_json::from_slice(request.body.as_deref().unwrap()).unwrap();
        assert!(body["query"].as_str().unwrap().contains("fragment Pr on PullRequest"));
        assert_eq!(body["variables"]["issues"], "is:issue is:open archived:false assignee:@me");
        assert_eq!(
            branch_runs_request("t", "a/b", "feature/x y").url,
            "https://api.github.com/repos/a/b/actions/runs?per_page=5&branch=feature%2Fx%20y"
        );
        let rerun = rerun_request("tok", "octo-dev/zuno", 7);
        assert_eq!(
            (rerun.method, rerun.url.as_str()),
            (Method::Post, "https://api.github.com/repos/octo-dev/zuno/actions/runs/7/rerun-failed-jobs")
        );
    }

    #[test]
    fn repositories_and_the_calendar_are_read() {
        let body = r#"{ "data": { "viewer": {
          "repositories": { "nodes": [ { "nameWithOwner": "octo-dev/zuno-launcher", "pushedAt": "2026-12-12T09:00:00Z", "primaryLanguage": { "name": "Rust" } } ] },
          "repositoriesContributedTo": { "nodes": [ { "nameWithOwner": "octo-dev/zuno-launcher", "pushedAt": "x" }, { "nameWithOwner": "rust-lang/rust", "primaryLanguage": null } ] },
          "contributionsCollection": { "contributionCalendar": { "totalContributions": 312, "weeks": [
            { "contributionDays": [ { "date": "2026-12-10", "contributionCount": 3 }, { "date": "2026-12-11", "contributionCount": 0 } ] },
            { "contributionDays": [ { "date": "2026-12-12", "contributionCount": 5 } ] } ] } } } } }"#;
        let extras = parse_slow(&ok(body), 7).unwrap();
        let names: Vec<(&str, &str, bool)> =
            extras.repos.iter().map(|r| (r.name.as_str(), r.language.as_str(), r.contributed)).collect();
        assert_eq!(names, [("octo-dev/zuno-launcher", "Rust", false), ("rust-lang/rust", "", true)]);
        let graph = extras.graph.unwrap();
        assert_eq!((graph.total, graph.days.len()), (312, 3));
        assert_eq!(graph.days[2], (Date::parse("2026-12-12").unwrap().ordinal(), 5));
        let request = slow_request("tok", 1_800_000_000);
        let body: Value = serde_json::from_slice(request.body.as_deref().unwrap()).unwrap();
        assert!(body["variables"]["to"].as_str().unwrap().ends_with('Z'));
        assert_eq!(body["variables"]["from"].as_str().unwrap().len(), 20);
    }

    #[test]
    fn runs_pick_the_newest_of_the_workflow_and_jobs_carry_their_durations() {
        let body = r#"{ "workflow_runs": [
          { "id": 3, "display_title": "Widget registry v2", "path": ".github/workflows/ci.yml", "head_branch": "feature/x", "status": "completed", "conclusion": "failure", "created_at": "2026-12-12T11:00:00Z", "html_url": "u3" },
          { "id": 2, "display_title": "Docs", "path": ".github/workflows/docs.yml", "head_branch": "main", "status": "in_progress", "conclusion": null, "created_at": "2026-12-12T12:00:00Z", "html_url": "u2" },
          { "id": 1, "display_title": "Older", "path": ".github/workflows/ci.yml", "head_branch": "main", "status": "completed", "conclusion": "success", "created_at": "2026-12-11T12:00:00Z", "html_url": "u1" } ] }"#;
        let runs = parse_runs(body.as_bytes()).unwrap();
        assert_eq!(latest_run(&runs, "").unwrap().id, 2);
        let ci = latest_run(&runs, "CI.yml").unwrap();
        assert_eq!(
            (ci.id, ci.state, ci.workflow.as_str(), ci.branch.as_str()),
            (3, CheckState::Failed, "ci.yml", "feature/x")
        );
        assert!(latest_run(&runs, "none.yml").is_none());
        let jobs = r#"{ "jobs": [
          { "name": "build", "status": "completed", "conclusion": "success", "started_at": "2026-12-12T11:00:00Z", "completed_at": "2026-12-12T11:01:12Z", "steps": [] },
          { "name": "test", "status": "completed", "conclusion": "failure", "started_at": "2026-12-12T11:01:12Z", "completed_at": "2026-12-12T11:03:15Z", "steps": [ { "name": "cargo test", "conclusion": "failure" } ] },
          { "name": "deploy", "status": "queued", "conclusion": null, "started_at": null, "completed_at": null } ] }"#;
        let jobs = parse_jobs(jobs.as_bytes()).unwrap();
        assert_eq!(
            jobs.iter().map(|j| (j.state, j.secs)).collect::<Vec<_>>(),
            [(CheckState::Passed, Some(72)), (CheckState::Failed, Some(123)), (CheckState::Pending, None)]
        );
        assert_eq!(jobs[1].detail, "cargo test");
        let run = assemble_run("octo-dev/zuno", ci, jobs);
        assert_eq!((run.repo.as_str(), run.id, run.jobs.len()), ("octo-dev/zuno", 3, 3));
        assert!(matches!(parse_runs(b"{}"), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn a_user_answer_gives_the_login() {
        assert_eq!(parse_user(&ok(r#"{ "login": "octo-dev", "id": 1 }"#)), Ok("octo-dev".to_string()));
        assert_eq!(parse_user(&Response { status: 401, ..Response::default() }), Err(ApiError::Unauthorized));
        assert!(rerun_accepted(&Response { status: 201, ..Response::default() }).is_ok());
        assert_eq!(rerun_accepted(&Response { status: 403, ..Response::default() }), Err(ApiError::Forbidden));
    }
}
