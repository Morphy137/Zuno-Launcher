//! What the window shows and what it asks NSIS to do.

use std::{
    io,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use crate::{package::Package, system};

/// Name of the registry keys and folders. `installer/build.ps1 -Product` changes it for a build that can be
/// tested without touching the installed Zuno.
pub const PRODUCT: &str = match option_env!("ZUNO_SETUP_PRODUCT") {
    Some(name) => name,
    None => "Zuno",
};
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// `installer/zuno.nsi` ends with this code when the running Zuno could not be closed.
const STILL_RUNNING: i32 = 3;

/// The choices of the window.
#[derive(Clone, Copy, Default)]
pub struct Options {
    pub desktop: bool,
    pub startup: bool,
    pub wipe: bool,
}

impl Options {
    pub fn from_json(value: &Value) -> Self {
        let flag = |key: &str| value[key].as_bool().unwrap_or(false);
        Self { desktop: flag("desktop"), startup: flag("startup"), wipe: flag("wipe") }
    }
}

pub struct Setup {
    pub mode: &'static str,
    pub folder: PathBuf,
    installed: Option<String>,
    size_mb: u64,
    language: &'static str,
    /// The command line's own flags, handed on to NSIS.
    extra: String,
}

impl Setup {
    pub fn install(arguments: &str, size_mb: u64) -> Self {
        let uninstall_key = format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{PRODUCT}");
        let installed = system::registry_string(&uninstall_key, "DisplayVersion");
        let (flags, asked) = split_folder(arguments);
        let folder = system::registry_string(&format!(r"Software\{PRODUCT}\{PRODUCT}"), "")
            .filter(|_| installed.is_some())
            .or(asked.map(str::to_owned))
            .map_or_else(|| system::local_app_data().join(PRODUCT), PathBuf::from);
        Self {
            mode: if installed.is_some() { "update" } else { "install" },
            folder,
            installed,
            size_mb,
            language: language(arguments),
            extra: if has_flag(flags, "/NS") { " /NS".into() } else { String::new() },
        }
    }

    pub fn uninstall(folder: PathBuf) -> Self {
        Self { mode: "uninstall", folder, installed: None, size_mb: 0, language: language(""), extra: String::new() }
    }

    /// `HOST` of `installer/ui/setup.js`.
    pub fn to_json(&self) -> Value {
        json!({
            "mode": self.mode,
            "version": VERSION,
            "installed": self.installed,
            "size": self.size_mb,
            "dir": self.folder.display().to_string(),
            "lang": self.language,
        })
    }

    /// Zuno goes in a folder of its own inside the chosen one.
    pub fn choose_folder(&mut self, folder: PathBuf) {
        let own = folder.file_name().is_some_and(|name| name.eq_ignore_ascii_case(PRODUCT));
        self.folder = if own { folder } else { folder.join(PRODUCT) };
    }

    /// Arguments of the silent NSIS run behind the window. `/D=` and `_?=` take the rest of the line.
    pub fn arguments(&self, options: Options, window: isize) -> String {
        let folder = self.folder.display();
        let flag = |on: bool| u8::from(on);
        match self.mode {
            "uninstall" => {
                format!("/S /UI={window}{} _?={folder}", if options.wipe { " /DELETEDATA" } else { "" })
            }
            "update" => format!("/S /UPDATE /UI={window}{}", self.extra),
            _ => format!(
                "/S /UI={window} /DESKTOP={} /STARTUP={}{} /D={folder}",
                flag(options.desktop),
                flag(options.startup),
                self.extra
            ),
        }
    }
}

/// Where the NSIS program comes from.
pub enum Job {
    Install { package: Package, work: PathBuf },
    Uninstall { folder: PathBuf, work: PathBuf },
}

impl Job {
    /// NSIS's program, outside the folder it changes.
    pub fn program(&self) -> io::Result<PathBuf> {
        match self {
            Self::Install { package, work } => package.extract(work),
            Self::Uninstall { folder, work } => {
                let copy = work.join("uninstall.exe");
                if !copy.exists() {
                    std::fs::copy(folder.join("uninstall.exe"), &copy)?;
                }
                Ok(copy)
            }
        }
    }
}

/// Runs NSIS with a command line it reads by itself (it takes the last argument unquoted).
pub fn run(program: &Path, arguments: &str) -> io::Result<i32> {
    Ok(system::raw_command(program, arguments).status()?.code().unwrap_or(-1))
}

pub fn is_still_running(code: i32) -> bool {
    code == STILL_RUNNING
}

/// True for the runs without a window: silent (`/S`) and progress only (`/P`).
pub fn is_unattended(arguments: &str) -> bool {
    let (flags, _) = split_folder(arguments);
    has_flag(flags, "/S") || has_flag(flags, "/P")
}

fn has_flag(arguments: &str, flag: &str) -> bool {
    arguments.split_whitespace().any(|a| a == flag)
}

/// The flags and the folder of `/D=`, which is always last and may contain spaces.
fn split_folder(arguments: &str) -> (&str, Option<&str>) {
    let found = if arguments.starts_with("/D=") { Some(0) } else { arguments.find(" /D=").map(|at| at + 1) };
    match found {
        Some(at) => (&arguments[..at], Some(arguments[at + 3..].trim()).filter(|folder| !folder.is_empty())),
        None => (arguments, None),
    }
}

/// `/LANG=es` or `/LANG=en`, else the language of Windows.
fn language(arguments: &str) -> &'static str {
    let (flags, _) = split_folder(arguments);
    match flags.split_whitespace().find_map(|a| a.strip_prefix("/LANG=")) {
        Some("es") => "es",
        Some(_) => "en",
        None if system::windows_is_in_spanish() => "es",
        None => "en",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(mode: &'static str) -> Setup {
        Setup {
            mode,
            folder: PathBuf::from(r"C:\My apps\Zuno"),
            installed: None,
            size_mb: 15,
            language: "en",
            extra: String::new(),
        }
    }

    #[test]
    fn unattended_runs_are_recognised_by_whole_flags() {
        assert!(is_unattended("/S /UPDATE /R"));
        assert!(is_unattended("/P"));
        assert!(!is_unattended(""));
        assert!(!is_unattended("/STARTUP=1 /NS"));
        assert!(!is_unattended(r"/D=C:\odd /S folder"));
    }

    #[test]
    fn the_folder_is_the_rest_of_the_line() {
        assert_eq!(split_folder(r"/NS /D=C:\My apps\Zuno"), ("/NS ", Some(r"C:\My apps\Zuno")));
        assert_eq!(split_folder("/NS"), ("/NS", None));
        assert_eq!(split_folder("/D="), ("", None));
    }

    #[test]
    fn nsis_gets_the_choices_and_the_folder_last() {
        let options = Options { desktop: true, startup: false, wipe: true };
        assert_eq!(setup("install").arguments(options, 7), r"/S /UI=7 /DESKTOP=1 /STARTUP=0 /D=C:\My apps\Zuno");
        assert_eq!(setup("update").arguments(options, 7), "/S /UPDATE /UI=7");
        assert_eq!(setup("uninstall").arguments(options, 7), r"/S /UI=7 /DELETEDATA _?=C:\My apps\Zuno");
        assert_eq!(setup("uninstall").arguments(Options::default(), 7), r"/S /UI=7 _?=C:\My apps\Zuno");
    }

    #[test]
    fn a_chosen_folder_gets_one_zuno_inside() {
        let mut s = setup("install");
        s.choose_folder(PathBuf::from(r"D:\Programs"));
        assert_eq!(s.folder, PathBuf::from(r"D:\Programs").join(PRODUCT));
        s.choose_folder(PathBuf::from(r"D:\").join(PRODUCT));
        assert_eq!(s.folder, PathBuf::from(r"D:\").join(PRODUCT));
    }

    #[test]
    fn both_languages_have_the_same_strings() {
        fn shape(value: &Value) -> Value {
            match value {
                Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), shape(v))).collect()),
                Value::Array(list) => Value::Array(list.iter().map(shape).collect()),
                Value::String(text) => {
                    assert!(!text.trim().is_empty());
                    // The placeholders of a text have to match too.
                    Value::from(text.split('{').skip(1).filter_map(|p| p.split('}').next()).collect::<Vec<_>>())
                }
                other => other.clone(),
            }
        }
        let read = |text: &str| shape(&serde_json::from_str(text).unwrap());
        assert_eq!(
            read(include_str!("../../../installer/ui/en.json")),
            read(include_str!("../../../installer/ui/es.json"))
        );
    }
}
