//! Installs and removes Zuno's hooks in Claude Code's user settings (`settings.json`).
//!
//! Only on the user's request. The file is merged, never replaced: other keys and other hooks stay
//! as they are, Zuno's handlers are found by their `--agent-hook` argument, and uninstalling
//! removes only those (and the groups and events they leave empty). A file that cannot be read as
//! JSON is never written.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::protocol::EventKind;

/// The argument that marks Zuno's handlers.
pub const HOOK_ARG: &str = "--agent-hook";
/// Seconds Claude Code waits for a permission request or question: longer than any widget timeout (Zuno
/// answers within the user's own limit).
const REQUEST_TIMEOUT: u64 = 900;
/// Seconds for the other events, which Zuno answers at once.
const EVENT_TIMEOUT: u64 = 10;

/// Claude Code's user settings file (`CLAUDE_CONFIG_DIR` relocates it).
pub fn claude_settings_path() -> Option<PathBuf> {
    match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir).join("settings.json")),
        None => super::home().map(|h| h.join(".claude").join("settings.json")),
    }
}

/// How the hooks run Zuno.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// Absolute path of `zuno.exe`.
    pub exe: String,
    /// Arguments after the event name (`--zuno-pipe <tag>` for an isolated instance).
    pub extra: Vec<String>,
}

impl Command {
    /// The running executable, with forward slashes (accepted by every Windows API and shell).
    pub fn current() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        let mut extra = Vec::new();
        if let Some(tag) = super::pipe::isolated_tag() {
            extra.extend([super::pipe::PIPE_ARG.to_string(), tag]);
        }
        Some(Self { exe: exe.to_string_lossy().replace('\\', "/"), extra })
    }

    /// One handler in the exec form (`command` + `args`): no shell parses the path.
    fn handler(&self, event: EventKind) -> Value {
        let mut args = vec![HOOK_ARG.to_string(), event.name().to_string()];
        args.extend(self.extra.iter().cloned());
        // Claude starts the hook timer before the helper can inspect the tool name.
        let timeout = if event.waits() || event == EventKind::PreToolUse { REQUEST_TIMEOUT } else { EVENT_TIMEOUT };
        json!({ "type": "command", "command": self.exe, "args": args, "timeout": timeout })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// The file is not JSON, or not a JSON object: it is left alone.
    Unreadable,
    Io(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unreadable => f.write_str("the settings file is not valid JSON"),
            Error::Io(e) => f.write_str(e),
        }
    }
}

fn parse(text: &str) -> Result<Map<String, Value>, Error> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        _ => Err(Error::Unreadable),
    }
}

fn is_ours(handler: &Value) -> bool {
    let in_args =
        handler.get("args").and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v.as_str() == Some(HOOK_ARG)));
    let in_command = handler.get("command").and_then(Value::as_str).is_some_and(|c| c.contains(HOOK_ARG));
    in_args || in_command
}

/// Removes Zuno's handlers from `hooks`; groups and events left empty go too. Returns how many.
fn strip(hooks: &mut Map<String, Value>) -> usize {
    let mut removed = 0;
    for groups in hooks.values_mut() {
        let Some(groups) = groups.as_array_mut() else { continue };
        for group in groups.iter_mut() {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else { continue };
            let before = handlers.len();
            handlers.retain(|h| !is_ours(h));
            removed += before - handlers.len();
        }
        groups.retain(|g| g.get("hooks").and_then(Value::as_array).is_none_or(|h| !h.is_empty()));
    }
    hooks.retain(|_, groups| groups.as_array().is_none_or(|g| !g.is_empty()));
    removed
}

/// The settings text with Zuno's hooks added (replacing older ones of Zuno), and the events added.
pub fn install(text: &str, command: &Command) -> Result<(String, Vec<&'static str>), Error> {
    let mut root = parse(text)?;
    let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    if !hooks.is_object() {
        return Err(Error::Unreadable);
    }
    let hooks = hooks.as_object_mut().expect("checked above");
    strip(hooks);
    let mut added = Vec::new();
    for event in EventKind::INSTALLED {
        let groups = hooks.entry(event.name()).or_insert_with(|| Value::Array(Vec::new()));
        let Some(groups) = groups.as_array_mut() else { return Err(Error::Unreadable) };
        groups.push(json!({ "hooks": [command.handler(event)] }));
        added.push(event.name());
    }
    Ok((to_text(root), added))
}

/// The settings text without Zuno's hooks, and how many handlers were removed.
pub fn uninstall(text: &str) -> Result<(String, usize), Error> {
    let mut root = parse(text)?;
    let removed = match root.get_mut("hooks").and_then(Value::as_object_mut) {
        Some(hooks) => strip(hooks),
        None => 0,
    };
    if root.get("hooks").and_then(Value::as_object).is_some_and(Map::is_empty) {
        root.remove("hooks");
    }
    Ok((to_text(root), removed))
}

/// Whether Zuno's hooks are in the file, and whether they run `command` (else they need a
/// reinstall: Zuno moved or the events changed).
pub fn status(text: &str, command: &Command) -> Status {
    let Ok(root) = parse(text) else { return Status::Unreadable };
    let Some(hooks) = root.get("hooks").and_then(Value::as_object) else { return Status::Missing };
    let ours = |event: EventKind| {
        hooks.get(event.name()).and_then(Value::as_array).into_iter().flatten().any(|group| {
            group.get("hooks").and_then(Value::as_array).into_iter().flatten().any(|h| *h == command.handler(event))
        })
    };
    let any = hooks
        .values()
        .filter_map(Value::as_array)
        .flatten()
        .any(|group| group.get("hooks").and_then(Value::as_array).into_iter().flatten().any(is_ours));
    match (EventKind::INSTALLED.into_iter().all(ours), any) {
        (true, _) => Status::Installed,
        (false, true) => Status::Outdated,
        (false, false) => Status::Missing,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Installed,
    /// Zuno's hooks are there but run another path or miss events.
    Outdated,
    Missing,
    Unreadable,
}

/// The JSON block Install adds, to show before installing.
pub fn preview(command: &Command) -> String {
    let mut hooks = Map::new();
    for event in EventKind::INSTALLED {
        hooks.insert(event.name().into(), json!([{ "hooks": [command.handler(event)] }]));
    }
    to_text(Map::from_iter([("hooks".to_string(), Value::Object(hooks))]))
}

fn to_text(root: Map<String, Value>) -> String {
    let mut text = serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default();
    text.push('\n');
    text
}

/// Reads the file at `path` (missing: empty), applies `change` and writes it back atomically when
/// the text changes. The previous file is kept as `settings.json.zuno-backup`.
pub fn edit_file<T>(path: &Path, change: impl FnOnce(&str) -> Result<(String, T), Error>) -> Result<T, Error> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(Error::Io(e.to_string())),
    };
    let (next, result) = change(&text)?;
    if next == text {
        return Ok(result);
    }
    let io = |e: std::io::Error| Error::Io(e.to_string());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    if !text.is_empty() {
        std::fs::write(path.with_extension("json.zuno-backup"), &text).map_err(io)?;
    }
    let temp = path.with_extension("json.zuno-tmp");
    std::fs::write(&temp, next).map_err(io)?;
    std::fs::rename(&temp, path).map_err(io)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command() -> Command {
        Command { exe: "C:/Apps/Zuno/zuno.exe".into(), extra: Vec::new() }
    }

    const EXISTING: &str = r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash", "hooks": [ { "type": "command", "command": "~/guard.sh" } ] }
    ],
    "PostToolUse": [
      { "hooks": [ { "type": "command", "command": "prettier --write" } ] }
    ]
  },
  "permissions": { "allow": ["Bash(git status)"] }
}"#;

    #[test]
    fn install_merges_without_clobbering() {
        let (text, added) = install(EXISTING, &command()).unwrap();
        assert_eq!(added.len(), EventKind::INSTALLED.len());
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["model"], "opus");
        assert_eq!(root["permissions"]["allow"][0], "Bash(git status)");
        let pre = root["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 2);
        assert_eq!(pre[0]["hooks"][0]["command"], "~/guard.sh");
        assert_eq!(pre[1]["hooks"][0]["args"], json!(["--agent-hook", "PreToolUse"]));
        assert_eq!(root["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], REQUEST_TIMEOUT);
        // Keys keep their order: the user's file reads the same.
        assert!(text.find("\"model\"").unwrap() < text.find("\"hooks\"").unwrap());
        assert_eq!(status(&text, &command()), Status::Installed);
    }

    #[test]
    fn an_old_pre_tool_timeout_needs_reinstallation_even_with_the_same_executable() {
        let command = Command {
            exe: "C:/Program Files/Zuno Launcher/zuno.exe".into(),
            extra: vec!["--zuno-pipe".into(), "qa agents".into()],
        };
        let mut root: Value = serde_json::from_str(&preview(&command)).unwrap();
        let handler = &mut root["hooks"]["PreToolUse"][0]["hooks"][0];
        assert_eq!(handler["command"], command.exe);
        assert_eq!(handler["args"], json!(["--agent-hook", "PreToolUse", "--zuno-pipe", "qa agents"]));
        assert_eq!(handler["timeout"], REQUEST_TIMEOUT);
        handler["timeout"] = json!(EVENT_TIMEOUT);
        let old = root.to_string();
        assert_eq!(status(&old, &command), Status::Outdated);
        let (new, _) = install(&old, &command).unwrap();
        assert_eq!(new, preview(&command));
        assert_eq!(status(&new, &command), Status::Installed);
    }

    #[test]
    fn reinstalling_replaces_zuno_hooks_only() {
        let (once, _) = install(EXISTING, &command()).unwrap();
        let (twice, _) = install(&once, &command()).unwrap();
        assert_eq!(once, twice);
        let moved = Command { exe: "D:/Zuno/zuno.exe".into(), extra: vec!["--zuno-pipe".into(), "qa".into()] };
        assert_eq!(status(&once, &moved), Status::Outdated);
        let (text, _) = install(&once, &moved).unwrap();
        let root: Value = serde_json::from_str(&text).unwrap();
        let pre = root["hooks"]["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), 2);
        assert_eq!(pre[1]["hooks"][0]["command"], "D:/Zuno/zuno.exe");
        assert_eq!(status(&text, &moved), Status::Installed);
    }

    #[test]
    fn uninstall_removes_only_zuno_entries() {
        let (installed, _) = install(EXISTING, &command()).unwrap();
        let (text, removed) = uninstall(&installed).unwrap();
        assert_eq!(removed, EventKind::INSTALLED.len());
        let before: Value = serde_json::from_str(EXISTING).unwrap();
        let after: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(before, after);
        assert_eq!(status(&text, &command()), Status::Missing);
    }

    #[test]
    fn a_handler_sharing_a_group_with_ours_stays() {
        let shared = r#"{ "hooks": { "Stop": [ { "hooks": [
            { "type": "command", "command": "say done" },
            { "type": "command", "command": "C:/z/zuno.exe", "args": ["--agent-hook", "Stop"] } ] } ] } }"#;
        let (text, removed) = uninstall(shared).unwrap();
        assert_eq!(removed, 1);
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["hooks"]["Stop"][0]["hooks"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn empty_and_missing_files_work_and_broken_ones_are_refused() {
        let (text, _) = install("", &command()).unwrap();
        assert_eq!(status(&text, &command()), Status::Installed);
        let (text, removed) = uninstall(&text).unwrap();
        assert_eq!((text.trim(), removed), ("{}", EventKind::INSTALLED.len()));
        assert_eq!(install("{ not json", &command()), Err(Error::Unreadable));
        assert_eq!(install("[1, 2]", &command()), Err(Error::Unreadable));
        assert_eq!(uninstall("{ not json"), Err(Error::Unreadable));
        assert_eq!(status("{ not json", &command()), Status::Unreadable);
        assert_eq!(install(r#"{ "hooks": 3 }"#, &command()), Err(Error::Unreadable));
    }

    #[test]
    fn edit_file_writes_atomically_with_a_backup() {
        let dir = std::env::temp_dir().join(format!("zuno-agents-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("settings.json");
        edit_file(&path, |t| install(t, &command())).unwrap();
        assert_eq!(status(&std::fs::read_to_string(&path).unwrap(), &command()), Status::Installed);
        assert!(!path.with_extension("json.zuno-backup").exists());
        edit_file(&path, uninstall).unwrap();
        assert!(path.with_extension("json.zuno-backup").exists());
        assert_eq!(std::fs::read_to_string(&path).unwrap().trim(), "{}");
        std::fs::write(&path, "{ broken").unwrap();
        assert!(edit_file(&path, |t| install(t, &command())).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_preview_is_what_install_adds() {
        let preview: Value = serde_json::from_str(&preview(&command())).unwrap();
        let (text, _) = install("", &command()).unwrap();
        assert_eq!(preview, serde_json::from_str::<Value>(&text).unwrap());
    }
}
