//! The rules engine: which category a tool call falls in, what the user's rules say about it, and
//! how it reads in one line. Pure.

use serde_json::Value;

use crate::widgets::agents::{AgentsSettings, Category, Requests, Rule};

/// What Zuno does with a permission request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Deny,
    /// Ask the user in the widget.
    Ask,
    /// Leave it to the agent's own prompt.
    Pass,
}

/// The verdict of the user's rules for `category`. `allowed_for_session` lists categories the user
/// allowed for the rest of this session (the shield button).
pub fn verdict(settings: &AgentsSettings, category: Category, allowed_for_session: &[Category]) -> Verdict {
    if allowed_for_session.contains(&category) && category != Category::Destructive {
        return Verdict::Allow;
    }
    match settings.rules.get(category) {
        Rule::Allow => Verdict::Allow,
        Rule::Deny => Verdict::Deny,
        Rule::Ask if settings.requests == Requests::Widget => Verdict::Ask,
        Rule::Ask => Verdict::Pass,
    }
}

/// A Codex escalation can lift the sandbox even for an otherwise allowed read or test.
pub fn permission(agent: super::Agent, settings: &AgentsSettings, category: Category, allowed: &[Category]) -> Verdict {
    let result = verdict(settings, category, allowed);
    if agent == super::Agent::Codex && result == Verdict::Allow {
        if settings.requests == Requests::Widget { Verdict::Ask } else { Verdict::Pass }
    } else {
        result
    }
}

/// How severe a category is, to rank the parts of a compound command.
fn severity(category: Category) -> u8 {
    match category {
        Category::ReadFiles => 0,
        Category::RunTests => 1,
        Category::EditFiles => 2,
        Category::OtherCommands => 3,
        Category::Network => 4,
        Category::Destructive => 5,
    }
}

/// The category of a tool call.
pub fn classify(tool: &str, input: &Value) -> Category {
    match tool {
        "Read" | "Glob" | "Grep" | "LS" | "NotebookRead" | "TodoRead" | "view_image" => Category::ReadFiles,
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "apply_patch" => Category::EditFiles,
        "WebFetch" | "WebSearch" | "web_search" => Category::Network,
        "Bash" | "PowerShell" | "shell" | "shell_command" | "exec_command" | "local_shell" => {
            command_category(&command_text(input))
        }
        _ => Category::OtherCommands,
    }
}

/// The command of a shell tool call, as one line (Codex passes it as a list of arguments).
pub fn command_text(input: &Value) -> String {
    match input.get("command").or_else(|| input.get("cmd")) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => {
            let parts: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
            // `["bash", "-lc", "cargo test"]` runs its last part.
            match parts.as_slice() {
                [shell, flag, script] if is_shell(shell) && flag.starts_with('-') => script.to_string(),
                _ => parts.join(" "),
            }
        }
        _ => String::new(),
    }
}

fn is_shell(program: &str) -> bool {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
    matches!(name.trim_end_matches(".exe"), "bash" | "sh" | "zsh" | "pwsh" | "powershell" | "cmd")
}

/// The category of a shell command: the most severe of its parts (`a && b | c`).
pub fn command_category(command: &str) -> Category {
    let lower = command.to_ascii_lowercase();
    if is_destructive(&lower) {
        return Category::Destructive;
    }
    lower
        .split(['\n', ';', '|', '&'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(part_category)
        .max_by_key(|c| severity(*c))
        .unwrap_or(Category::OtherCommands)
}

fn is_destructive(command: &str) -> bool {
    let words: Vec<&str> = command.split_whitespace().collect();
    let has = |w: &str| words.contains(&w);
    let rm_recursive = words
        .windows(2)
        .any(|pair| pair[0] == "rm" && pair[1].starts_with('-') && pair[1].contains('r') && !pair[1].starts_with("--"))
        || words.windows(2).any(|p| p[0] == "rm" && (p[1] == "--recursive" || p[1] == "--force"));
    let git_force = command.contains("git push")
        && (has("-f") || has("--force") || command.contains("--force-with-lease") || command.contains(" +"));
    rm_recursive
        || git_force
        || command.contains("git reset --hard")
        || command.contains("git clean -f")
        || command.contains("git clean -d")
        || (command.contains("remove-item") && (command.contains("-recurse") || command.contains("-force")))
        || command.contains("rmdir /s")
        || command.contains("rd /s")
        || command.contains("del /s")
        || command.contains("del /f")
        || command.contains("drop table")
        || command.contains("drop database")
        || command.contains("truncate table")
        || command.contains("mkfs")
        || command.contains("dd if=")
        || command.contains("format-volume")
        || command.contains("diskpart")
        || command.contains("chmod -r 777")
        || command.contains("shutdown ")
        || command.contains(":(){")
}

fn part_category(part: &str) -> Category {
    let words: Vec<&str> = part.split_whitespace().collect();
    let Some(&first) = words.first() else { return Category::OtherCommands };
    let program = first.rsplit(['/', '\\']).next().unwrap_or(first).trim_end_matches(".exe");
    let second = words.get(1).copied().unwrap_or("");
    let third = words.get(2).copied().unwrap_or("");
    match program {
        "curl" | "wget" | "invoke-webrequest" | "iwr" | "invoke-restmethod" | "irm" | "ssh" | "scp" | "rsync"
        | "ftp" | "nc" | "gh" => Category::Network,
        "git" if matches!(second, "clone" | "fetch" | "pull" | "push" | "ls-remote" | "submodule") => Category::Network,
        "npm" | "pnpm" | "yarn" | "bun" if matches!(second, "install" | "i" | "add" | "ci" | "update" | "publish") => {
            Category::Network
        }
        "pip" | "pip3" | "uv" | "poetry" if matches!(second, "install" | "add" | "sync") => Category::Network,
        "cargo" if matches!(second, "install" | "add" | "update" | "publish" | "fetch") => Category::Network,
        "cargo" if matches!(second, "test" | "nextest") => Category::RunTests,
        "npm" | "pnpm" | "yarn" | "bun" if second == "test" || (second == "run" && third.starts_with("test")) => {
            Category::RunTests
        }
        "pytest" | "jest" | "vitest" | "mocha" | "ctest" | "phpunit" | "rspec" => Category::RunTests,
        "python" | "python3" | "py" if second == "-m" && matches!(third, "pytest" | "unittest") => Category::RunTests,
        "go" | "dotnet" | "mvn" | "gradle" | "deno" | "mix" if second == "test" => Category::RunTests,
        "npx" if matches!(second, "jest" | "vitest" | "mocha" | "playwright") => Category::RunTests,
        "cat" | "ls" | "dir" | "head" | "tail" | "less" | "more" | "grep" | "rg" | "find" | "fd" | "pwd" | "echo"
        | "type" | "wc" | "which" | "where" | "tree" | "stat" | "get-content" | "get-childitem" | "gc" | "gci"
        | "select-string" | "sls" => Category::ReadFiles,
        "git" if matches!(second, "status" | "log" | "diff" | "show" | "branch" | "blame" | "rev-parse" | "grep") => {
            Category::ReadFiles
        }
        _ => Category::OtherCommands,
    }
}

/// What a tool call is doing, for the session's current line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Command,
    Edit,
    Read,
    Search,
    Web,
    Other,
}

/// The kind and the one-line text of a tool call (`cargo test`, `docs/decisions.md`).
pub fn describe(tool: &str, input: &Value) -> (Doing, String) {
    let text = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let path = || {
        let path = text("file_path");
        if path.is_empty() { text("notebook_path") } else { path }
    };
    match tool {
        "Bash" | "PowerShell" | "shell" | "shell_command" | "exec_command" | "local_shell" => {
            (Doing::Command, command_text(input).lines().next().unwrap_or_default().to_string())
        }
        "AskUserQuestion" => (Doing::Other, input["questions"][0]["question"].as_str().unwrap_or(tool).to_owned()),
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => (Doing::Edit, path()),
        "apply_patch" => (Doing::Edit, patch_files(&text("input")).into_iter().next().unwrap_or_default()),
        "Read" | "NotebookRead" => (Doing::Read, path()),
        "Grep" => (Doing::Search, text("pattern")),
        "Glob" => (Doing::Search, text("pattern")),
        "WebFetch" => (Doing::Web, text("url")),
        "WebSearch" | "web_search" => (Doing::Web, text("query")),
        _ => (Doing::Other, tool.to_string()),
    }
}

/// What a permission request asks for: like [`describe`], but with every line of a command, since
/// the first one alone may hide what would be allowed.
pub fn request_text(tool: &str, input: &Value) -> String {
    let text = match describe(tool, input) {
        (Doing::Command, _) => command_text(input).trim().to_string(),
        (Doing::Edit, _) if tool == "apply_patch" => {
            input["command"].as_str().or_else(|| input["input"].as_str()).unwrap_or(tool).to_owned()
        }
        (Doing::Other, _) if tool.starts_with("mcp__") => format!("{tool}\n{input}"),
        (_, text) if text.is_empty() => tool.to_owned(),
        (_, text) => text,
    };
    match input["description"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(reason) => format!("{text}\n\n{reason}"),
        None => text,
    }
}

/// Lines added and removed by an edit tool call, and the file it touched.
pub fn diff_of(tool: &str, input: &Value) -> (u32, u32, Vec<String>) {
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let lines = |s: &str| if s.is_empty() { 0 } else { s.lines().count() as u32 };
    let file = text(input, "file_path");
    let files = if file.is_empty() { Vec::new() } else { vec![file] };
    match tool {
        "Edit" => (lines(&text(input, "new_string")), lines(&text(input, "old_string")), files),
        "MultiEdit" => {
            let edits = input.get("edits").and_then(Value::as_array).cloned().unwrap_or_default();
            let added = edits.iter().map(|e| lines(&text(e, "new_string"))).sum();
            let removed = edits.iter().map(|e| lines(&text(e, "old_string"))).sum();
            (added, removed, files)
        }
        "Write" => (lines(&text(input, "content")), 0, files),
        "apply_patch" => {
            let patch = text(input, "input");
            let patch = if patch.is_empty() { text(input, "patch") } else { patch };
            patch_diff(&patch)
        }
        _ => (0, 0, Vec::new()),
    }
}

/// Lines added, removed and files of a unified or Codex patch.
pub fn patch_diff(patch: &str) -> (u32, u32, Vec<String>) {
    let mut added = 0;
    let mut removed = 0;
    for line in patch.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if line.starts_with('+') {
            added += 1;
        } else if line.starts_with('-') {
            removed += 1;
        }
    }
    (added, removed, patch_files(patch))
}

fn patch_files(patch: &str) -> Vec<String> {
    const MARKS: [&str; 4] = ["*** Update File: ", "*** Add File: ", "*** Delete File: ", "+++ b/"];
    patch
        .lines()
        .filter_map(|line| MARKS.iter().find_map(|m| line.strip_prefix(m)))
        .map(|f| f.trim().to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn bash(command: &str) -> Category {
        classify("Bash", &json!({ "command": command }))
    }

    #[test]
    fn a_codex_permission_shows_the_full_patch_and_reason() {
        let input = json!({"command":"*** Begin Patch\n+change\n*** End Patch","description":"Update settings"});
        assert_eq!(request_text("apply_patch", &input), "*** Begin Patch\n+change\n*** End Patch\n\nUpdate settings");
    }

    #[test]
    fn tools_fall_in_their_category() {
        assert_eq!(classify("Read", &json!({ "file_path": "a.rs" })), Category::ReadFiles);
        assert_eq!(classify("Grep", &json!({})), Category::ReadFiles);
        assert_eq!(classify("Edit", &json!({})), Category::EditFiles);
        assert_eq!(classify("Write", &json!({})), Category::EditFiles);
        assert_eq!(classify("WebFetch", &json!({})), Category::Network);
        assert_eq!(classify("mcp__github__create_issue", &json!({})), Category::OtherCommands);
    }

    #[test]
    fn shell_commands_are_classified_by_what_they_run() {
        assert_eq!(bash("cargo test -p zuno-core --lib widgets::kinds"), Category::RunTests);
        assert_eq!(bash("npm run test:unit"), Category::RunTests);
        assert_eq!(bash("python -m pytest -q"), Category::RunTests);
        assert_eq!(bash("git status"), Category::ReadFiles);
        assert_eq!(bash("cat README.md | head -20"), Category::ReadFiles);
        assert_eq!(bash("curl https://example.com"), Category::Network);
        assert_eq!(bash("npm install left-pad"), Category::Network);
        assert_eq!(bash("cargo build"), Category::OtherCommands);
        assert_eq!(bash(""), Category::OtherCommands);
    }

    #[test]
    fn the_most_severe_part_of_a_compound_command_wins() {
        assert_eq!(bash("cargo test && git push"), Category::Network);
        assert_eq!(bash("ls; cargo build"), Category::OtherCommands);
        assert_eq!(bash("git status && rm -rf target"), Category::Destructive);
    }

    #[test]
    fn destructive_commands_are_caught() {
        for command in [
            "rm -rf node_modules",
            "rm -r build",
            "rm -fr /tmp/x",
            "git push --force origin main",
            "git push -f",
            "git reset --hard HEAD~3",
            "git clean -fdx",
            "Remove-Item -Recurse -Force .\\dist",
            "rmdir /s /q build",
            "psql -c 'DROP TABLE users'",
        ] {
            assert_eq!(bash(command), Category::Destructive, "{command}");
        }
        assert_eq!(bash("rm notes.txt"), Category::OtherCommands);
        assert_eq!(bash("git push origin feature/x"), Category::Network);
    }

    #[test]
    fn codex_argument_lists_run_their_script() {
        let input = json!({ "command": ["bash", "-lc", "cargo test"] });
        assert_eq!(command_text(&input), "cargo test");
        assert_eq!(classify("shell", &input), Category::RunTests);
        assert_eq!(command_text(&json!({ "command": ["git", "status"] })), "git status");
    }

    #[test]
    fn codex_escalations_require_an_explicit_choice() {
        let mut settings = AgentsSettings::default();
        let codex = crate::agents::Agent::Codex;
        assert_eq!(permission(codex, &settings, Category::RunTests, &[]), Verdict::Ask);
        assert_eq!(permission(codex, &settings, Category::Destructive, &[]), Verdict::Deny);
        settings.requests = Requests::Terminal;
        assert_eq!(permission(codex, &settings, Category::ReadFiles, &[]), Verdict::Pass);
    }

    #[test]
    fn verdicts_follow_rules_requests_and_session_allows() {
        let mut settings = AgentsSettings::default();
        assert_eq!(verdict(&settings, Category::ReadFiles, &[]), Verdict::Allow);
        assert_eq!(verdict(&settings, Category::Destructive, &[]), Verdict::Deny);
        assert_eq!(verdict(&settings, Category::EditFiles, &[]), Verdict::Ask);
        assert_eq!(verdict(&settings, Category::EditFiles, &[Category::EditFiles]), Verdict::Allow);
        // The shield never unlocks destructive commands.
        assert_eq!(verdict(&settings, Category::Destructive, &[Category::Destructive]), Verdict::Deny);
        settings.requests = Requests::Terminal;
        assert_eq!(verdict(&settings, Category::EditFiles, &[]), Verdict::Pass);
        assert_eq!(verdict(&settings, Category::RunTests, &[]), Verdict::Allow);
    }

    #[test]
    fn describes_and_counts_edits() {
        assert_eq!(describe("Bash", &json!({ "command": "cargo test\n--lib" })), (Doing::Command, "cargo test".into()));
        assert_eq!(describe("Edit", &json!({ "file_path": "docs/a.md" })), (Doing::Edit, "docs/a.md".into()));
        assert_eq!(describe("Grep", &json!({ "pattern": "widgets::kinds" })).0, Doing::Search);
        let edit = json!({ "file_path": "a.rs", "old_string": "a\nb", "new_string": "a\nb\nc" });
        assert_eq!(diff_of("Edit", &edit), (3, 2, vec!["a.rs".to_string()]));
        let multi = json!({ "file_path": "a.rs", "edits": [
            { "old_string": "x", "new_string": "y\nz" }, { "old_string": "p\nq", "new_string": "" } ] });
        assert_eq!(diff_of("MultiEdit", &multi), (2, 3, vec!["a.rs".to_string()]));
        let patch = "*** Begin Patch\n*** Update File: src/lib.rs\n@@\n-old\n+new\n+more\n*** End Patch";
        assert_eq!(patch_diff(patch), (2, 1, vec!["src/lib.rs".to_string()]));
    }
}
