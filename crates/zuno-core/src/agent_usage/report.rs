//! What the surfaces draw: each range summed once per scan, so switching range on a card costs
//! nothing.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{Agent, Family, Record, Tokens, pricing, store::Names};
use crate::widgets::agent_usage::{AgentUsageSettings, Range};

pub const FAMILIES: usize = Family::ALL.len();
/// Projects listed by name before the rest are folded into one row.
const TOP_PROJECTS: usize = 3;
/// Columns of the activity grid: two hours each.
pub const SLOTS: usize = 12;

pub type ByFamily = [f64; FAMILIES];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// Days since 1970-01-01.
    pub ordinal: i64,
    pub cost: ByFamily,
}

impl Day {
    pub fn total(&self) -> f64 {
        self.cost.iter().sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUse {
    pub family: Family,
    pub tokens: u64,
    pub cost: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectUse {
    pub name: String,
    pub sessions: usize,
    pub cost: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub cost: f64,
    pub tokens: u64,
    pub sessions: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub totals: Totals,
    /// The period of the same length just before.
    pub previous: Totals,
    /// Part of the prompt tokens served from the cache, 0..=1.
    pub cache_hit: f32,
    /// What cache reads saved against paying them as input.
    pub saved: f64,
    /// One entry per day of the range, oldest first.
    pub days: Vec<Day>,
    /// Cost per day over the range.
    pub average: f64,
    pub mix: Tokens,
    /// Families with usage, in chart order.
    pub models: Vec<ModelUse>,
    pub projects: Vec<ProjectUse>,
    /// The projects after the listed ones: how many, their sessions and cost.
    pub more_projects: (usize, usize, f64),
    /// Tokens by weekday (Monday first) and two-hour slot.
    pub activity: [[u64; SLOTS]; 7],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hour {
    pub cost: ByFamily,
    pub tokens: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Today {
    pub hours: [Hour; 24],
    pub totals: Totals,
    pub mix: Tokens,
    pub models: Vec<ModelUse>,
    /// Spent in the last 60 minutes.
    pub last_hour: f64,
    /// The local hour now, 0..24.
    pub hour: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub today: Today,
    /// In [`Range::ALL`] order.
    pub reports: [Report; 4],
    /// Agents with usage, most tokens first.
    pub agents: Vec<Agent>,
    /// Day of `now`, days since 1970-01-01.
    pub ordinal: i64,
    /// Average cost of an hour with usage in the 14 days before today (spike alert).
    pub usual_hour: f64,
}

impl Snapshot {
    pub fn report(&self, range: Range) -> &Report {
        &self.reports[Range::ALL.iter().position(|r| *r == range).unwrap_or(0)]
    }
}

/// A record priced the way the settings ask.
#[derive(Clone, Copy)]
struct Priced {
    record: Record,
    family: Family,
    tokens: Tokens,
    cost: f64,
    saved: f64,
}

fn price(records: &[Record], names: &Names, settings: &AgentUsageSettings) -> Vec<Priced> {
    records
        .iter()
        .filter(|r| r.agent.is_on(settings))
        .map(|&record| {
            let model = &names.models[record.model as usize];
            let tokens = if settings.count_cache { record.tokens } else { record.tokens.without_cache() };
            let table = if settings.count_cache {
                pricing::cost(model, &record.tokens)
            } else {
                pricing::cost_without_cache(model, &record.tokens)
            };
            // What the agent reported wins, cache included; without the cache only the table can
            // split it out, so the report stands only for a model the table does not know.
            let cost = match table {
                Some(cost) if settings.count_cache && record.reported > 0.0 => {
                    pricing::Cost { total: record.reported, ..cost }
                }
                Some(cost) => cost,
                None => pricing::Cost { total: record.reported, saved: 0.0 },
            };
            Priced { record, family: Family::of(model), tokens, cost: cost.total.max(0.0), saved: cost.saved }
        })
        .collect()
}

fn totals<'a>(records: impl Iterator<Item = &'a Priced>) -> Totals {
    let mut totals = Totals::default();
    let mut sessions = HashSet::new();
    for p in records {
        totals.cost += p.cost;
        totals.tokens += p.tokens.total();
        sessions.insert(p.record.session);
    }
    totals.sessions = sessions.len();
    totals
}

fn by_model<'a>(records: impl Iterator<Item = &'a Priced>) -> Vec<ModelUse> {
    let mut models = Family::ALL.map(|family| ModelUse { family, tokens: 0, cost: 0.0 });
    for p in records {
        let model = &mut models[p.family.index()];
        model.tokens += p.tokens.total();
        model.cost += p.cost;
    }
    models.into_iter().filter(|m| m.tokens > 0).collect()
}

fn mix<'a>(records: impl Iterator<Item = &'a Priced>) -> Tokens {
    let mut mix = Tokens::default();
    for p in records {
        mix.add(&p.tokens);
    }
    mix
}

fn day_of(local: i64) -> i64 {
    local.div_euclid(86_400)
}

fn hour_of(local: i64) -> usize {
    (local.rem_euclid(86_400) / 3600) as usize
}

/// Monday = 0 (1970-01-01 was a Thursday).
pub fn weekday(ordinal: i64) -> usize {
    (ordinal + 3).rem_euclid(7) as usize
}

fn report(priced: &[Priced], names: &Names, range: Range, today: i64) -> Report {
    let first = today - range.days() + 1;
    let inside = |p: &&Priced| (first..=today).contains(&day_of(p.record.local));
    let records: Vec<&Priced> = priced.iter().filter(inside).collect();

    let mut days: Vec<Day> = (first..=today).map(|ordinal| Day { ordinal, cost: [0.0; FAMILIES] }).collect();
    let mut activity = [[0; SLOTS]; 7];
    let mut projects: HashMap<u32, (HashSet<u32>, f64)> = HashMap::new();
    for p in &records {
        let day = day_of(p.record.local);
        days[(day - first) as usize].cost[p.family.index()] += p.cost;
        activity[weekday(day)][hour_of(p.record.local) / 2] += p.tokens.total();
        let project = projects.entry(p.record.project).or_default();
        project.0.insert(p.record.session);
        project.1 += p.cost;
    }
    let mut projects: Vec<ProjectUse> = projects
        .into_iter()
        .map(|(id, (sessions, cost))| ProjectUse {
            name: names.projects[id as usize].clone(),
            sessions: sessions.len(),
            cost,
        })
        .collect();
    projects.sort_by(|a, b| b.cost.total_cmp(&a.cost).then_with(|| a.name.cmp(&b.name)));
    let rest = projects.split_off(projects.len().min(TOP_PROJECTS));
    let more_projects = (rest.len(), rest.iter().map(|p| p.sessions).sum(), rest.iter().map(|p| p.cost).sum());

    let totals_now = totals(records.iter().copied());
    let mix = mix(records.iter().copied());
    Report {
        previous: totals(priced.iter().filter(|p| (first - range.days()..first).contains(&day_of(p.record.local)))),
        cache_hit: mix.cache_read as f32 / mix.prompt().max(1) as f32,
        saved: records.iter().map(|p| p.saved).sum(),
        average: totals_now.cost / range.days() as f64,
        totals: totals_now,
        days,
        mix,
        models: by_model(records.iter().copied()),
        projects,
        more_projects,
        activity,
    }
}

/// Sums everything as of `now` (Unix seconds), `local_now` being the same moment on the local
/// clock.
pub fn snapshot(
    records: &[Record],
    names: &Names,
    settings: &AgentUsageSettings,
    now: i64,
    local_now: i64,
) -> Snapshot {
    let priced = price(records, names, settings);
    let ordinal = day_of(local_now);
    let records_today: Vec<&Priced> = priced.iter().filter(|p| day_of(p.record.local) == ordinal).collect();
    let mut hours = [Hour::default(); 24];
    for p in &records_today {
        let hour = &mut hours[hour_of(p.record.local)];
        hour.cost[p.family.index()] += p.cost;
        hour.tokens += p.tokens.total();
    }
    let today = Today {
        hours,
        totals: totals(records_today.iter().copied()),
        mix: mix(records_today.iter().copied()),
        models: by_model(records_today.iter().copied()),
        last_hour: priced.iter().filter(|p| p.record.at > now - 3600 && p.record.at <= now).map(|p| p.cost).sum(),
        hour: hour_of(local_now),
    };
    let mut agents: Vec<(Agent, u64)> = Agent::ALL
        .into_iter()
        .map(|a| (a, priced.iter().filter(|p| p.record.agent == a).map(|p| p.tokens.total()).sum()))
        .filter(|(_, tokens)| *tokens > 0)
        .collect();
    agents.sort_by_key(|a| std::cmp::Reverse(a.1));
    Snapshot {
        today,
        reports: Range::ALL.map(|range| report(&priced, names, range, ordinal)),
        agents: agents.into_iter().map(|a| a.0).collect(),
        ordinal,
        usual_hour: super::alerts::usual_hour(priced.iter().map(|p| (p.record.local, p.cost)), ordinal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Friday 2026-12-11 12:30.
    pub(crate) const NOW: i64 = 20_798 * 86_400 + 12 * 3600 + 1800;

    fn names() -> Names {
        let mut names = Names::default();
        names.models = vec!["claude-opus-5-5".into(), "gpt-5.4-mini".into()];
        names.projects = ["a", "b", "c", "d", "e"].map(String::from).to_vec();
        names
    }

    fn record(ago: i64, model: u32, project: u32, session: u32, output: u64) -> Record {
        let agent = if model == 0 { Agent::ClaudeCode } else { Agent::Codex };
        let tokens = Tokens { output, ..Tokens::default() };
        Record { agent, at: NOW - ago, local: NOW - ago, model, session, project, tokens, reported: 0.0 }
    }

    #[test]
    fn ranges_split_days_models_and_the_previous_period() {
        let day = 86_400;
        let records =
            [record(60, 0, 0, 1, 100_000), record(2 * day, 1, 1, 2, 1_000_000), record(8 * day, 0, 0, 3, 100_000)];
        let snap = snapshot(&records, &names(), &AgentUsageSettings::default(), NOW, NOW);
        let week = snap.report(Range::Week);
        assert!((week.totals.cost - (2.0 + 4.5)).abs() < 1e-9);
        assert_eq!((week.totals.sessions, week.days.len()), (2, 7));
        assert!((week.previous.cost - 2.0).abs() < 1e-9);
        assert!((week.average - 6.5 / 7.0).abs() < 1e-9);
        assert!((week.days[6].total() - 2.0).abs() < 1e-9);
        assert_eq!(week.models.iter().map(|m| m.family).collect::<Vec<_>>(), [Family::Opus, Family::Gpt]);
        // Friday, 12:00–14:00.
        assert_eq!(week.activity[4][6], 100_000);
        assert_eq!(snap.today.totals.tokens, 100_000);
        assert_eq!(snap.today.hour, 12);
        assert!((snap.today.last_hour - 2.0).abs() < 1e-9);
        assert_eq!(snap.agents, [Agent::Codex, Agent::ClaudeCode]);
    }

    #[test]
    fn projects_past_the_third_fold_into_one_row() {
        let records: Vec<Record> = (0..5).map(|i| record(60, 0, i, i, u64::from(5 - i) * 1000)).collect();
        let snap = snapshot(&records, &names(), &AgentUsageSettings::default(), NOW, NOW);
        let report = snap.report(Range::Today);
        assert_eq!(report.projects.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
        assert_eq!((report.more_projects.0, report.more_projects.1), (2, 2));
    }

    #[test]
    fn settings_drop_sources_and_cache_tokens() {
        let tokens = Tokens { input: 1_000_000, cache_read: 1_000_000, ..Tokens::default() };
        let records = [Record { tokens, ..record(60, 0, 0, 1, 0) }, record(60, 1, 0, 2, 1_000_000)];
        let settings = AgentUsageSettings { codex: false, count_cache: false, ..AgentUsageSettings::default() };
        let snap = snapshot(&records, &names(), &settings, NOW, NOW);
        assert_eq!(snap.today.totals.tokens, 1_000_000);
        assert!((snap.today.totals.cost - 4.0).abs() < 1e-9);
        assert_eq!(snap.report(Range::Today).cache_hit, 0.0);
        let counted = snapshot(&records, &names(), &AgentUsageSettings::default(), NOW, NOW);
        assert_eq!(counted.report(Range::Today).cache_hit, 0.5);
        assert!((counted.report(Range::Today).saved - 3.8).abs() < 1e-9);
    }

    #[test]
    fn reported_costs_win_and_unknown_models_keep_them() {
        let mut names = names();
        names.models.push("kimi-k2".into());
        let tokens = Tokens { input: 1_000_000, ..Tokens::default() };
        let opencode = |model: u32, reported: f64| Record {
            agent: Agent::OpenCode,
            tokens,
            reported,
            ..record(60, model, 0, 1, 0)
        };
        let records = [opencode(0, 1.25), opencode(2, 0.5), opencode(0, 0.0)];
        let snap = snapshot(&records, &names, &AgentUsageSettings::default(), NOW, NOW);
        // 1.25 reported, 0.5 reported for a model without a price, 4.0 from the table.
        assert!((snap.today.totals.cost - 5.75).abs() < 1e-9);
        assert_eq!(snap.agents, [Agent::OpenCode]);
        let off = AgentUsageSettings { opencode: false, ..AgentUsageSettings::default() };
        assert_eq!(snapshot(&records, &names, &off, NOW, NOW).today.totals.tokens, 0);
    }
}
