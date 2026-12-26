//! Settings of the Agent usage widget, as stored in the config. Always compiled, so a build
//! without the `agent-usage` feature keeps the entry untouched; the log reading, pricing and
//! aggregation live in [`crate::agent_usage`].

use serde::{Deserialize, Deserializer, Serialize};

use crate::money::CURRENCIES;

/// A block of the desktop card, in the order the user puts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Section {
    KeyNumbers,
    DailyCost,
    TokenMix,
    ByModel,
    TopProjects,
    Activity,
}

impl Section {
    pub const ALL: [Section; 6] = [
        Section::KeyNumbers,
        Section::DailyCost,
        Section::TokenMix,
        Section::ByModel,
        Section::TopProjects,
        Section::Activity,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionChoice {
    pub section: Section,
    pub shown: bool,
}

/// The period the desktop card sums.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Range {
    Today,
    #[default]
    Week,
    Fortnight,
    Month,
}

impl Range {
    pub const ALL: [Range; 4] = [Range::Today, Range::Week, Range::Fortnight, Range::Month];

    pub fn days(self) -> i64 {
        match self {
            Range::Today => 1,
            Range::Week => 7,
            Range::Fortnight => 14,
            Range::Month => 30,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DockShows {
    #[default]
    CostActivity,
    TokensActivity,
    Cost,
    Limits,
    Hidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RailShows {
    #[default]
    Tokens,
    Cost,
}

/// Color ramp of the activity grids.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityColors {
    #[default]
    Clay,
    Blue,
    Green,
    Violet,
}

impl ActivityColors {
    pub const ALL: [ActivityColors; 4] =
        [ActivityColors::Clay, ActivityColors::Blue, ActivityColors::Green, ActivityColors::Violet];

    /// The four filled levels, faintest first (`0xRRGGBB`).
    pub fn ramp(self) -> [u32; 4] {
        match self {
            ActivityColors::Clay => [0xF6D3C4, 0xEFA383, 0xE07A5F, 0xB4532A],
            ActivityColors::Blue => [0xCFDDFB, 0x9DB9F6, 0x5B8AF0, 0x2453C4],
            ActivityColors::Green => [0xCBEBD3, 0x93D3A5, 0x4DB36C, 0x1F7F43],
            ActivityColors::Violet => [0xE2D8FC, 0xC1ACF8, 0x9A74F2, 0x6A33CC],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentUsageSettings {
    /// The currency amounts are shown in, one of [`CURRENCIES`].
    #[serde(deserialize_with = "currency")]
    pub currency: String,
    pub claude: bool,
    pub codex: bool,
    pub opencode: bool,
    pub gemini: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub antigravity: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub claude_telemetry: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub gemini_telemetry: bool,
    /// Agents added from the catalog, by id. Ids this version does not know are kept.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<String>,
    /// Cache reads and writes count towards tokens and cost.
    pub count_cache: bool,
    pub dock: DockShows,
    pub rail: RailShows,
    #[serde(deserialize_with = "sections")]
    pub sections: Vec<SectionChoice>,
    pub range: Range,
    pub activity_colors: ActivityColors,
    pub alert_daily: bool,
    /// Per day, in `currency`.
    pub daily_limit: f64,
    pub alert_spike: bool,
    /// At 75 % and 90 % of each limit window.
    pub alert_limits: bool,
    pub alert_weekly: bool,
    /// Day of the weekly summary, 0 = Monday.
    pub weekly_day: u8,
    pub weekly_hour: u8,
}

impl Default for AgentUsageSettings {
    fn default() -> Self {
        Self {
            currency: "USD".into(),
            claude: true,
            codex: true,
            opencode: true,
            gemini: true,
            antigravity: false,
            claude_telemetry: false,
            gemini_telemetry: false,
            more: Vec::new(),
            count_cache: true,
            dock: DockShows::default(),
            rail: RailShows::default(),
            sections: default_sections(),
            range: Range::default(),
            activity_colors: ActivityColors::default(),
            alert_daily: false,
            daily_limit: 10.0,
            alert_spike: false,
            alert_limits: false,
            alert_weekly: false,
            weekly_day: 0,
            weekly_hour: 9,
        }
    }
}

impl AgentUsageSettings {
    pub fn any_alert(&self) -> bool {
        self.alert_daily || self.alert_spike || self.alert_limits || self.alert_weekly
    }

    /// Adds an agent of the catalog, or takes it out if it was there.
    pub fn toggle_agent(&mut self, id: &str) {
        match self.more.iter().position(|m| m == id) {
            Some(at) => drop(self.more.remove(at)),
            None => self.more.push(id.to_string()),
        }
    }

    /// Moves a section to `to` (its index once moved, clamped).
    pub fn move_section(&mut self, section: Section, to: usize) {
        let Some(from) = self.sections.iter().position(|s| s.section == section) else { return };
        let choice = self.sections.remove(from);
        self.sections.insert(to.min(self.sections.len()), choice);
    }
}

fn default_sections() -> Vec<SectionChoice> {
    Section::ALL.iter().map(|&section| SectionChoice { section, shown: true }).collect()
}

fn currency<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let raw = serde_json::Value::deserialize(deserializer)?;
    let known = raw.as_str().and_then(|code| CURRENCIES.into_iter().find(|c| c.eq_ignore_ascii_case(code.trim())));
    Ok(known.unwrap_or("USD").to_string())
}

/// Skips unknown and repeated entries and appends the sections a file does not name.
fn sections<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<SectionChoice>, D::Error> {
    let raw = Vec::<serde_json::Value>::deserialize(deserializer)?;
    let mut out: Vec<SectionChoice> = Vec::new();
    for choice in raw.into_iter().filter_map(|v| serde_json::from_value::<SectionChoice>(v).ok()) {
        if out.iter().all(|c| c.section != choice.section) {
            out.push(choice);
        }
    }
    for choice in default_sections() {
        if out.iter().all(|c| c.section != choice.section) {
            out.push(choice);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_unknown_sections_are_repaired() {
        let json = r#"{ "sections": [
            { "section": "activity", "shown": false }, { "section": "weather", "shown": true },
            { "section": "activity", "shown": true } ] }"#;
        let settings: AgentUsageSettings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.sections.len(), Section::ALL.len());
        assert_eq!(settings.sections[0], SectionChoice { section: Section::Activity, shown: false });
        assert!(settings.claude && settings.count_cache && !settings.any_alert());
        // Files written before OpenCode and Gemini CLI were read turn them on.
        assert!(settings.opencode && settings.gemini);
    }

    #[test]
    fn an_unknown_currency_falls_back_to_dollars() {
        for (json, code) in [
            ("{}", "USD"),
            (r#"{"currency":"clp"}"#, "CLP"),
            (r#"{"currency":"XYZ"}"#, "USD"),
            (r#"{"currency":3}"#, "USD"),
        ] {
            assert_eq!(serde_json::from_str::<AgentUsageSettings>(json).unwrap().currency, code, "{json}");
        }
    }

    #[test]
    fn sections_move_inside_the_list() {
        let mut settings = AgentUsageSettings::default();
        settings.move_section(Section::Activity, 0);
        assert_eq!(settings.sections[0].section, Section::Activity);
        settings.move_section(Section::Activity, 99);
        assert_eq!(settings.sections.last().unwrap().section, Section::Activity);
    }
}
