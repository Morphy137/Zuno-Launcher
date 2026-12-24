//! What the GitHub widget shows, independent of the API it came from.

/// State of the checks of a pull request, or of one check.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ci {
    /// No checks.
    #[default]
    None,
    Passing,
    Running,
    Failing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CheckState {
    Passed,
    Failed,
    Running,
    /// Queued, waiting or not started.
    #[default]
    Pending,
    Skipped,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub state: CheckState,
    /// Seconds it took, once finished.
    pub secs: Option<u64>,
    /// Why it failed, in the check's own words; of a workflow job, the step that failed.
    pub detail: String,
}

/// Where a pull request of the user's own stands with reviewers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Review {
    /// A draft, or nobody asked yet.
    #[default]
    Waiting,
    /// `approved` of `total` reviewers asked.
    Partial {
        approved: u32,
        total: u32,
    },
    Approved,
    ChangesRequested,
    /// Approved, checks green and nothing in the way.
    Ready,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pr {
    pub id: String,
    pub number: u32,
    pub title: String,
    pub url: String,
    /// `owner/name`.
    pub repo: String,
    pub author: String,
    pub draft: bool,
    pub created: i64,
    pub updated: i64,
    pub additions: u32,
    pub deletions: u32,
    pub branch: String,
    pub comments: u32,
    pub ci: Ci,
    pub checks: Vec<Check>,
    pub review: Review,
}

impl Pr {
    /// `zuno-launcher #142`.
    pub fn reference(&self) -> String {
        let name = self.repo.rsplit('/').next().unwrap_or(&self.repo);
        format!("{name} #{}", self.number)
    }

    /// The first failing check's reason, for the error line.
    pub fn failure(&self) -> Option<&Check> {
        self.checks.iter().find(|c| c.state == CheckState::Failed)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    pub id: String,
    pub number: u32,
    pub title: String,
    pub url: String,
    pub repo: String,
}

/// The pull requests and counts of one refresh.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub login: String,
    /// Waiting for the user's review.
    pub reviews: Vec<Pr>,
    /// The user's own open pull requests.
    pub mine: Vec<Pr>,
    /// Recently merged ones of the user's, for the "merged" notification.
    pub merged: Vec<Merged>,
    /// Open issues assigned to the user.
    pub issues: u32,
    pub fetched: i64,
}

impl Snapshot {
    /// Counts of the user's pull requests as `(passing, running, failing)`.
    pub fn ci_counts(&self) -> (usize, usize, usize) {
        let count = |ci: Ci| self.mine.iter().filter(|p| p.ci == ci).count();
        (count(Ci::Passing), count(Ci::Running), count(Ci::Failing))
    }
}

/// The latest workflow run and its jobs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub repo: String,
    pub id: u64,
    /// The run's title (the commit or PR it ran for).
    pub title: String,
    /// `ci.yml`.
    pub workflow: String,
    pub branch: String,
    pub state: CheckState,
    pub created: i64,
    pub url: String,
    pub jobs: Vec<Check>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoInfo {
    pub name: String,
    pub language: String,
    pub pushed: i64,
    /// Not the user's own: one they contribute to.
    pub contributed: bool,
}

/// Contribution counts, oldest day first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contributions {
    /// `(days since 1970-01-01, contributions)`.
    pub days: Vec<(i64, u32)>,
    pub total: u32,
}

/// The slower data: refreshed every half hour, not every interval.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    pub repos: Vec<RepoInfo>,
    pub graph: Option<Contributions>,
    pub fetched: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Add,
    Del,
    Neutral,
}

/// The five squares of a diff size, like GitHub's: green for additions, red for deletions, grey
/// when there is nothing. A side that exists keeps at least one square.
pub fn diff_blocks(additions: u32, deletions: u32) -> [Block; 5] {
    let total = additions + deletions;
    if total == 0 {
        return [Block::Neutral; 5];
    }
    let mut add = ((additions as f32 / total as f32) * 5.0).round() as usize;
    if additions > 0 {
        add = add.max(1);
    }
    if deletions > 0 {
        add = add.min(4);
    }
    std::array::from_fn(|i| if i < add { Block::Add } else { Block::Del })
}

/// The jobs a pipeline with room for `max` nodes draws, in their order, and how many it leaves
/// out (they share the last node). What failed or runs always comes before what passed.
pub fn shown_jobs(jobs: &[Check], max: usize) -> (Vec<Check>, usize) {
    if jobs.len() <= max {
        return (jobs.to_vec(), 0);
    }
    let rank = |state: CheckState| match state {
        CheckState::Failed => 0,
        CheckState::Running => 1,
        CheckState::Passed | CheckState::Pending => 2,
        CheckState::Skipped => 3,
    };
    let mut order: Vec<usize> = (0..jobs.len()).collect();
    order.sort_by_key(|&i| (rank(jobs[i].state), i));
    order.truncate(max.saturating_sub(1));
    order.sort_unstable();
    let shown: Vec<Check> = order.iter().map(|&i| jobs[i].clone()).collect();
    let hidden = jobs.len() - shown.len();
    (shown, hidden)
}

/// "+86" style abbreviations: 1.2k for thousands.
pub fn compact(n: u32) -> String {
    if n >= 10_000 {
        format!("{}k", n / 1000)
    } else if n >= 1000 {
        format!("{:.1}k", n as f32 / 1000.0)
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_squares_split_additions_and_deletions() {
        use Block::{Add, Del, Neutral};
        assert_eq!(diff_blocks(0, 0), [Neutral; 5]);
        assert_eq!(diff_blocks(86, 12), [Add, Add, Add, Add, Del]);
        assert_eq!(diff_blocks(100, 1), [Add, Add, Add, Add, Del], "a deletion keeps its square");
        assert_eq!(diff_blocks(1, 100), [Add, Del, Del, Del, Del]);
        assert_eq!(diff_blocks(10, 0), [Add; 5]);
        assert_eq!(diff_blocks(0, 7), [Del; 5]);
        assert_eq!(diff_blocks(5, 5), [Add, Add, Add, Del, Del]);
    }

    #[test]
    fn numbers_abbreviate_and_references_read() {
        assert_eq!((compact(86).as_str(), compact(1200).as_str(), compact(15_300).as_str()), ("86", "1.2k", "15k"));
        let pr = Pr { number: 142, repo: "octo-dev/zuno-launcher".into(), ..Pr::default() };
        assert_eq!(pr.reference(), "zuno-launcher #142");
    }

    #[test]
    fn long_pipelines_keep_what_failed_and_count_the_rest() {
        let job = |name: &str, state| Check { name: name.into(), state, ..Check::default() };
        let jobs: Vec<Check> =
            (0..8).map(|i| job(&i.to_string(), if i == 6 { CheckState::Failed } else { CheckState::Passed })).collect();
        let names = |max| {
            let (shown, hidden) = shown_jobs(&jobs, max);
            (shown.into_iter().map(|c| c.name).collect::<Vec<_>>().join(""), hidden)
        };
        assert_eq!(names(8), ("01234567".into(), 0));
        assert_eq!(names(5), ("0126".into(), 4));
    }

    #[test]
    fn ci_counts_group_the_users_pull_requests() {
        let pr = |ci| Pr { ci, ..Pr::default() };
        let snapshot = Snapshot {
            mine: vec![pr(Ci::Failing), pr(Ci::Running), pr(Ci::Passing), pr(Ci::Passing), pr(Ci::None)],
            ..Snapshot::default()
        };
        assert_eq!(snapshot.ci_counts(), (2, 1, 1));
    }
}
