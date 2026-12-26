//! The Open apps widget, without UI: its settings as stored in the config, what one sample
//! measures, and the rules that pick, order and protect what is shown. The Windows side is in
//! [`sampler`] (processes, memory, GPU) and [`end`] (End task); [`group`] maps processes to apps.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::widgets::Widget;

pub mod group;
pub mod saved;
mod system;

#[cfg(windows)]
pub mod end;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
pub mod icons;
#[cfg(windows)]
pub mod sampler;
#[cfg(windows)]
mod sys;

/// Choices of the "Update every" setting, seconds.
pub const INTERVALS: [u32; 4] = [1, 2, 5, 10];
/// Choices of the "Apps shown" setting.
pub const SHOWN: [u32; 4] = [3, 5, 8, 10];
/// Per-app CPU history window, seconds (the row sparklines).
pub const HISTORY_SECONDS: u32 = 30;
/// Samples kept for the system tiles.
pub const SYSTEM_HISTORY: usize = 22;

/// Shown on the never list until the user removes them.
pub const DEFAULT_NEVER: [&str; 3] = ["System Idle Process", "MsMpEng.exe", "zuno.exe"];

/// Never part of the background list: not load the user can act on.
const HIDDEN: [&str; 4] = ["system idle process", "memory compression", "registry", "secure system"];

/// Processes Windows or Zuno cannot lose (session shell and input included): End task is not
/// offered for them.
const PROTECTED: [&str; 28] = [
    "applicationframehost.exe",
    "csrss.exe",
    "ctfmon.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "logonui.exe",
    "lsaiso.exe",
    "lsass.exe",
    "memory compression",
    "msmpeng.exe",
    "registry",
    "runtimebroker.exe",
    "searchhost.exe",
    "secure system",
    "services.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "sihost.exe",
    "smss.exe",
    "startmenuexperiencehost.exe",
    "svchost.exe",
    "system",
    "taskhostw.exe",
    "textinputhost.exe",
    "wininit.exe",
    "winlogon.exe",
    "zuno.exe",
];

/// The protected processes Settings lists by name (the rest are Windows internals).
pub const PROTECTED_SHOWN: [&str; 3] = ["explorer.exe", "dwm.exe", "zuno.exe"];

pub fn is_protected(exe_name: &str) -> bool {
    PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(exe_name))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    #[default]
    Usage,
    Cpu,
    Memory,
    Gpu,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemoryAs {
    #[default]
    Gigabytes,
    Percent,
}

/// The widget's settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// Seconds between samples.
    pub interval: u32,
    pub sort: Sort,
    /// Apps listed at most.
    pub shown: u32,
    pub cpu: bool,
    pub memory: bool,
    pub gpu: bool,
    /// Disk read and write per app.
    pub disk: bool,
    pub process_count: bool,
    pub memory_as: MemoryAs,
    pub background: bool,
    pub background_count: u32,
    /// Also lists Windows' own processes and the ones Zuno may not end.
    pub show_system: bool,
    /// Process names (or display names) never listed as background load.
    pub never: Vec<String>,
    pub ask_before_ending: bool,
    pub close_politely: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            interval: 2,
            sort: Sort::Usage,
            shown: 5,
            cpu: true,
            memory: true,
            gpu: true,
            disk: false,
            process_count: true,
            memory_as: MemoryAs::Gigabytes,
            background: true,
            background_count: 2,
            show_system: false,
            never: DEFAULT_NEVER.map(String::from).to_vec(),
            ask_before_ending: true,
            close_politely: true,
        }
    }
}

impl Options {
    /// Seconds between samples, kept sane after a hand edit.
    pub fn interval_seconds(&self) -> u32 {
        self.interval.clamp(1, 60)
    }

    pub fn history_len(&self) -> usize {
        (HISTORY_SECONDS.div_ceil(self.interval_seconds()) as usize).clamp(6, SYSTEM_HISTORY)
    }

    /// Adds `name` to the never list; false when it is empty or already there.
    pub fn never_show(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.never.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            return false;
        }
        self.never.push(name.to_string());
        true
    }
}

impl crate::config::Config {
    /// The Open apps settings; the defaults while the widget is not added.
    pub fn open_apps(&self) -> Options {
        self.widgets
            .iter()
            .find_map(|w| match w {
                Widget::OpenApps { options } => Some(options.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }

    /// Edits the Open apps settings; false when the widget is not added or nothing changed.
    pub fn edit_open_apps(&mut self, f: impl FnOnce(&mut Options)) -> bool {
        let options = self.widgets.iter_mut().find_map(|w| match w {
            Widget::OpenApps { options } => Some(options),
            _ => None,
        });
        options.is_some_and(|options| {
            let before = options.clone();
            f(options);
            *options != before
        })
    }
}

/// One process, safe against PID reuse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProcessRef {
    pub pid: u32,
    /// Creation time (FILETIME ticks).
    pub created: u64,
}

/// What an app (or a background program) uses, summed over its processes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Usage {
    /// Stable between samples: catalog id or image path.
    pub key: String,
    pub name: String,
    /// File name of the main image, for the never and protected lists.
    pub exe: String,
    /// Catalog icon file.
    pub icon: Option<String>,
    /// Extracted 64 px process icon PNG, used when no catalog icon matched.
    pub icon_path: Option<PathBuf>,
    /// Its topmost window; `None` for a background program.
    pub window: Option<isize>,
    pub processes: Vec<ProcessRef>,
    /// Share of all cores, percent.
    pub cpu: f32,
    /// Private working set, bytes.
    pub memory: u64,
    /// Busiest 3D engine use, percent.
    pub gpu: f32,
    /// Read and write, bytes per second.
    pub disk: f64,
    /// CPU percent over the last [`HISTORY_SECONDS`], oldest first.
    pub history: Vec<f32>,
    /// Smoothed overall cost, what "Overall usage" orders by.
    pub score: f32,
    /// End task is not offered: Windows or Zuno needs it, or it is out of Zuno's reach.
    pub protected: bool,
    /// Part of Windows, or nothing the user could close: listed only when they ask for it.
    pub system: bool,
}

/// The whole machine.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct System {
    /// `None` on the initial prime sample before a CPU delta exists.
    pub cpu: Option<f32>,
    pub memory_used: u64,
    pub memory_total: u64,
    /// `None` when the driver reports no GPU counters.
    pub gpu: Option<f32>,
    pub cores: u32,
    pub base_mhz: u32,
    pub gpu_name: Option<String>,
    pub gpu_memory: Option<u64>,
    pub cpu_history: Vec<f32>,
    pub gpu_history: Vec<f32>,
}

impl System {
    pub fn memory_percent(&self) -> f32 {
        percent(self.memory_used, self.memory_total)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Counts the readings with rates, so a chart knows when to move on.
    pub reading: u64,
    /// From an earlier run of Zuno ([`saved`]): something to look at while the first reading is
    /// taken, never shown as current.
    pub restored: bool,
    pub system: System,
    /// Programs with a window, unordered.
    pub apps: Vec<Usage>,
    /// Everything else, unordered.
    pub background: Vec<Usage>,
}

impl Snapshot {
    /// The programs with a window the settings let show, unordered.
    pub fn open<'a>(&'a self, options: &Options) -> impl Iterator<Item = &'a Usage> + use<'a> {
        let system = options.show_system;
        self.apps.iter().filter(move |u| system || !u.system)
    }

    /// The background programs the settings let show, unordered.
    fn behind<'a>(&'a self, options: &Options) -> impl Iterator<Item = &'a Usage> {
        self.background.iter().filter(|u| (options.show_system || !u.system) && !excluded(u, &options.never))
    }
}

pub fn percent(part: u64, total: u64) -> f32 {
    if total == 0 { 0.0 } else { (part as f64 / total as f64 * 100.0) as f32 }
}

/// Overall cost of one sample: CPU share plus memory share, GPU weighing a quarter.
pub fn score(cpu: f32, memory: u64, gpu: f32, memory_total: u64) -> f32 {
    cpu + percent(memory, memory_total) + gpu / 4.0
}

/// Heaviest first by `sort`; ties by name so equal rows keep their places. The overall score counts
/// in whole points: idle programs would otherwise trade places on every reading.
pub fn order(list: &mut [&Usage], sort: Sort) {
    let value = |u: &Usage| match sort {
        Sort::Usage => f64::from(u.score.round()),
        Sort::Cpu => f64::from(u.cpu),
        Sort::Memory => u.memory as f64,
        Sort::Gpu => f64::from(u.gpu),
    };
    list.sort_by(|a, b| value(b).total_cmp(&value(a)).then_with(|| a.name.cmp(&b.name)));
}

/// What the widget lists, from a sample and the settings.
#[derive(Clone, Debug, Default)]
pub struct Selection<'a> {
    pub apps: Vec<&'a Usage>,
    /// Apps with a window that did not fit.
    pub more: usize,
    pub background: Vec<&'a Usage>,
}

pub fn select<'a>(snapshot: &'a Snapshot, options: &Options, sort: Sort) -> Selection<'a> {
    let mut apps: Vec<&Usage> = snapshot.open(options).collect();
    order(&mut apps, sort);
    let shown = options.shown.max(1) as usize;
    let more = apps.len().saturating_sub(shown);
    apps.truncate(shown);
    let mut background: Vec<&Usage> = Vec::new();
    if options.background {
        background = snapshot.behind(options).collect();
        // The heaviest are picked by overall cost, whatever the apps are sorted by.
        order(&mut background, Sort::Usage);
        background.truncate(options.background_count.clamp(1, 3) as usize);
    }
    Selection { apps, more, background }
}

/// Highest-cost visible and background programs in one list.
pub fn top_usage<'a>(snapshot: &'a Snapshot, options: &Options, limit: usize) -> Vec<&'a Usage> {
    let mut rows: Vec<_> =
        snapshot.open(options).filter(|u| !excluded(u, &options.never)).chain(snapshot.behind(options)).collect();
    order(&mut rows, options.sort);
    rows.truncate(limit);
    rows
}

fn excluded(usage: &Usage, never: &[String]) -> bool {
    let is = |name: &str| name.eq_ignore_ascii_case(&usage.exe) || name.eq_ignore_ascii_case(&usage.name);
    let stem = usage.exe.len().checked_sub(4).and_then(|end| usage.exe.get(..end));
    HIDDEN.iter().any(|h| is(h)) || never.iter().any(|n| is(n) || stem.is_some_and(|s| s.eq_ignore_ascii_case(n)))
}

/// "12.8 GB", "0.9 GB"; below 0.1 GB in MB.
pub fn gigabytes(bytes: u64) -> (f64, &'static str) {
    let gb = bytes as f64 / (1u64 << 30) as f64;
    if gb >= 0.1 { (gb, "GB") } else { (bytes as f64 / (1u64 << 20) as f64, "MB") }
}

pub fn format_bytes(bytes: u64) -> String {
    let (value, unit) = gigabytes(bytes);
    if unit == "GB" { format!("{value:.1} GB") } else { format!("{value:.0} MB") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(name: &str, exe: &str, cpu: f32, memory_gb: u64) -> Usage {
        let memory = memory_gb << 30;
        Usage {
            key: exe.into(),
            name: name.into(),
            exe: exe.into(),
            cpu,
            memory,
            score: score(cpu, memory, 0.0, 32 << 30),
            ..Usage::default()
        }
    }

    #[test]
    fn selects_the_heaviest_apps_and_background_programs() {
        let snapshot = Snapshot {
            apps: vec![usage("Low", "low.exe", 1.0, 1), usage("High", "high.exe", 14.0, 3)],
            background: vec![
                usage("Antimalware Service", "MsMpEng.exe", 50.0, 1),
                usage("Memory Compression", "Memory Compression", 0.0, 8),
                usage("Search", "SearchHost.exe", 2.0, 1),
                usage("vmmem (WSL)", "vmmemWSL", 3.0, 3),
            ],
            ..Snapshot::default()
        };
        let mut options = Options { shown: 1, background_count: 1, ..Options::default() };
        let selection = select(&snapshot, &options, Sort::Usage);
        assert_eq!(selection.apps[0].name, "High");
        assert_eq!(selection.more, 1);
        assert_eq!(selection.background.iter().map(|u| u.name.as_str()).collect::<Vec<_>>(), ["vmmem (WSL)"]);
        // A name without its extension is enough for the never list.
        assert!(options.never_show("vmmemwsl"));
        assert!(!options.never_show("VMMEMWSL"));
        assert_eq!(select(&snapshot, &options, Sort::Usage).background[0].name, "Search");
        options.background = false;
        assert!(select(&snapshot, &options, Sort::Usage).background.is_empty());
    }

    #[test]
    fn idle_programs_keep_their_places_while_their_scores_wobble() {
        let (mut a, mut b) = (usage("A", "a.exe", 0.0, 1), usage("B", "b.exe", 0.0, 1));
        for (first, second) in [(0.6, 0.9), (0.9, 0.6)] {
            (a.score, b.score) = (first, second);
            let mut list = [&b, &a];
            order(&mut list, Sort::Usage);
            assert_eq!(list.map(|u| u.name.as_str()), ["A", "B"]);
        }
    }

    #[test]
    fn top_usage_includes_background_apps_by_memory() {
        let snapshot = Snapshot {
            apps: vec![usage("Foreground", "foreground.exe", 0.0, 1)],
            background: vec![usage("Antigravity", "antigravity.exe", 0.0, 4)],
            ..Snapshot::default()
        };
        let options = Options { sort: Sort::Memory, background: false, ..Options::default() };
        let rows = top_usage(&snapshot, &options, 1);
        assert_eq!(rows[0].name, "Antigravity");
    }

    #[test]
    fn system_processes_show_only_when_asked_for() {
        let system = |mut usage: Usage| {
            usage.system = true;
            usage
        };
        let snapshot = Snapshot {
            apps: vec![usage("Files", "explorer.exe", 1.0, 1), system(usage("Start", "startmenu.exe", 9.0, 1))],
            background: vec![system(usage("svchost", "svchost.exe", 30.0, 4)), usage("Sync", "sync.exe", 1.0, 1)],
            ..Snapshot::default()
        };
        let mut options = Options::default();
        let names = |options: &Options| {
            let selection = select(&snapshot, options, Sort::Cpu);
            let all = selection.apps.iter().chain(&selection.background).map(|u| u.name.clone()).collect::<Vec<_>>();
            (all, top_usage(&snapshot, options, 9).len(), snapshot.open(options).count())
        };
        assert_eq!(names(&options), (vec!["Files".into(), "Sync".into()], 2, 1));
        options.show_system = true;
        assert_eq!(names(&options), (["Start", "Files", "svchost", "Sync"].map(String::from).to_vec(), 4, 2));
        // The never list goes on counting.
        options.never_show("svchost");
        assert_eq!(names(&options).1, 3);
    }

    #[test]
    fn protected_processes_are_recognised_by_file_name() {
        assert!(is_protected("Explorer.EXE"));
        assert!(is_protected("zuno.exe"));
        assert!(!is_protected("notepad.exe"));
        assert!(PROTECTED_SHOWN.iter().all(|p| is_protected(p)));
        for shell in ["ctfmon.exe", "RuntimeBroker.exe", "StartMenuExperienceHost.exe", "TextInputHost.exe", "System"] {
            assert!(is_protected(shell), "{shell}");
        }
        assert!(PROTECTED.iter().all(|p| *p == p.to_lowercase()), "lowercase, compared case-insensitively");
    }

    #[test]
    fn settings_default_to_the_designed_choices() {
        let options: Options = serde_json::from_str("{\"shown\":8}").unwrap();
        assert_eq!((options.interval, options.shown, options.background_count), (2, 8, 2));
        assert!(options.cpu && options.memory && options.gpu && options.process_count && !options.disk);
        assert!(!options.show_system);
        assert_eq!(options.history_len(), 15);
        assert_eq!(format_bytes(3 << 29), "1.5 GB");
        assert_eq!(format_bytes(50 << 20), "50 MB");
    }
}
