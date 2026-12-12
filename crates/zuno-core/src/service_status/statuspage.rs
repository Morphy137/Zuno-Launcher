//! Statuspage's public JSON API (`/api/v2/summary.json`, `/api/v2/incidents.json`), used by
//! Claude, GitHub, Discord, OpenAI, Cloudflare and most other status sites. Every field is
//! optional: OpenAI's page, for one, leaves out `incidents` when nothing is wrong.

use serde::Deserialize;

use super::{Day, Health, Incident, Outage, Reading, Series};
use crate::net::time::{DAY, local_day, parse_iso8601};

#[derive(Deserialize, Default)]
#[serde(default)]
struct Summary {
    page: Page,
    status: Status,
    components: Vec<Component>,
    incidents: Vec<RawIncident>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Page {
    name: String,
    url: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Status {
    indicator: String,
    description: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Component {
    name: String,
    status: String,
    group: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawIncident {
    id: String,
    name: String,
    status: String,
    impact: String,
    shortlink: String,
    created_at: String,
    started_at: String,
    resolved_at: Option<String>,
    components: Vec<Component>,
    incident_updates: Vec<Update>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Update {
    created_at: String,
    affected_components: Option<Vec<Change>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Change {
    name: String,
    new_status: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Incidents {
    incidents: Vec<RawIncident>,
}

/// `none` / `minor` / `major` / `critical` (page indicator and incident impact).
fn impact_health(impact: &str) -> Health {
    match impact {
        "minor" => Health::Degraded,
        "major" | "critical" => Health::Down,
        "none" | "maintenance" | "" => Health::Up,
        _ => Health::Degraded,
    }
}

fn component_health(status: &str) -> Health {
    match status {
        "operational" | "under_maintenance" => Health::Up,
        "degraded_performance" | "partial_outage" => Health::Degraded,
        "major_outage" => Health::Down,
        _ => Health::Unknown,
    }
}

/// The weighted stretches of an incident. The updates say which components were out and when;
/// a page that does not say (OpenAI's) is taken by the incident's impact.
fn outages(updates: &[Update], impact: &str, started: i64, resolved: Option<i64>) -> Vec<Outage> {
    let mut changes: Vec<(i64, &[Change])> = updates
        .iter()
        .filter_map(|u| Some((parse_iso8601(&u.created_at)?, u.affected_components.as_deref()?)))
        .filter(|(_, c)| !c.is_empty())
        .collect();
    if changes.is_empty() {
        let weight = match impact {
            "critical" => 1.0,
            "major" => 0.3,
            _ => return Vec::new(),
        };
        return vec![Outage { start: started, end: resolved, weight }];
    }
    changes.sort_by_key(|(at, _)| *at);
    let mut state: Vec<(&str, &str)> = Vec::new();
    let mut out = Vec::new();
    for (i, (at, changed)) in changes.iter().enumerate() {
        for change in *changed {
            match state.iter_mut().find(|(name, _)| *name == change.name) {
                Some(slot) => slot.1 = &change.new_status,
                None => state.push((&change.name, &change.new_status)),
            }
        }
        let weight = state.iter().fold(0.0f32, |worst, (_, status)| {
            worst.max(match *status {
                "major_outage" => 1.0,
                "partial_outage" => 0.3,
                _ => 0.0,
            })
        });
        let end = changes.get(i + 1).map(|(next, _)| *next).or(resolved);
        if weight > 0.0 {
            out.push(Outage { start: *at, end, weight });
        }
    }
    out
}

fn incident(raw: RawIncident, fallback_link: &str) -> Incident {
    let started = parse_iso8601(&raw.started_at).or_else(|| parse_iso8601(&raw.created_at)).unwrap_or(0);
    let resolved = raw.resolved_at.as_deref().and_then(parse_iso8601);
    let components = raw.components.iter().filter(|c| !c.group).map(|c| c.name.clone()).collect();
    let link = if raw.shortlink.is_empty() { fallback_link.to_string() } else { raw.shortlink };
    let outages = outages(&raw.incident_updates, &raw.impact, started, resolved);
    Incident {
        outages,
        id: raw.id,
        name: raw.name,
        health: impact_health(&raw.impact),
        phase: raw.status,
        started,
        resolved,
        components,
        link,
    }
}

/// The reading `summary.json` gives. `None` when the body is not a Statuspage summary.
pub fn parse_summary(body: &[u8], checked_at: i64) -> Option<Reading> {
    let summary: Summary = serde_json::from_slice(body).ok()?;
    if summary.status.indicator.is_empty() && summary.components.is_empty() {
        return None;
    }
    let mut health = impact_health(&summary.status.indicator);
    // The indicator can lag the components; the worse of the two stands.
    for component in summary.components.iter().filter(|c| !c.group) {
        health = health.max(component_health(&component.status).max(Health::Up));
    }
    let mut incidents: Vec<Incident> = summary
        .incidents
        .into_iter()
        .filter(|i| i.status != "resolved" && i.status != "postmortem")
        .map(|i| incident(i, &summary.page.url))
        .collect();
    incidents.sort_by(|a, b| b.health.cmp(&a.health).then(b.started.cmp(&a.started)));
    // A degraded indicator with no listed incident (a component alone) still has a health.
    Some(Reading {
        health,
        description: summary.status.description,
        incidents,
        page_name: summary.page.name,
        latency_ms: None,
        status_code: None,
        checked_at,
    })
}

/// Incidents of `incidents.json`, newest first as the API sends them.
pub fn parse_incidents(body: &[u8]) -> Option<Vec<Incident>> {
    let list: Incidents = serde_json::from_slice(body).ok()?;
    Some(list.incidents.into_iter().map(|i| incident(i, "")).collect())
}

/// Seconds lost to outages between `from` and `to`: overlapping incidents count once, by the
/// worst of them.
fn lost(incidents: &[Incident], from: i64, to: i64) -> f32 {
    let spans: Vec<(i64, i64, f32)> = incidents
        .iter()
        .flat_map(|i| &i.outages)
        .map(|o| (o.start.max(from), o.end.unwrap_or(to).min(to), o.weight))
        .filter(|(start, end, _)| end > start)
        .collect();
    let mut edges: Vec<i64> = spans.iter().flat_map(|(start, end, _)| [*start, *end]).collect();
    edges.sort_unstable();
    edges.dedup();
    edges
        .windows(2)
        .map(|w| {
            let worst = spans.iter().filter(|s| s.0 <= w[0] && s.1 >= w[1]).fold(0.0f32, |m, s| m.max(s.2));
            (w[1] - w[0]) as f32 * worst
        })
        .sum()
}

/// The `days` bars and the uptime percent, from the incidents that overlap them. Days are local
/// calendar days; an unresolved incident lasts until `now`.
pub fn series(incidents: &[Incident], now: i64, days: usize) -> Series {
    let today = local_day(now);
    let first = today - days as i64 + 1;
    let mut worst = vec![Health::Up; days];
    let window_start = now - days as i64 * DAY;
    for incident in incidents {
        let end = incident.resolved.unwrap_or(now).max(incident.started);
        if incident.health < Health::Degraded || end < window_start {
            continue;
        }
        // An incident colours its days amber; red is for the days a component was fully out.
        let mut mark = |from: i64, to: i64, health: Health| {
            for day in local_day(from).max(first)..=local_day(to).min(today) {
                let slot = &mut worst[(day - first) as usize];
                *slot = (*slot).max(health);
            }
        };
        mark(incident.started, end, Health::Degraded);
        for outage in incident.outages.iter().filter(|o| o.weight >= 1.0) {
            mark(outage.start, outage.end.unwrap_or(now), Health::Down);
        }
    }
    let total = days as f32 * DAY as f32;
    let lost = lost(incidents, window_start, now);
    Series {
        days: worst.into_iter().map(|health| Day { health }).collect(),
        uptime: Some(100.0 * (1.0 - lost / total).clamp(0.0, 1.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUMMARY: &str = r#"{
      "page": { "id": "p", "name": "Claude", "url": "https://status.claude.com", "updated_at": "2026-12-12T14:10:00.000Z" },
      "status": { "indicator": "minor", "description": "Partially Degraded Service" },
      "components": [
        { "id": "a", "name": "claude.ai", "status": "operational", "group": false },
        { "id": "b", "name": "Claude API", "status": "degraded_performance", "group": false },
        { "id": "c", "name": "Platform", "status": "operational", "group": true }
      ],
      "incidents": [
        { "id": "i1", "name": "Elevated API errors", "status": "investigating", "impact": "minor",
          "shortlink": "https://stspg.io/abc", "created_at": "2026-12-12T14:05:12.000Z", "started_at": "2026-12-12T14:05:00.000Z",
          "resolved_at": null, "components": [ { "name": "Claude API", "status": "degraded_performance", "group": false } ] },
        { "id": "i0", "name": "Old one", "status": "resolved", "impact": "major", "created_at": "2026-12-01T10:00:00.000Z" }
      ]
    }"#;

    fn at(text: &str) -> i64 {
        parse_iso8601(text).unwrap()
    }

    #[test]
    fn a_summary_reads_its_health_and_open_incidents() {
        let reading = parse_summary(SUMMARY.as_bytes(), 5).unwrap();
        assert_eq!((reading.health, reading.page_name.as_str(), reading.checked_at), (Health::Degraded, "Claude", 5));
        assert_eq!(reading.description, "Partially Degraded Service");
        assert_eq!(reading.incidents.len(), 1, "resolved incidents are history, not open");
        let open = &reading.incidents[0];
        assert_eq!(
            (open.name.as_str(), open.health, open.components.as_slice()),
            ("Elevated API errors", Health::Degraded, &["Claude API".to_string()][..])
        );
        assert_eq!(open.started, at("2026-12-12T14:05:00Z"));
        assert_eq!(open.link, "https://stspg.io/abc");
    }

    #[test]
    fn a_page_without_incidents_or_indicator_text_still_reads() {
        // OpenAI's page leaves `incidents` out when all is well.
        let body = r#"{ "page": { "name": "OpenAI" }, "status": { "indicator": "none", "description": "All Systems Operational" },
                        "components": [ { "name": "Chat", "status": "operational" } ] }"#;
        let reading = parse_summary(body.as_bytes(), 0).unwrap();
        assert_eq!((reading.health, reading.incidents.len()), (Health::Up, 0));
        let major = r#"{ "status": { "indicator": "major" } }"#;
        assert_eq!(parse_summary(major.as_bytes(), 0).unwrap().health, Health::Down);
        assert!(parse_summary(b"<html>", 0).is_none() && parse_summary(b"{}", 0).is_none());
    }

    #[test]
    fn a_component_outage_outranks_a_calm_indicator() {
        let body =
            r#"{ "status": { "indicator": "none" }, "components": [ { "name": "API", "status": "major_outage" } ] }"#;
        assert_eq!(parse_summary(body.as_bytes(), 0).unwrap().health, Health::Down);
    }

    #[test]
    fn the_series_marks_days_and_weighs_the_uptime() {
        let now = at("2026-12-12T12:00:00Z");
        let history = vec![
            Incident {
                id: "a".into(),
                name: "a".into(),
                health: Health::Down,
                phase: "resolved".into(),
                started: now - 3 * DAY,
                resolved: Some(now - 3 * DAY + 6 * 3600),
                outages: vec![Outage { start: now - 3 * DAY, end: Some(now - 3 * DAY + 6 * 3600), weight: 1.0 }],
                components: vec![],
                link: String::new(),
            },
            Incident {
                id: "b".into(),
                name: "b".into(),
                health: Health::Degraded,
                phase: "investigating".into(),
                started: now - 3600,
                resolved: None,
                outages: vec![Outage { start: now - 3600, end: None, weight: 0.3 }],
                components: vec![],
                link: String::new(),
            },
            Incident {
                id: "c".into(),
                name: "ancient".into(),
                health: Health::Down,
                phase: "resolved".into(),
                started: now - 90 * DAY,
                resolved: Some(now - 89 * DAY),
                outages: vec![Outage { start: now - 90 * DAY, end: Some(now - 89 * DAY), weight: 1.0 }],
                components: vec![],
                link: String::new(),
            },
        ];
        let series = series(&history, now, 30);
        assert_eq!(series.days.len(), 30);
        assert_eq!(series.days[29].health, Health::Degraded, "today has the open incident");
        assert!(series.days.iter().any(|d| d.health == Health::Down), "the outage marks its day");
        let marked = series.days.iter().filter(|d| d.health != Health::Up).count();
        assert!((2..=3).contains(&marked), "{marked}");
        let expected = 100.0 * (1.0 - (6.0 * 3600.0 + 0.3 * 3600.0) / (30.0 * DAY as f32));
        assert!((series.uptime.unwrap() - expected).abs() < 0.01, "{:?} vs {expected}", series.uptime);
        assert_eq!(super::series(&[], now, 7).uptime, Some(100.0));
    }

    #[test]
    fn outages_follow_the_component_changes_and_overlaps_count_once() {
        let body = r#"{ "incidents": [
          { "id": "a", "impact": "major", "started_at": "2026-12-12T00:00:00Z", "resolved_at": "2026-12-12T10:00:00Z",
            "incident_updates": [
              { "created_at": "2026-12-12T10:00:00Z", "affected_components": [] },
              { "created_at": "2026-12-12T02:00:00Z", "affected_components": [ { "name": "API", "new_status": "degraded_performance" } ] },
              { "created_at": "2026-12-12T00:00:00Z", "affected_components": [ { "name": "API", "new_status": "major_outage" } ] } ] },
          { "id": "b", "impact": "major", "started_at": "2026-12-12T01:00:00Z", "resolved_at": "2026-12-12T03:00:00Z" },
          { "id": "c", "impact": "minor", "started_at": "2026-12-12T00:00:00Z" } ] }"#;
        let list = parse_incidents(body.as_bytes()).unwrap();
        let day = at("2026-12-12T00:00:00Z");
        assert_eq!(list[0].outages, [Outage { start: day, end: Some(day + 7200), weight: 1.0 }]);
        assert_eq!(list[1].outages[0].weight, 0.3, "no components: by impact");
        assert!(list[2].outages.is_empty());
        // Two hours of major outage, then the third hour of the partial one.
        assert!((lost(&list, day, day + DAY) - (7200.0 + 0.3 * 3600.0)).abs() < 1.0);
    }
}
