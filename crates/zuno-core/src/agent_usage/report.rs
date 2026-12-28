//! What the surfaces draw: each range summed once per scan, so switching range on a card costs
//! nothing.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Deserializer, Serialize, de};

use super::{Agent, Family, Record, Tokens, pricing, store::Names};
use crate::widgets::agent_usage::{AgentUsageSettings, Range};

pub const FAMILIES: usize = Family::ALL.len();
/// Projects listed by name before the rest are folded into one row.
const TOP_PROJECTS: usize = 3;
/// Columns of the activity grid: two hours each.
pub const SLOTS: usize = 12;

pub type ByFamily = [f64; FAMILIES];
/// Tokens of each agent, in [`Agent::ALL`] order.
pub type ByAgent = [u64; Agent::ALL.len()];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// Days since 1970-01-01.
    pub ordinal: i64,
    pub cost: ByFamily,
    pub tokens: ByAgent,
    pub cost_by_agent: [f64; Agent::ALL.len()],
}

impl Day {
    pub fn total(&self) -> f64 {
        self.cost.iter().sum()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUse {
    #[serde(default)]
    pub name: String,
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
    /// Sum of known costs. See unpriced_tokens for missing prices.
    pub cost: f64,
    pub reported_cost: f64,
    pub estimated_cost: f64,
    pub unpriced_tokens: u64,
    pub tokens: u64,
    pub sessions: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Providers with activity in this period or the comparison period.
    pub providers: Vec<ProviderUse>,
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hour {
    pub cost: ByFamily,
    #[serde(default)]
    pub tokens_by_family: ByFamily,
    pub tokens_by_agent: ByAgent,
    #[serde(default)]
    pub models: Vec<ModelUse>,
    pub tokens: u64,
}

fn de_hours<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Hour>, D::Error> {
    let hours = Vec::<Hour>::deserialize(deserializer)?;
    if hours.len() != 24 {
        return Err(de::Error::invalid_length(hours.len(), &"24 hours"));
    }
    Ok(hours)
}

fn de_reports<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Report>, D::Error> {
    let reports = Vec::<Report>::deserialize(deserializer)?;
    if reports.len() != Range::ALL.len() {
        return Err(de::Error::invalid_length(reports.len(), &"4 reports"));
    }
    Ok(reports)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Today {
    /// Heap-allocated (24 entries) so unoptimized debug builds stay well under Windows' 1 MB worker stack.
    #[serde(deserialize_with = "de_hours")]
    pub hours: Vec<Hour>,
    pub totals: Totals,
    pub mix: Tokens,
    pub models: Vec<ModelUse>,
    /// Spent in the last 60 minutes.
    pub last_hour: f64,
    /// The local hour now, 0..24.
    pub hour: usize,
}

impl Default for Today {
    fn default() -> Self {
        Self {
            hours: vec![Hour::default(); 24],
            totals: Totals::default(),
            mix: Tokens::default(),
            models: Vec::new(),
            last_hour: 0.0,
            hour: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(default)]
    pub limits: Vec<super::limits::Limit>,
    pub today: Today,
    /// In [`Range::ALL`] order (heap-allocated to keep stack frames small).
    #[serde(deserialize_with = "de_reports")]
    pub reports: Vec<Report>,
    /// Agents with usage, most tokens first.
    pub agents: Vec<Agent>,
    /// Native logs used while the requested export has no usable turns.
    pub fallback: Vec<Agent>,
    pub antigravity_sdk: bool,
    /// Enabled sources with no usable turns in the retained history.
    pub unavailable: Vec<Agent>,
    /// Day of `now`, days since 1970-01-01.
    pub ordinal: i64,
    /// Average cost of an hour with usage in the 14 days before today (spike alert).
    pub usual_hour: f64,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            limits: Vec::new(),
            today: Today::default(),
            reports: vec![Report::default(); Range::ALL.len()],
            agents: Vec::new(),
            fallback: Vec::new(),
            antigravity_sdk: false,
            unavailable: Vec::new(),
            ordinal: 0,
            usual_hour: 0.0,
        }
    }
}

impl Snapshot {
    pub fn report(&self, range: Range) -> &Report {
        &self.reports[Range::ALL.iter().position(|r| *r == range).unwrap_or(0)]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUse {
    pub agent: Agent,
    pub totals: Totals,
    pub previous: Totals,
    pub mix: Tokens,
}

#[derive(Clone, Copy, PartialEq)]
enum CostSource {
    Reported,
    Estimated,
    Unknown,
}

/// A record priced the way the settings ask.
#[derive(Clone, Copy)]
struct Priced {
    record: Record,
    source: CostSource,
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
            let (cost, source) =
                if record.reported.is_finite() && record.reported > 0.0 && (settings.count_cache || table.is_none()) {
                    (record.reported, CostSource::Reported)
                } else if let Some(price) = table {
                    (price.total, CostSource::Estimated)
                } else {
                    (0.0, CostSource::Unknown)
                };
            Priced { record, family: Family::of(model), tokens, cost, source, saved: table.map_or(0.0, |c| c.saved) }
        })
        .collect()
}

fn totals<'a>(records: impl Iterator<Item = &'a Priced>) -> Totals {
    let mut totals = Totals::default();
    let mut sessions = HashSet::new();
    for p in records {
        match p.source {
            CostSource::Reported => totals.reported_cost += p.cost,
            CostSource::Estimated => totals.estimated_cost += p.cost,
            CostSource::Unknown => totals.unpriced_tokens = totals.unpriced_tokens.saturating_add(p.tokens.total()),
        }
        totals.tokens = totals.tokens.saturating_add(p.tokens.total());
        sessions.insert(p.record.session);
    }
    totals.cost = totals.reported_cost + totals.estimated_cost;
    totals.sessions = sessions.len();
    totals
}

fn by_model<'a>(records: impl Iterator<Item = &'a Priced>, names: &Names) -> Vec<ModelUse> {
    let mut models: Vec<ModelUse> = Vec::new();
    let mut indexes = HashMap::new();
    for p in records {
        let index = *indexes.entry(p.record.model).or_insert_with(|| {
            models.push(ModelUse {
                name: names.models[p.record.model as usize].clone(),
                family: p.family,
                tokens: 0,
                cost: 0.0,
            });
            models.len() - 1
        });
        models[index].tokens += p.tokens.total();
        models[index].cost += p.cost;
    }
    models.retain(|m| m.tokens > 0);
    models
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

    let mut days: Vec<Day> = (first..=today).map(|ordinal| Day { ordinal, ..Day::default() }).collect();
    let mut activity = [[0; SLOTS]; 7];
    let mut projects: HashMap<u32, (HashSet<u32>, f64)> = HashMap::new();
    for p in &records {
        let day = day_of(p.record.local);
        days[(day - first) as usize].cost[p.family.index()] += p.cost;
        days[(day - first) as usize].tokens[p.record.agent as usize] += p.tokens.total();
        days[(day - first) as usize].cost_by_agent[p.record.agent as usize] += p.cost;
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

    let prior: Vec<_> =
        priced.iter().filter(|p| (first - range.days()..first).contains(&day_of(p.record.local))).collect();
    let providers = Agent::ALL
        .into_iter()
        .filter_map(|agent| {
            let from_agent = |p: &&Priced| p.record.agent == agent;
            let current = records.iter().copied().filter(from_agent);
            let totals_now = totals(current.clone());
            let previous = totals(prior.iter().copied().filter(from_agent));
            (totals_now.sessions + previous.sessions > 0).then(|| ProviderUse {
                agent,
                totals: totals_now,
                previous,
                mix: mix(current),
            })
        })
        .collect();
    let totals_now = totals(records.iter().copied());
    let mix = mix(records.iter().copied());
    Report {
        providers,
        previous: totals(prior.into_iter()),
        cache_hit: mix.cache_read as f32 / mix.prompt().max(1) as f32,
        saved: records.iter().map(|p| p.saved).sum(),
        average: totals_now.cost / range.days() as f64,
        totals: totals_now,
        days,
        mix,
        models: by_model(records.iter().copied(), names),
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
    let mut hours = vec![Hour::default(); 24];
    let mut hourly_records: Vec<Vec<&Priced>> = vec![Vec::new(); 24];
    for p in &records_today {
        let index = hour_of(p.record.local);
        hourly_records[index].push(p);
        let hour = &mut hours[index];
        hour.cost[p.family.index()] += p.cost;
        hour.tokens_by_family[p.family.index()] += p.tokens.total() as f64;
        hour.tokens_by_agent[p.record.agent as usize] += p.tokens.total();
        hour.tokens += p.tokens.total();
    }
    for (hour, records) in hours.iter_mut().zip(hourly_records) {
        hour.models = by_model(records.into_iter(), names);
    }
    let today = Today {
        hours,
        totals: totals(records_today.iter().copied()),
        mix: mix(records_today.iter().copied()),
        models: by_model(records_today.iter().copied(), names),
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
        limits: Vec::new(),
        today,
        reports: Range::ALL.into_iter().map(|range| report(&priced, names, range, ordinal)).collect(),
        fallback: Vec::new(),
        antigravity_sdk: false,
        unavailable: [Agent::ClaudeCode, Agent::Codex, Agent::OpenCode, Agent::GeminiCli, Agent::Antigravity]
            .into_iter()
            .filter(|agent| agent.is_on(settings) && !records.iter().any(|record| record.agent == *agent))
            .collect(),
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
    fn distinct_models_and_unpriced_activity_remain_visible() {
        let mut names = names();
        names.models.push("gpt-9-nova".into());
        let records = [record(60, 1, 0, 1, 10), record(30, 2, 0, 1, 20)];
        let snap = snapshot(&records, &names, &AgentUsageSettings::default(), NOW, NOW);
        assert_eq!(
            snap.today.models.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["gpt-5.4-mini", "gpt-9-nova"]
        );
        assert_eq!(snap.today.hours[12].tokens_by_family[Family::Gpt.index()], 30.0);
        assert_eq!(
            snap.today.hours[12].models.iter().map(|m| (m.name.as_str(), m.tokens)).collect::<Vec<_>>(),
            [("gpt-5.4-mini", 10), ("gpt-9-nova", 20)]
        );
        assert_eq!(snap.today.hours[12].tokens_by_agent[..5], [0, 30, 0, 0, 0]);
        assert_eq!(snap.report(Range::Week).days[6].tokens[..5], [0, 30, 0, 0, 0]);
        assert!(snap.today.hours[11].models.is_empty());
        assert_eq!(snap.today.totals.unpriced_tokens, 20);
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
    fn previous_only_providers_and_unknown_prices_are_visible() {
        let mut names = names();
        names.models.push(String::new());
        let records = [record(86_400, 0, 0, 1, 100_000), record(10, 2, 1, 2, 70)];
        let snap = snapshot(&records, &names, &AgentUsageSettings::default(), NOW, NOW);
        let report = snap.report(Range::Today);
        let [claude, codex] = &report.providers[..] else { panic!() };
        assert_eq!(claude.agent, Agent::ClaudeCode);
        assert_eq!(claude.previous.estimated_cost, 2.0);
        assert_eq!(codex.mix.output, 70);
        assert_eq!(codex.totals.unpriced_tokens, 70);
        assert_eq!(report.totals, codex.totals);
        assert_eq!(report.previous, claude.previous);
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
        assert_eq!(snap.today.totals.reported_cost, 1.75);
        assert_eq!(snap.today.totals.estimated_cost, 4.0);
        assert_eq!(snap.today.totals.unpriced_tokens, 0);
        assert_eq!(snap.agents, [Agent::OpenCode]);
        let off = AgentUsageSettings { opencode: false, ..AgentUsageSettings::default() };
        assert_eq!(snapshot(&records, &names, &off, NOW, NOW).today.totals.tokens, 0);
    }
}
