//! What travels between an agent, the hook helper and Zuno.
//!
//! - The agent writes its hook event to the helper's stdin (Claude Code's JSON).
//! - The helper sends one [`Envelope`] line to Zuno and reads one [`Reply`] line back.
//! - The helper prints [`hook_output`] for the agent: a decision for a permission request, nothing
//!   otherwise (the agent then behaves as if no hook ran).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Agent;

/// Protocol version of [`Envelope`].
pub const VERSION: u32 = 1;

/// The hook events Zuno installs and understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EventKind {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    PostToolUse,
    PermissionRequest,
    Notification,
    Stop,
    SessionEnd,
    Other,
}

impl EventKind {
    /// The events [`super::install`] adds, in order.
    pub const INSTALLED: [EventKind; 8] = [
        EventKind::SessionStart,
        EventKind::UserPromptSubmit,
        EventKind::PreToolUse,
        EventKind::PostToolUse,
        EventKind::PermissionRequest,
        EventKind::Notification,
        EventKind::Stop,
        EventKind::SessionEnd,
    ];

    pub fn parse(name: &str) -> Self {
        match name {
            "SessionStart" => Self::SessionStart,
            "UserPromptSubmit" => Self::UserPromptSubmit,
            "PreToolUse" => Self::PreToolUse,
            "PostToolUse" => Self::PostToolUse,
            "PermissionRequest" => Self::PermissionRequest,
            "Notification" => Self::Notification,
            "Stop" => Self::Stop,
            "SessionEnd" => Self::SessionEnd,
            _ => Self::Other,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::SessionStart => "SessionStart",
            Self::UserPromptSubmit => "UserPromptSubmit",
            Self::PreToolUse => "PreToolUse",
            Self::PostToolUse => "PostToolUse",
            Self::PermissionRequest => "PermissionRequest",
            Self::Notification => "Notification",
            Self::Stop => "Stop",
            Self::SessionEnd => "SessionEnd",
            Self::Other => "Other",
        }
    }

    /// Events that always wait. PreToolUse waits only for AskUserQuestion.
    pub fn waits(self) -> bool {
        self == Self::PermissionRequest
    }
}

/// One line from the helper to Zuno.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub v: u32,
    pub agent: Agent,
    /// The hook event name as installed (`PermissionRequest`, …).
    pub event: String,
    /// The helper's ancestors, nearest first: the agent and the terminal it runs in.
    #[serde(default)]
    pub pids: Vec<u32>,
    /// The agent's hook input, as received.
    pub payload: Value,
}

impl Envelope {
    /// A line from the helper; `None` when it is not an envelope.
    pub fn parse(line: &str) -> Option<Self> {
        serde_json::from_str(line.trim()).ok()
    }
}

/// A hook event, read from an [`Envelope`]'s payload. Missing fields are empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HookEvent {
    pub kind: Option<EventKind>,
    pub session_id: String,
    pub cwd: String,
    pub tool_name: String,
    pub tool_input: Value,
    pub tool_response: Value,
    /// `UserPromptSubmit`.
    pub prompt: String,
    /// `Notification`.
    pub message: String,
    pub notification_type: String,
    /// The session's transcript (Claude Code), for its token count.
    pub transcript_path: String,
}

impl HookEvent {
    pub fn of(envelope: &Envelope) -> Self {
        let p = &envelope.payload;
        let text = |key: &str| p.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let name = p.get("hook_event_name").and_then(Value::as_str).unwrap_or(&envelope.event);
        Self {
            kind: Some(EventKind::parse(name)),
            session_id: text("session_id"),
            cwd: text("cwd"),
            tool_name: text("tool_name"),
            tool_input: p.get("tool_input").cloned().unwrap_or(Value::Null),
            tool_response: p.get("tool_response").cloned().unwrap_or(Value::Null),
            prompt: text("prompt"),
            message: text("message"),
            notification_type: text("notification_type"),
            transcript_path: text("transcript_path"),
        }
    }
}

/// What Zuno answers to a permission request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
    Allow,
    Deny,
    /// No decision: the agent asks in its terminal as usual.
    #[default]
    Pass,
}

/// One line from Zuno to the helper.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    #[serde(default)]
    pub decision: Decision,
    /// Shown to the agent with a denial.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_input: Option<Value>,
}

impl Reply {
    pub fn pass() -> Self {
        Self::default()
    }

    pub fn line(&self) -> String {
        let mut line = serde_json::to_string(self).unwrap_or_else(|_| "{}".into());
        line.push('\n');
        line
    }

    /// A line that cannot be read is no decision.
    pub fn parse(line: &str) -> Self {
        serde_json::from_str(line.trim()).unwrap_or_default()
    }
}

/// What the helper prints for the agent, or `None` to print nothing (no decision).
pub fn hook_output(kind: EventKind, reply: &Reply) -> Option<String> {
    if kind == EventKind::PreToolUse {
        let mut output = json!({"hookEventName":"PreToolUse"});
        match reply.decision {
            Decision::Pass => return None,
            Decision::Allow => {
                output["permissionDecision"] = json!("allow");
                output["updatedInput"] = reply.updated_input.clone()?;
            }
            Decision::Deny => {
                output["permissionDecision"] = json!("deny");
                output["permissionDecisionReason"] = json!(reply.message);
            }
        }
        return Some(json!({"hookSpecificOutput":output}).to_string());
    }
    if kind != EventKind::PermissionRequest {
        return None;
    }
    let mut decision = match reply.decision {
        Decision::Pass => return None,
        Decision::Allow => json!({ "behavior": "allow" }),
        Decision::Deny => json!({
            "behavior": "deny",
            "message": reply.message.clone().unwrap_or_else(|| "Denied in Zuno.".into()),
        }),
    };
    if let (Decision::Allow, Some(input)) = (reply.decision, &reply.updated_input) {
        decision["updatedInput"] = input.clone();
    }
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(payload: Value) -> Envelope {
        Envelope { v: VERSION, agent: Agent::Claude, event: "PermissionRequest".into(), pids: vec![], payload }
    }

    #[test]
    fn reads_a_claude_permission_request() {
        let event = HookEvent::of(&envelope(json!({
            "session_id": "abc", "cwd": "C:\\code\\zuno", "hook_event_name": "PermissionRequest",
            "tool_name": "Bash", "tool_input": { "command": "cargo test" }, "permission_mode": "default"
        })));
        assert_eq!(event.kind, Some(EventKind::PermissionRequest));
        assert_eq!(event.session_id, "abc");
        assert_eq!(event.tool_name, "Bash");
        assert_eq!(event.tool_input["command"], "cargo test");
    }

    #[test]
    fn the_envelope_event_names_a_payload_without_one() {
        let event = HookEvent::of(&envelope(json!({ "session_id": "x" })));
        assert_eq!(event.kind, Some(EventKind::PermissionRequest));
        assert_eq!(HookEvent::of(&envelope(json!(null))).session_id, "");
    }

    #[test]
    fn envelopes_and_replies_round_trip() {
        let original = envelope(json!({ "a": 1 }));
        let line = serde_json::to_string(&original).unwrap();
        assert_eq!(serde_json::from_str::<Envelope>(&line).unwrap(), original);
        let reply = Reply { decision: Decision::Deny, message: Some("no".into()), ..Reply::default() };
        assert_eq!(Reply::parse(&reply.line()), reply);
        assert_eq!(Reply::parse("garbage"), Reply::pass());
        assert_eq!(Reply::parse("{}"), Reply::pass());
    }

    #[test]
    fn only_a_decided_permission_request_prints_output() {
        let allow = Reply { decision: Decision::Allow, ..Reply::default() };
        let out: Value = serde_json::from_str(&hook_output(EventKind::PermissionRequest, &allow).unwrap()).unwrap();
        assert_eq!(out["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
        assert_eq!(out["hookSpecificOutput"]["decision"]["behavior"], "allow");

        let deny = Reply { decision: Decision::Deny, message: Some("Destructive".into()), ..Reply::default() };
        let out: Value = serde_json::from_str(&hook_output(EventKind::PermissionRequest, &deny).unwrap()).unwrap();
        assert_eq!(out["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert_eq!(out["hookSpecificOutput"]["decision"]["message"], "Destructive");

        assert_eq!(hook_output(EventKind::PermissionRequest, &Reply::pass()), None);
        assert_eq!(hook_output(EventKind::PreToolUse, &allow), None);
    }

    #[test]
    fn event_names_round_trip() {
        for kind in EventKind::INSTALLED {
            assert_eq!(EventKind::parse(kind.name()), kind);
        }
        assert_eq!(EventKind::parse("PreCompact"), EventKind::Other);
    }
}
