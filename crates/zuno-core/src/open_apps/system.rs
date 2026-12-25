//! Which processes are Windows' own or out of the user's reach, so no list shows them unless the
//! user asks for them. A rule about what a process is, not a list of names. Pure.

use super::is_protected;

/// What the rule needs to know about a process.
#[derive(Clone, Copy, Debug, Default)]
pub struct Process<'a> {
    /// Image file name.
    pub name: &'a str,
    /// Lower-cased image path; empty when Windows does not let it be read.
    pub path: &'a str,
    /// Lower-cased AUMID of a packaged program.
    pub aumid: Option<&'a str>,
    /// It runs among the services, apart from the user's session.
    pub service: bool,
    /// Windows would let Zuno end it.
    pub endable: bool,
    /// The host of a web view is a system process (its views are part of it).
    pub system_host: bool,
}

/// Publisher of the packages that are part of Windows (its shell, search and widgets). The apps
/// Microsoft ships in the Store have another one.
const WINDOWS_PUBLISHER: &str = "_cw5n1h2txyewy";

/// Windows programs that only run what the user wrote or started.
const SCRIPT_HOSTS: [&str; 6] = ["cmd.exe", "cscript.exe", "mshta.exe", "powershell.exe", "wscript.exe", "wsl.exe"];

/// Whether a process without a window is one the user neither started nor can close.
/// `windows` is the lower-cased Windows folder; `company` reads who made the image, which takes a
/// look at the file, so it is asked only when it decides.
pub fn is_system(process: &Process, windows: &str, company: impl FnOnce() -> Option<String>) -> bool {
    if process.service || !process.endable || process.path.is_empty() || is_protected(process.name) {
        return true;
    }
    if process.aumid.is_some_and(|a| a.contains(WINDOWS_PUBLISHER)) || process.path.contains(WINDOWS_PUBLISHER) {
        return true;
    }
    if process.system_host && process.name.eq_ignore_ascii_case("msedgewebview2.exe") {
        return true;
    }
    let in_windows = process.path.strip_prefix(windows).is_some_and(|rest| rest.starts_with('\\'));
    let script = SCRIPT_HOSTS.iter().any(|s| s.eq_ignore_ascii_case(process.name));
    in_windows && !script && company().is_none_or(|c| c.to_ascii_lowercase().contains("microsoft"))
}

/// Whether a program is a piece of Windows even while it shows a window: the Start menu or the
/// search, open for a moment. Explorer is not, its windows are the user's folders.
pub fn is_system_app(name: &str) -> bool {
    is_protected(name) && !name.eq_ignore_ascii_case("explorer.exe")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MICROSOFT: Option<&str> = Some("Microsoft Corporation");

    fn user<'a>(name: &'a str, path: &'a str) -> Process<'a> {
        Process { name, path, endable: true, ..Process::default() }
    }

    fn system(process: &Process, company: Option<&str>) -> bool {
        is_system(process, r"c:\windows", || company.map(String::from))
    }

    #[test]
    fn windows_own_processes_are_system() {
        for (name, path) in [
            ("svchost.exe", r"c:\windows\system32\svchost.exe"),
            ("taskhostw.exe", r"c:\windows\system32\taskhostw.exe"),
            ("conhost.exe", r"c:\windows\system32\conhost.exe"),
            ("dllhost.exe", r"c:\windows\system32\dllhost.exe"),
            ("SecurityHealthSystray.exe", r"c:\windows\system32\securityhealthsystray.exe"),
            ("explorer.exe", r"c:\windows\explorer.exe"),
        ] {
            assert!(system(&user(name, path), MICROSOFT), "{name}");
        }
        // A new one nobody listed, and one that says nothing about itself.
        assert!(system(&user("newhost.exe", r"c:\windows\system32\newhost.exe"), MICROSOFT));
        assert!(system(&user("mystery.exe", r"c:\windows\mystery.exe"), None));
    }

    #[test]
    fn packaged_parts_of_windows_are_system_and_store_apps_are_not() {
        let widgets = r"c:\program files\windowsapps\microsoftwindows.client.webexperience_1_x64__cw5n1h2txyewy\widgets.exe";
        assert!(system(&user("Widgets.exe", widgets), MICROSOFT));
        let search = Process {
            aumid: Some("microsoftwindows.client.cbs_cw5n1h2txyewy!cortanaui"),
            ..user("Panel.exe", r"d:\panel.exe")
        };
        assert!(system(&search, MICROSOFT));
        let todo = r"c:\program files\windowsapps\microsoft.todos_2.1_x64__8wekyb3d8bbwe\todo.exe";
        assert!(!system(&user("Todo.exe", todo), MICROSOFT));
        // A web view is part of what hosts it.
        let view = user("msedgewebview2.exe", r"c:\program files (x86)\microsoft\edgewebview\msedgewebview2.exe");
        assert!(!system(&view, MICROSOFT));
        assert!(system(&Process { system_host: true, ..view }, MICROSOFT));
    }

    #[test]
    fn what_the_user_cannot_end_is_system() {
        let tool = user("tool.exe", r"c:\apps\tool.exe");
        assert!(!system(&tool, Some("Acme")));
        for held in [
            Process { endable: false, ..tool },
            Process { service: true, ..tool },
            Process { path: "", ..tool },
        ] {
            assert!(system(&held, Some("Acme")), "{held:?}");
        }
    }

    #[test]
    fn what_the_user_runs_stays() {
        for (name, path, company) in [
            ("OneDrive.exe", r"c:\users\me\appdata\local\microsoft\onedrive\onedrive.exe", MICROSOFT),
            ("node.exe", r"c:\program files\nodejs\node.exe", Some("Node.js")),
            // Others' programs that live in the Windows folder, and look-alikes of its name.
            ("RtkAudUService64.exe", r"c:\windows\system32\driverstore\x\rtkauduservice64.exe", Some("Realtek")),
            ("app.exe", r"c:\windows tools\app.exe", MICROSOFT),
            // The user's own scripts.
            ("powershell.exe", r"c:\windows\system32\windowspowershell\v1.0\powershell.exe", MICROSOFT),
        ] {
            assert!(!system(&user(name, path), company), "{name}");
        }
    }

    #[test]
    fn windows_of_the_shell_are_system_but_folders_are_not() {
        assert!(is_system_app("StartMenuExperienceHost.exe"));
        assert!(!is_system_app("explorer.exe"));
        assert!(!is_system_app("Taskmgr.exe"));
    }
}
