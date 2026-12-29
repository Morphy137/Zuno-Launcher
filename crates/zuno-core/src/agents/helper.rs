//! `zuno.exe --agent-hook <event> [--agent codex] [--zuno-pipe <tag>]`: the tiny program an
//! agent's hook runs. It reads the event from stdin, hands it to the running Zuno and prints the
//! decision for the agent. It never blocks the agent when Zuno is not there: with no pipe it
//! exits at once, printing nothing, so the agent behaves as if no hook ran.

use std::{
    io::{Read as _, Write as _},
    time::Duration,
};

use super::{
    Agent, install,
    pipe::{self, PIPE_ARG},
    process::Processes,
    protocol::{Envelope, EventKind, Reply, VERSION, hook_output},
};

/// How long an event that waits for nothing may take to reach Zuno.
const EVENT_WAIT: Duration = Duration::from_secs(2);
/// Stdin larger than this is cut (the envelope is then unreadable and ignored).
const INPUT_MAX: u64 = 4 << 20;

fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// Runs the helper when `args` ask for it; returns the process exit code. Always 0: a failing
/// hook must not change what the agent does.
pub fn run_if_requested(args: &[String]) -> Option<i32> {
    let event = value_after(args, install::HOOK_ARG)?;
    let agent = match value_after(args, "--agent") {
        Some("codex") => Agent::Codex,
        Some("gemini") => Agent::Gemini,
        Some("opencode") => Agent::OpenCode,
        _ => Agent::Claude,
    };
    let pipe = pipe::name(value_after(args, PIPE_ARG));
    let mut input = String::new();
    let _ = std::io::stdin().take(INPUT_MAX).read_to_string(&mut input);
    if let Some(output) = handle(&pipe, agent, event, &input, Processes::snapshot().agent_of(std::process::id())) {
        let mut out = std::io::stdout();
        let _ = out.write_all(output.as_bytes());
        let _ = out.flush();
    }
    Some(0)
}

/// Sends the event to Zuno on `pipe` and returns what to print, if anything.
pub fn handle(pipe: &str, agent: Agent, event: &str, input: &str, pids: Vec<u32>) -> Option<String> {
    let payload = serde_json::from_str(input).unwrap_or(serde_json::Value::Null);
    let kind = EventKind::parse(event);
    let envelope = Envelope { v: VERSION, agent, event: event.to_string(), pids, payload };
    let mut line = serde_json::to_string(&envelope).ok()?;
    line.push('\n');
    // A request waits for the user (Zuno applies their timeout); the agent's own hook timeout is
    // the outer bound.
    let question = kind == EventKind::PreToolUse && envelope.payload["tool_name"] == "AskUserQuestion";
    let wait = if kind.waits() || question { None } else { Some(EVENT_WAIT) };
    let reply = Reply::parse(&pipe::request(pipe, &line, wait)?);
    hook_output(kind, &reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::protocol::Decision;

    #[test]
    fn without_zuno_the_helper_prints_nothing_at_once() {
        let pipe = pipe::name(Some(&format!("helper-none-{}", std::process::id())));
        let started = std::time::Instant::now();
        let input = r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"ls"}}"#;
        assert_eq!(handle(&pipe, Agent::Claude, "PermissionRequest", input, vec![]), None);
        assert!(started.elapsed() < Duration::from_millis(300));
    }

    #[test]
    fn a_request_prints_zunos_decision() {
        let pipe = pipe::name(Some(&format!("helper-{}", std::process::id())));
        let _server = pipe::serve(&pipe, |line, responder| {
            let envelope: Envelope = serde_json::from_str(&line).unwrap();
            let decision = match envelope.payload["tool_input"]["command"].as_str() {
                Some("rm -rf /") => Decision::Deny,
                Some("ls") => Decision::Allow,
                _ => Decision::Pass,
            };
            responder.send(&Reply { decision, ..Reply::default() }.line());
        })
        .unwrap();
        let ask = |command: &str| {
            let input = format!(
                r#"{{"session_id":"s","hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{{"command":"{command}"}}}}"#
            );
            handle(&pipe, Agent::Claude, "PermissionRequest", &input, vec![1, 2])
        };
        assert!(ask("ls").unwrap().contains("\"allow\""));
        assert!(ask("rm -rf /").unwrap().contains("\"deny\""));
        assert_eq!(ask("cargo build"), None);
        // Other events print nothing, whatever Zuno answers.
        assert_eq!(handle(&pipe, Agent::Claude, "Stop", "{}", vec![]), None);
    }

    #[test]
    fn a_question_waits_beyond_the_normal_event_deadline() {
        let pipe = pipe::name(Some(&format!("question-{}", std::process::id())));
        let _server = pipe::serve(&pipe, |_, responder| {
            std::thread::sleep(EVENT_WAIT + Duration::from_millis(250));
            responder.send(&Reply::pass().line());
        })
        .unwrap();
        let started = std::time::Instant::now();
        let input = r#"{"tool_name":"AskUserQuestion","tool_input":{"questions":[]}}"#;
        assert_eq!(handle(&pipe, Agent::Claude, "PreToolUse", input, vec![]), None);
        assert!(started.elapsed() >= EVENT_WAIT + Duration::from_millis(250));
    }

    #[test]
    fn arguments_pick_the_event_agent_and_pipe() {
        let args: Vec<String> =
            ["zuno.exe", "--agent-hook", "Stop", "--agent", "codex"].iter().map(|s| s.to_string()).collect();
        assert_eq!(value_after(&args, install::HOOK_ARG), Some("Stop"));
        assert_eq!(value_after(&args, "--agent"), Some("codex"));
        assert_eq!(value_after(&args, PIPE_ARG), None);
        assert_eq!(run_if_requested(&["zuno.exe".to_string()]), None);
    }
}
