//! Installs and removes Zuno's hooks in Claude Code and Codex user settings.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Claude,
    Codex,
}

impl Target {
    pub fn path(self) -> Option<PathBuf> {
        match self {
            Self::Claude => match std::env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()) {
                Some(dir) => Some(PathBuf::from(dir).join("settings.json")),
                None => super::home().map(|h| h.join(".claude").join("settings.json")),
            },
            Self::Codex => Some(super::codex::sessions_root()?.with_file_name("hooks.json")),
        }
    }

    fn events(self) -> &'static [EventKind] {
        match self {
            Self::Claude => &EventKind::INSTALLED,
            Self::Codex => &[EventKind::PermissionRequest],
        }
    }
}

/// How the hooks run Zuno.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    target: Target,
    /// Absolute path of `zuno.exe`.
    pub exe: String,
    /// Arguments after the event name (`--zuno-pipe <tag>` for an isolated instance).
    pub extra: Vec<String>,
}

impl Command {
    /// The running executable, with forward slashes (accepted by every Windows API and shell).
    pub fn current(target: Target) -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        if target == Target::Codex {
            let dir = crate::placement::windows_dir();
            if !Path::new(&dir).is_absolute()
                || !dir.chars().all(|c| c.is_alphanumeric() || matches!(c, ':' | '\\' | '/' | '-' | '_'))
            {
                return None;
            }
        }
        let mut extra = Vec::new();
        if let Some(tag) = super::pipe::isolated_tag() {
            extra.extend([super::pipe::PIPE_ARG.to_string(), tag]);
        }
        Some(Self { target, exe: exe.to_string_lossy().replace('\\', "/"), extra })
    }

    /// Claude Code uses the exec form (`command` + `args`): no shell parses the path.
    fn handler(&self, event: EventKind) -> Value {
        if self.target == Target::Codex {
            // Codex passes one command string to cmd /C or PowerShell -Command. Use an
            // absolute interpreter path so the project directory cannot supply powershell.exe.
            let shell = crate::placement::windows_dir().replace('\\', "/");
            let exe = powershell_literal(&self.exe);
            let mut command = format!(
                r#"{shell}/System32/WindowsPowerShell/v1.0/powershell.exe -NoLogo -NoProfile -NonInteractive -Command "& {exe} {HOOK_ARG} PermissionRequest --agent codex"#
            );
            for arg in &self.extra {
                command.push(' ');
                command.push_str(&powershell_literal(arg));
            }
            command.push('"');
            return json!({ "type": "command", "command": command, "timeout": REQUEST_TIMEOUT });
        }
        let mut args = vec![HOOK_ARG.to_string(), event.name().to_string()];
        args.extend(self.extra.iter().cloned());
        // Claude starts the hook timer before the helper can inspect the tool name.
        let timeout = if event.waits() || event == EventKind::PreToolUse { REQUEST_TIMEOUT } else { EVENT_TIMEOUT };
        json!({ "type": "command", "command": self.exe, "args": args, "timeout": timeout })
    }
}

// Single quotes protect the inner PowerShell script. Keep expansions and double
// quotes out of the outer command string, including cmd's %VAR% and delayed !VAR!.
fn powershell_literal(value: &str) -> String {
    let mut literal = String::from("'");
    for c in value.chars() {
        match c {
            '\'' => literal.push_str("''"),
            '"' | '$' | '%' | '!' | '`' | '\r' | '\n' | '\u{2018}'..='\u{201f}' => {
                literal.push_str(&format!("'+[char]{}+'", c as u32))
            }
            _ => literal.push(c),
        }
    }
    literal.push('\'');
    if literal.contains("'+[char]") { format!("({literal})") } else { literal }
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

fn is_ours(target: Target, handler: &Value) -> bool {
    if target == Target::Codex {
        return handler["type"] == "command"
            && handler["command"].as_str().is_some_and(|c| {
                c.contains(
                r#"/System32/WindowsPowerShell/v1.0/powershell.exe -NoLogo -NoProfile -NonInteractive -Command "& "#,
            ) && c.contains(" --agent-hook PermissionRequest --agent codex")
            });
    }
    let in_args =
        handler.get("args").and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v.as_str() == Some(HOOK_ARG)));
    let in_command = handler.get("command").and_then(Value::as_str).is_some_and(|c| c.contains(HOOK_ARG));
    in_args || in_command
}

/// Removes Zuno's handlers from `hooks`; groups and events left empty go too. Returns how many.
fn strip(target: Target, hooks: &mut Map<String, Value>) -> usize {
    let mut removed = 0;
    hooks.retain(|event, groups| {
        if target == Target::Codex && event != "PermissionRequest" {
            return true;
        }
        let Some(groups) = groups.as_array_mut() else { return true };
        let before = groups.len();
        groups.retain_mut(|group| {
            let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let count = handlers.len();
            handlers.retain(|h| !is_ours(target, h));
            removed += count - handlers.len();
            count == 0 || !handlers.is_empty()
        });
        before == 0 || !groups.is_empty()
    });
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
    strip(command.target, hooks);
    let mut added = Vec::new();
    for &event in command.target.events() {
        let groups = hooks.entry(event.name()).or_insert_with(|| Value::Array(Vec::new()));
        let Some(groups) = groups.as_array_mut() else { return Err(Error::Unreadable) };
        groups.push(json!({ "hooks": [command.handler(event)] }));
        added.push(event.name());
    }
    Ok((to_text(root), added))
}

/// The settings text without Zuno's hooks, and how many handlers were removed.
pub fn uninstall(text: &str, target: Target) -> Result<(String, usize), Error> {
    let mut root = parse(text)?;
    let removed = match root.get_mut("hooks").and_then(Value::as_object_mut) {
        Some(hooks) => strip(target, hooks),
        None => 0,
    };
    if removed > 0 && root.get("hooks").and_then(Value::as_object).is_some_and(Map::is_empty) {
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
    let any = hooks.values().filter_map(Value::as_array).flatten().any(|group| {
        group.get("hooks").and_then(Value::as_array).into_iter().flatten().any(|h| is_ours(command.target, h))
    });
    match (command.target.events().iter().copied().all(ours), any) {
        (true, _) if command.target == Target::Claude && root.get("disableAllHooks") == Some(&Value::Bool(true)) => {
            Status::Disabled
        }
        (true, _) => Status::Installed,
        (false, true) => Status::Outdated,
        (false, false) => Status::Missing,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Installed,
    Disabled,
    /// Zuno's hooks are there but run another path or miss events.
    Outdated,
    Missing,
    Unreadable,
}

/// The JSON block Install adds, to show before installing.
pub fn preview(command: &Command) -> String {
    let mut hooks = Map::new();
    for &event in command.target.events() {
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
        Command { target: Target::Claude, exe: "C:/Apps/Zuno/zuno.exe".into(), extra: Vec::new() }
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
    fn disabled_claude_hooks_are_not_reported_as_active() {
        let (text, _) = install(r#"{"disableAllHooks":true}"#, &command()).unwrap();
        assert_eq!(status(&text, &command()), Status::Disabled);
    }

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
            target: Target::Claude,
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
    fn codex_only_adds_a_permission_hook_and_leaves_other_handlers_alone() {
        let command = Command {
            target: Target::Codex,
            exe: "C:/Program Files/O'Brien & Co/Zuno/zuno.exe".into(),
            extra: vec!["--zuno-pipe".into(), "qa agents".into()],
        };
        let existing = r#"{"description":"mine","hooks":{"Stop":[],"PermissionRequest":[{"hooks":[{"type":"command","command":"other --agent-hook"}]}]}}"#;
        let (text, events) = install(existing, &command).unwrap();
        assert_eq!(events, ["PermissionRequest"]);
        assert_eq!(status(&text, &command), Status::Installed);
        let root: Value = serde_json::from_str(&text).unwrap();
        let handler = &root["hooks"]["PermissionRequest"][1]["hooks"][0];
        assert_eq!(handler["timeout"], REQUEST_TIMEOUT);
        assert!(handler["command"].as_str().unwrap().contains(
            "'C:/Program Files/O''Brien & Co/Zuno/zuno.exe' --agent-hook PermissionRequest --agent codex '--zuno-pipe' 'qa agents'"
        ));
        assert_eq!(install(&text, &command).unwrap().0, text);
        let (clean, count) = uninstall(&text, Target::Codex).unwrap();
        assert_eq!(count, 1);
        assert_eq!(serde_json::from_str::<Value>(&clean).unwrap(), serde_json::from_str::<Value>(existing).unwrap());
    }

    #[test]
    fn reinstalling_replaces_zuno_hooks_only() {
        let (once, _) = install(EXISTING, &command()).unwrap();
        let (twice, _) = install(&once, &command()).unwrap();
        assert_eq!(once, twice);
        let moved = Command {
            target: Target::Claude,
            exe: "D:/Zuno/zuno.exe".into(),
            extra: vec!["--zuno-pipe".into(), "qa".into()],
        };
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
        let (text, removed) = uninstall(&installed, Target::Claude).unwrap();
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
        let (text, removed) = uninstall(shared, Target::Claude).unwrap();
        assert_eq!(removed, 1);
        let root: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(root["hooks"]["Stop"][0]["hooks"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn empty_and_missing_files_work_and_broken_ones_are_refused() {
        let (text, _) = install("", &command()).unwrap();
        assert_eq!(status(&text, &command()), Status::Installed);
        let (text, removed) = uninstall(&text, Target::Claude).unwrap();
        assert_eq!((text.trim(), removed), ("{}", EventKind::INSTALLED.len()));
        assert_eq!(install("{ not json", &command()), Err(Error::Unreadable));
        assert_eq!(install("[1, 2]", &command()), Err(Error::Unreadable));
        assert_eq!(uninstall("{ not json", Target::Claude), Err(Error::Unreadable));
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
        edit_file(&path, |t| uninstall(t, Target::Claude)).unwrap();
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
