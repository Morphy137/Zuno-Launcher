//! Statuspage's public JSON API (`/api/v2/summary.json`, `/api/v2/incidents.json`), used by
//! Claude, GitHub, Discord, OpenAI, Cloudflare and most other status sites. Every field is
//! optional: OpenAI's page, for one, leaves out `incidents` when nothing is wrong.

use serde::Deserialize;

use super::{Day, Health, Incident, Reading, Series};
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

fn incident(raw: RawIncident, fallback_link: &str) -> Incident {
    let started = parse_iso8601(&raw.started_at).or_else(|| parse_iso8601(&raw.created_at)).unwrap_or(0);
    let resolved = raw.resolved_at.as_deref().and_then(parse_iso8601);
    let components = raw.components.iter().filter(|c| !c.group).map(|c| c.name.clone()).collect();
    let link = if raw.shortlink.is_empty() { fallback_link.to_string() } else { raw.shortlink };
    Incident {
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

/// Weight of an incident minute in the uptime figure: a partial slowdown costs less than an outage.
fn weight(health: Health) -> f32 {
    match health {
        Health::Down => 1.0,
        Health::Degraded => 0.5,
        _ => 0.0,
    }
}

/// The `days` bars and the uptime percent, from the incidents that overlap them. Days are local
/// calendar days; an unresolved incident lasts until `now`.
pub fn series(incidents: &[Incident], now: i64, days: usize) -> Series {
    let today = local_day(now);
    let first = today - days as i64 + 1;
    let mut worst = vec![Health::Up; days];
    let mut lost = 0.0f32;
    let window_start = now - days as i64 * DAY;
    for incident in incidents {
        let end = incident.resolved.unwrap_or(now).max(incident.started);
        if incident.health < Health::Degraded || end < window_start {
            continue;
        }
        for day in local_day(incident.started).max(first)..=local_day(end).min(today) {
            let slot = &mut worst[(day - first) as usize];
            *slot = (*slot).max(incident.health);
        }
        let overlap = (end.min(now) - incident.started.max(window_start)).max(0);
        lost += overlap as f32 * weight(incident.health);
    }
    let total = days as f32 * DAY as f32;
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
        let expected = 100.0 * (1.0 - (6.0 * 3600.0 + 0.5 * 3600.0) / (30.0 * DAY as f32));
        assert!((series.uptime.unwrap() - expected).abs() < 0.01, "{:?} vs {expected}", series.uptime);
        assert_eq!(super::series(&[], now, 7).uptime, Some(100.0));
    }
}
