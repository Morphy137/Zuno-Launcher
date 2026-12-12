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
        _ => Agent::Claude,
    };
    let pipe = pipe::name(value_after(args, PIPE_ARG));
    let mut input = String::new();
    let _ = std::io::stdin().take(INPUT_MAX).read_to_string(&mut input);
    if let Some(output) = handle(&pipe, agent, event, &input, ancestors()) {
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
    let wait = if kind.waits() { None } else { Some(EVENT_WAIT) };
    let reply = Reply::parse(&pipe::request(pipe, &line, wait)?);
    hook_output(kind, &reply)
}

/// This process's ancestors, nearest first (the shell, the agent, the terminal…), at most 12.
fn ancestors() -> Vec<u32> {
    use windows::Win32::{
        Foundation::CloseHandle,
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
        },
    };
    let mut parents = std::collections::HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return Vec::new() };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }
    let mut chain = Vec::new();
    let mut pid = std::process::id();
    while let Some(&parent) = parents.get(&pid) {
        if parent == 0 || chain.contains(&parent) || chain.len() >= 12 {
            break;
        }
        chain.push(parent);
        pid = parent;
    }
    chain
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
            responder.send(&Reply { decision, message: None }.line());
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
    fn arguments_pick_the_event_agent_and_pipe() {
        let args: Vec<String> =
            ["zuno.exe", "--agent-hook", "Stop", "--agent", "codex"].iter().map(|s| s.to_string()).collect();
        assert_eq!(value_after(&args, install::HOOK_ARG), Some("Stop"));
        assert_eq!(value_after(&args, "--agent"), Some("codex"));
        assert_eq!(value_after(&args, PIPE_ARG), None);
        assert_eq!(run_if_requested(&["zuno.exe".to_string()]), None);
    }
}
