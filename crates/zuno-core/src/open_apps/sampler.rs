//! One sample of the machine, mapped to apps, and the thread that takes samples while someone is
//! looking. Dropping the [`Handle`] ends the thread: nothing runs while the widget is not visible.

use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::CloseHandle,
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        Threading::{GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE},
    },
};

use super::{
    Options, ProcessRef, SYSTEM_HISTORY, Snapshot, System, Usage,
    gpu::Gpu,
    group,
    icons::{IconCache, IconRequest, SharedIconCache},
    is_protected, saved, score, sys, system,
};
use crate::{
    catalog::{CatalogApp, lookup::Lookup},
    config::Item,
    window::{
        desktop,
        identity::{AppIdentity, WindowIdentity},
    },
};

/// Gap between the first two samples: CPU and GPU are rates, so the first one primes them.
const WARM_UP: Duration = Duration::from_millis(220);

/// Hosts whose children are programs of their own.
const BARRIERS: [&str; 8] = [
    "applicationframehost.exe",
    "explorer.exe",
    "services.exe",
    "sihost.exe",
    "svchost.exe",
    "wininit.exe",
    "winlogon.exe",
    "zuno.exe",
];

/// Shared host executables that must not be attributed to one app via a shortcut with arguments.
const SHARED_HOSTS: [&str; 12] = [
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "wt.exe",
    "wscript.exe",
    "cscript.exe",
    "rundll32.exe",
    "msiexec.exe",
    "explorer.exe",
    "msedge.exe",
    "chrome.exe",
    "firefox.exe",
];

fn is_shared_host(path: &str) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    SHARED_HOSTS.contains(&name.as_str())
}

/// Installed apps by what their running processes look like.
#[derive(Default)]
struct Catalog {
    apps: Vec<CatalogApp>,
    by_exe: HashMap<String, usize>,
    by_aumid: HashMap<String, usize>,
}

impl Catalog {
    fn new(apps: Vec<CatalogApp>) -> Self {
        let mut by_exe = HashMap::new();
        let mut by_aumid = HashMap::new();
        let mut args_exes: Vec<(String, usize)> = Vec::new();
        let mut exe_counts: HashMap<String, usize> = HashMap::new();
        let lookup = Lookup::new(&apps);
        for (index, app) in apps.iter().enumerate() {
            let Some(identity) = AppIdentity::of(&Item::from_app(app), &lookup) else { continue };
            for aumid in identity.aumids {
                by_aumid.entry(aumid).or_insert(index);
            }
            for exe in identity.exes {
                *exe_counts.entry(exe.clone()).or_insert(0) += 1;
                if app.target.args.is_none() {
                    by_exe.entry(exe).or_insert(index);
                } else if !is_shared_host(&exe) {
                    args_exes.push((exe, index));
                }
            }
        }
        // Shortcuts with arguments still map when only one catalog entry uses that non-host exe.
        for (exe, index) in args_exes {
            if exe_counts.get(&exe).copied() == Some(1) {
                by_exe.entry(exe).or_insert(index);
            }
        }
        Self { apps, by_exe, by_aumid }
    }

    fn find(&self, exe: &str, aumid: Option<&str>) -> Option<&CatalogApp> {
        aumid.and_then(|a| self.by_aumid.get(a)).or_else(|| self.by_exe.get(exe)).map(|&i| &self.apps[i])
    }
}

/// What a process says about itself, read once.
#[derive(Clone, Default)]
struct Facts {
    path: String,
    aumid: Option<String>,
    /// Windows would let Zuno end it.
    endable: bool,
}

#[derive(Clone, Default)]
struct WindowMeta {
    name: String,
    icon: Option<String>,
    exe: String,
    exe_path: String,
    aumid: Option<String>,
    hwnd: isize,
}

#[derive(Default)]
struct Totals {
    name: String,
    exe: String,
    exe_path: String,
    aumid: Option<String>,
    hwnd: Option<isize>,
    icon: Option<String>,
    processes: Vec<ProcessRef>,
    cpu: f32,
    memory: u64,
    gpu: f32,
    disk: f64,
    protected: bool,
    system: bool,
}

enum GpuSlot {
    Disabled,
    /// Deferred until after the prime sample so PDH/DXGI setup never blocks the initial reveal.
    Pending,
    Ready(Option<Gpu>),
}

impl GpuSlot {
    fn new(enabled: bool) -> Self {
        if enabled { Self::Pending } else { Self::Disabled }
    }

    fn open(&mut self) {
        if matches!(self, Self::Pending) {
            *self = Self::Ready(Gpu::open());
        }
    }

    fn read(&mut self) -> Option<super::gpu::Reading> {
        match self {
            Self::Ready(Some(gpu)) => gpu.read(),
            Self::Disabled | Self::Pending | Self::Ready(None) => None,
        }
    }
}

pub struct Sampler {
    catalog: Catalog,
    icons: IconCache,
    /// Maps `Usage::key` to its process-icon cache key for non-catalog entries.
    icon_keys: HashMap<String, String>,
    buffer: Vec<u64>,
    /// CPU time and I/O of each process at the last sample.
    last: HashMap<ProcessRef, (u64, u64)>,
    at: Option<Instant>,
    facts: HashMap<ProcessRef, Facts>,
    /// Per window handle: owner PID, the PID that runs the app, and its identity.
    windows: HashMap<isize, (u32, Option<u32>, WindowIdentity)>,
    labels: HashMap<String, sys::Label>,
    /// The Windows folder, lower-cased.
    windows_dir: String,
    /// Reads the names of Windows' own processes, which are listed only when asked for.
    name_system: bool,
    gpu: GpuSlot,
    history: HashMap<String, VecDeque<f32>>,
    scores: HashMap<String, f32>,
    cpu_history: VecDeque<f32>,
    gpu_history: VecDeque<f32>,
    readings: u64,
    processors: u32,
    cores: u32,
    base_mhz: u32,
}

impl Sampler {
    /// Needs COM on the calling thread (window identities). `gpu`: read GPU counters, the most
    /// expensive part of a sample.
    pub fn new(apps: Vec<CatalogApp>, gpu: bool) -> Self {
        Self::with_icons(apps, gpu, IconCache::new(IconCache::default_dir(), SharedIconCache::new(), Arc::new(|| {})))
    }

    fn with_icons(apps: Vec<CatalogApp>, gpu: bool, icons: IconCache) -> Self {
        Self {
            catalog: Catalog::new(apps),
            icons,
            icon_keys: HashMap::new(),
            buffer: Vec::new(),
            last: HashMap::new(),
            at: None,
            facts: HashMap::new(),
            windows: HashMap::new(),
            labels: HashMap::new(),
            windows_dir: sys::windows_dir(),
            name_system: false,
            gpu: GpuSlot::new(gpu),
            history: HashMap::new(),
            scores: HashMap::new(),
            cpu_history: VecDeque::new(),
            gpu_history: VecDeque::new(),
            readings: 0,
            processors: sys::logical_processors(),
            cores: sys::physical_cores(),
            base_mhz: sys::base_mhz(),
        }
    }

    fn open_gpu(&mut self) {
        self.gpu.open();
    }

    /// Goes on with the charts and the smoothed order of an earlier reading.
    fn resume(&mut self, last: &Snapshot) {
        self.readings = last.reading;
        self.cpu_history = last.system.cpu_history.iter().copied().collect();
        self.gpu_history = last.system.gpu_history.iter().copied().collect();
        for usage in last.apps.iter().chain(&last.background).filter(|u| !u.history.is_empty()) {
            self.history.insert(usage.key.clone(), usage.history.iter().copied().collect());
            self.scores.insert(usage.key.clone(), usage.score);
        }
    }

    /// Patches `icon_path` on a previously emitted snapshot once async icon extraction completes.
    fn patch_icons(&self, snapshot: &mut Snapshot) -> bool {
        let mut changed = false;
        for usage in snapshot.apps.iter_mut().chain(&mut snapshot.background) {
            if usage.icon.is_none()
                && usage.icon_path.is_none()
                && let Some(cache_key) = self.icon_keys.get(&usage.key)
                && let Some(path) = self.icons.get(cache_key)
            {
                usage.icon_path = Some(path);
                changed = true;
            }
        }
        changed
    }

    pub fn sample(&mut self, history_len: usize) -> Snapshot {
        let processes = sys::processes(&mut self.buffer);
        let now = Instant::now();
        let elapsed = self.at.replace(now).map(|at| now.duration_since(at).as_secs_f64()).filter(|s| *s > 0.0);
        let gpu = if elapsed.is_some() {
            self.gpu.open();
            self.gpu.read()
        } else {
            None
        };
        let (memory_used, memory_total) = sys::memory();
        let ticks = elapsed.map(|s| s * 1e7 * f64::from(self.processors));

        // Rates since the last sample.
        let mut next = HashMap::with_capacity(processes.len());
        let rates: Vec<(f32, f64)> = processes
            .iter()
            .map(|p| {
                let key = ProcessRef { pid: p.pid, created: p.created };
                next.insert(key, (p.cpu_time, p.io));
                match (self.last.get(&key), ticks, elapsed) {
                    (Some(&(cpu, io)), Some(ticks), Some(seconds)) => (
                        (p.cpu_time.saturating_sub(cpu) as f64 / ticks * 100.0).clamp(0.0, 100.0) as f32,
                        p.io.saturating_sub(io) as f64 / seconds,
                    ),
                    _ => (0.0, 0.0),
                }
            })
            .collect();
        self.last = next;

        let own = unsafe { GetCurrentProcessId() };
        self.facts.retain(|key, _| self.last.contains_key(key));
        let mut aumids: Vec<Option<String>> = Vec::with_capacity(processes.len());
        let mut nodes: Vec<group::Node> = processes
            .iter()
            .map(|p| {
                let key = ProcessRef { pid: p.pid, created: p.created };
                let facts = self.facts.entry(key).or_insert_with(|| facts(p.pid));
                let installed = self.catalog.find(&facts.path, facts.aumid.as_deref()).map(|a| a.id.clone());
                let name = p.name.to_ascii_lowercase();
                aumids.push(facts.aumid.clone());
                group::Node {
                    pid: p.pid,
                    parent: p.parent,
                    created: p.created,
                    path: facts.path.clone(),
                    window: None,
                    installed,
                    barrier: p.pid == own || BARRIERS.contains(&name.as_str()),
                }
            })
            .collect();
        let named = self.window_apps(&mut nodes);
        let mut assigned = group::assign(&nodes);
        // The running Zuno is its own entry, whoever started it.
        if let Some(i) = nodes.iter().position(|n| n.pid == own) {
            assigned[i] = None;
        }

        let system = self.system_processes(&processes, &nodes, &assigned);

        let mut apps: HashMap<String, Totals> = HashMap::new();
        let mut background: HashMap<String, Totals> = HashMap::new();
        let mut idle = 0.0;
        for (i, process) in processes.iter().enumerate() {
            let (cpu, disk) = rates[i];
            if process.pid == 0 {
                idle = cpu;
                continue;
            }
            let used = gpu.as_ref().and_then(|g| g.processes.get(&process.pid)).copied().unwrap_or(0.0);
            let key = ProcessRef { pid: process.pid, created: process.created };
            let endable = self.facts.get(&key).is_some_and(|f| f.endable);
            let protected = process.pid == own || protected_name(&process.name) || !endable;
            let totals = match &assigned[i] {
                Some(key) => {
                    let totals = apps.entry(key.clone()).or_default();
                    if totals.name.is_empty()
                        && let Some(meta) = named.get(key)
                    {
                        totals.name = meta.name.clone();
                        totals.icon = meta.icon.clone();
                        totals.exe = meta.exe.clone();
                        totals.exe_path = meta.exe_path.clone();
                        totals.aumid = meta.aumid.clone();
                        totals.hwnd = Some(meta.hwnd);
                    }
                    if totals.exe_path.is_empty() && !nodes[i].path.is_empty() {
                        totals.exe_path = nodes[i].path.clone();
                    }
                    if totals.aumid.is_none() && aumids[i].is_some() {
                        totals.aumid = aumids[i].clone();
                    }
                    // Only the app's own windows decide whether End task is offered: a protected
                    // helper is skipped when ending.
                    if nodes[i].window.is_some() {
                        totals.protected |= protected;
                        totals.system |= system::is_system_app(&process.name);
                    }
                    totals
                }
                None => {
                    let (key, name, icon) =
                        self.background_identity(&process.name, &nodes[i].path, aumids[i].as_deref(), system[i]);
                    let totals = background.entry(key).or_default();
                    if totals.name.is_empty() {
                        totals.name = name;
                        totals.exe = process.name.clone();
                    }
                    if totals.icon.is_none() && icon.is_some() {
                        totals.icon = icon;
                    }
                    if totals.exe_path.is_empty() && !nodes[i].path.is_empty() {
                        totals.exe_path = nodes[i].path.clone();
                    }
                    if totals.aumid.is_none() && aumids[i].is_some() {
                        totals.aumid = aumids[i].clone();
                    }
                    totals.protected |= protected;
                    totals.system = system[i];
                    totals
                }
            };
            totals.processes.push(key);
            totals.cpu += cpu;
            totals.memory += process.memory;
            totals.gpu += used;
            totals.disk += disk;
        }

        let background = apart(background, |key| apps.contains_key(key));

        let has_rates = elapsed.is_some();
        let cpu = has_rates.then(|| (100.0 - idle).clamp(0.0, 100.0));
        if let Some(cpu) = cpu {
            self.readings += 1;
            push(&mut self.cpu_history, cpu, SYSTEM_HISTORY);
        }
        if let Some(gpu) = &gpu {
            push(&mut self.gpu_history, gpu.total, SYSTEM_HISTORY);
        }
        self.history.retain(|key, _| apps.contains_key(key) || background.contains_key(key));
        self.scores.retain(|key, _| apps.contains_key(key) || background.contains_key(key));
        self.icon_keys.retain(|key, _| apps.contains_key(key) || background.contains_key(key));
        let apps = self.finish(apps, memory_total, history_len, has_rates);
        let background = self.finish(background, memory_total, history_len, has_rates);
        Snapshot {
            reading: self.readings,
            restored: false,
            system: System {
                cpu,
                memory_used,
                memory_total,
                gpu: gpu.as_ref().map(|g| g.total),
                cores: self.cores,
                base_mhz: self.base_mhz,
                gpu_name: gpu.as_ref().and_then(|g| g.name.clone()),
                gpu_memory: gpu.as_ref().and_then(|g| g.memory),
                cpu_history: self.cpu_history.iter().copied().collect(),
                gpu_history: self.gpu_history.iter().copied().collect(),
            },
            apps,
            background,
        }
    }

    /// Which of the processes that belong to no open app are part of Windows or cannot be ended.
    fn system_processes(
        &mut self,
        processes: &[sys::Process],
        nodes: &[group::Node],
        assigned: &[Option<String>],
    ) -> Vec<bool> {
        let services = processes.iter().find(|p| p.pid == 4).map_or(0, |p| p.session);
        let own = unsafe { GetCurrentProcessId() };
        let judge = |i: usize, system_host: bool, labels: &mut HashMap<String, sys::Label>| {
            let (process, node) = (&processes[i], &nodes[i]);
            if assigned[i].is_some() || process.pid == own {
                return false;
            }
            let facts = self.facts.get(&ProcessRef { pid: process.pid, created: process.created });
            let process = system::Process {
                name: &process.name,
                path: &node.path,
                aumid: facts.and_then(|f| f.aumid.as_deref()),
                service: process.session == services,
                endable: facts.is_some_and(|f| f.endable),
                system_host,
            };
            system::is_system(&process, &self.windows_dir, || label(labels, &node.path).company.clone())
        };
        let mut labels = std::mem::take(&mut self.labels);
        let alone: Vec<bool> = (0..processes.len()).map(|i| judge(i, false, &mut labels)).collect();
        // Web views start more of themselves: the first ancestor of another kind is their host.
        let by_pid: HashMap<u32, usize> = nodes.iter().enumerate().map(|(i, n)| (n.pid, i)).collect();
        let hosted = |i: usize| {
            let mut child = i;
            for _ in 0..8 {
                let Some(&parent) = by_pid.get(&nodes[child].parent) else { return false };
                if nodes[parent].created > nodes[child].created || nodes[parent].barrier {
                    return false;
                }
                if nodes[parent].path != nodes[i].path {
                    return alone[parent];
                }
                child = parent;
            }
            false
        };
        let all = (0..processes.len()).map(|i| alone[i] || (hosted(i) && judge(i, true, &mut labels))).collect();
        self.labels = labels;
        all
    }

    /// Marks the processes that show a window with their app and returns each app's metadata.
    fn window_apps(&mut self, nodes: &mut [group::Node]) -> HashMap<String, WindowMeta> {
        let by_pid: HashMap<u32, usize> = nodes.iter().enumerate().map(|(i, n)| (n.pid, i)).collect();
        let mut named = HashMap::new();
        let handles = desktop::app_windows();
        self.windows.retain(|hwnd, _| handles.contains(hwnd));
        for hwnd in handles {
            let owner = desktop::pid_of(desktop::hwnd(hwnd));
            let stale = self.windows.get(&hwnd).is_none_or(|w| w.0 != owner || w.1.is_none());
            if stale {
                let identity = desktop::identify(hwnd);
                self.windows.insert(hwnd, (owner, desktop::app_pid(hwnd), identity));
            }
            let Some((_, Some(pid), identity)) = self.windows.get(&hwnd) else { continue };
            let Some(&index) = by_pid.get(pid) else { continue };
            let path = nodes[index].path.clone();
            let aumid = identity.aumid.clone();
            let installed = self.catalog.find(&path, aumid.as_deref());
            let file = file_name(&path);
            let (key, name, icon) = match installed {
                Some(app) => (app.id.clone(), app.name.clone(), app.icon.clone()),
                None => {
                    let key = if path.is_empty() { aumid.clone().unwrap_or_default() } else { path.clone() };
                    if key.is_empty() {
                        continue;
                    }
                    let name =
                        label(&mut self.labels, &path).description.clone().unwrap_or_else(|| stem(&file).to_string());
                    (key, name, None)
                }
            };
            // One process can show several apps (a browser and its installed web apps): the one
            // that is the process' own image wins.
            let own_image =
                installed.is_some_and(|a| a.target.exe.as_ref().is_some_and(|e| e.eq_ignore_ascii_case(&path)));
            if nodes[index].window.is_none() || own_image {
                // Windows come topmost first: the app's first one is the one to bring back.
                let hwnd = named.get(&key).map_or(hwnd, |meta: &WindowMeta| meta.hwnd);
                named.insert(key.clone(), WindowMeta { name, icon, exe: file, exe_path: path, aumid, hwnd });
                nodes[index].window = Some(key);
            }
        }
        named
    }

    fn background_identity(
        &mut self,
        image: &str,
        path: &str,
        aumid: Option<&str>,
        system: bool,
    ) -> (String, String, Option<String>) {
        // The same image can be both: a script of the user's and one of Windows.
        let own = |key: String| if system { format!("{key}|system") } else { key };
        let lower = image.to_ascii_lowercase();
        let known = match lower.as_str() {
            "searchapp.exe"
            | "searchfilterhost.exe"
            | "searchhost.exe"
            | "searchindexer.exe"
            | "searchprotocolhost.exe" => Some("Windows Search"),
            "vmmem" | "vmmemwsl" => Some("vmmem (WSL)"),
            "msmpeng.exe" => Some("Antimalware Service"),
            _ => None,
        };
        if let Some(name) = known {
            return (own(name.to_string()), name.to_string(), None);
        }
        if let Some(app) = self.catalog.find(path, aumid) {
            return (own(app.id.clone()), app.name.clone(), app.icon.clone());
        }
        let key = if path.is_empty() { lower } else { path.to_string() };
        let described =
            if system && !self.name_system { None } else { label(&mut self.labels, path).description.clone() };
        (own(key), described.unwrap_or_else(|| stem(image).to_string()), None)
    }

    fn finish(
        &mut self,
        totals: HashMap<String, Totals>,
        memory_total: u64,
        history_len: usize,
        has_rates: bool,
    ) -> Vec<Usage> {
        totals
            .into_iter()
            .map(|(key, t)| {
                let gpu = t.gpu.min(100.0);
                let history = if has_rates {
                    let history = self.history.entry(key.clone()).or_default();
                    push(history, t.cpu, history_len);
                    history.iter().copied().collect()
                } else {
                    self.history.get(&key).map(|h| h.iter().copied().collect()).unwrap_or_default()
                };
                let now = score(t.cpu, t.memory, gpu, memory_total);
                // Smoothed, so rows do not trade places on every sample; skip prime so 0-CPU
                // baseline readings never dampen the first real sample.
                let smoothed = if has_rates {
                    let smoothed = self.scores.get(&key).map_or(now, |last| last * 0.6 + now * 0.4);
                    self.scores.insert(key.clone(), smoothed);
                    smoothed
                } else {
                    now
                };
                // Nobody sees the icons of what no list shows.
                let icon_path = if t.icon.is_some() || (t.system && !self.name_system) {
                    None
                } else {
                    icon_cache_key(&key, &t.exe_path, t.aumid.as_deref(), t.hwnd).and_then(|cache_key| {
                        self.icon_keys.insert(key.clone(), cache_key.clone());
                        self.icons.resolve(IconRequest {
                            cache_key,
                            exe_path: t.exe_path,
                            aumid: t.aumid,
                            hwnd: t.hwnd,
                        })
                    })
                };
                Usage {
                    window: t.hwnd,
                    history,
                    key,
                    name: t.name,
                    exe: t.exe,
                    icon: t.icon,
                    icon_path,
                    processes: t.processes,
                    cpu: t.cpu,
                    memory: t.memory,
                    gpu,
                    disk: t.disk,
                    score: smoothed,
                    protected: t.protected,
                    system: t.system,
                }
            })
            .collect()
    }
}

/// Background processes with the same program as an open app but not part of it get a key of their
/// own: a key names one entry (its history, its row).
fn apart<T>(background: HashMap<String, T>, open: impl Fn(&str) -> bool) -> HashMap<String, T> {
    background
        .into_iter()
        .map(|(key, t)| if open(&key) { (format!("{key}|background"), t) } else { (key, t) })
        .collect()
}

fn icon_cache_key(usage_key: &str, exe_path: &str, aumid: Option<&str>, hwnd: Option<isize>) -> Option<String> {
    if let Some(aumid) = aumid.filter(|a| !a.is_empty()) {
        Some(format!("aumid:{aumid}"))
    } else if !exe_path.is_empty() {
        Some(format!("exe:{exe_path}"))
    } else if hwnd.is_some() && !usage_key.is_empty() {
        Some(format!("win:{usage_key}"))
    } else {
        None
    }
}

fn push(history: &mut VecDeque<f32>, value: f32, len: usize) {
    history.push_back(value);
    while history.len() > len {
        history.pop_front();
    }
}

/// What an image says about itself, read once.
fn label<'a>(cache: &'a mut HashMap<String, sys::Label>, path: &str) -> &'a sys::Label {
    cache.entry(path.to_string()).or_insert_with_key(|path| match path.is_empty() {
        true => sys::Label::default(),
        false => sys::label(path),
    })
}

fn facts(pid: u32) -> Facts {
    if pid == 0 {
        return Facts::default();
    }
    unsafe {
        let (query, end) = (PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE);
        let all = OpenProcess(query | end, false, pid);
        let endable = all.is_ok();
        let Ok(process) = all.or_else(|_| OpenProcess(query, false, pid)) else { return Facts::default() };
        let facts = Facts {
            endable,
            path: desktop::image_of(process).unwrap_or_default().to_lowercase(),
            aumid: desktop::aumid_of(process).map(|a| a.to_lowercase()),
        };
        let _ = CloseHandle(process);
        facts
    }
}

fn file_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or(path).to_string()
}

fn stem(file: &str) -> &str {
    match file.len().checked_sub(4) {
        Some(end) if file.get(end..).is_some_and(|e| e.eq_ignore_ascii_case(".exe")) => &file[..end],
        _ => file,
    }
}

/// Signals that wake the sampling thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wake {
    Refresh,
    IconsReady,
}

/// The sampling thread; dropping this stops it.
pub struct Handle {
    wake: mpsc::Sender<Wake>,
}

/// A process whose name could not be read could be anything, a protected one included.
fn protected_name(name: &str) -> bool {
    name.trim().is_empty() || is_protected(name)
}

impl Handle {
    /// Asks for a sample now (a process was just ended).
    pub fn refresh(&self) {
        let _ = self.wake.send(Wake::Refresh);
    }
}

/// What the sampling loop asks of its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The first sample, which only sets the baseline for the rates.
    Prime,
    /// A sample to send.
    Sample,
    /// Process icons finished extracting: patch the cached snapshot without resampling CPU/GPU.
    IconsReady,
}

/// The pace of the sampling thread: a baseline, one `warm_up` later the first real sample, and one
/// every `interval` (or on [`Handle::refresh`]). Ends when `step` returns false or the handle is
/// dropped.
fn pace(woken: &mpsc::Receiver<Wake>, (warm_up, interval): (Duration, Duration), mut step: impl FnMut(Step) -> bool) {
    let mut primed = false;
    let mut deadline = Instant::now();
    loop {
        let wait = deadline.saturating_duration_since(Instant::now());
        match woken.recv_timeout(wait) {
            Err(RecvTimeoutError::Disconnected) => return,
            Ok(Wake::IconsReady) => {
                if primed && !step(Step::IconsReady) {
                    return;
                }
                continue;
            }
            Ok(Wake::Refresh) | Err(RecvTimeoutError::Timeout) => {}
        }
        let (kind, next) = if primed { (Step::Sample, interval) } else { (Step::Prime, warm_up) };
        primed = true;
        deadline = Instant::now() + next;
        if !step(kind) {
            return;
        }
    }
}

/// How often a reading is kept on disk: it only fills the moment before the first one of the next
/// start. The first is kept once its icons had time to arrive.
const KEEP_EVERY: Duration = Duration::from_secs(10 * 60);
const SETTLED: Duration = Duration::from_secs(8);

/// Writes a reading to disk now and then, for the next start.
struct Keeper {
    file: Option<PathBuf>,
    options: Options,
    due: Instant,
    settled: Instant,
}

impl Keeper {
    fn new(options: &Options) -> Self {
        let file = saved::file();
        // Showing and hiding the dock starts and ends threads: they share one pace.
        let age = file.as_ref().and_then(|f| f.metadata().ok()?.modified().ok()?.elapsed().ok());
        let wait = age.map_or(Duration::ZERO, |age| KEEP_EVERY.saturating_sub(age));
        let now = Instant::now();
        Self { file, options: options.clone(), due: now + wait, settled: now + SETTLED }
    }

    /// `last`: the thread is ending, no better reading will come.
    fn keep(&mut self, snapshot: &Snapshot, last: bool) {
        let now = Instant::now();
        if now < self.due || (now < self.settled && !last) || snapshot.system.cpu.is_none() || snapshot.restored {
            return;
        }
        self.due = now + KEEP_EVERY;
        if let Some(file) = &self.file {
            saved::save(file, snapshot, &self.options);
        }
    }
}

/// Samples every `options.interval`, sending each result to `emit` until it returns false or the
/// handle is dropped. `last` is what the surfaces show already, the reading of an earlier thread
/// (its charts go on from there) or of an earlier run. Without one the baseline sample (apps, icons
/// and memory, with `system.cpu == None`) is emitted at once, before GPU initialization and
/// `WARM_UP`.
pub fn spawn(
    apps: Vec<CatalogApp>,
    options: &Options,
    icon_cache: SharedIconCache,
    last: Option<Snapshot>,
    emit: impl Fn(Snapshot) -> bool + Send + 'static,
) -> Handle {
    let (wake, woken) = mpsc::channel::<Wake>();
    let icon_wake = wake.clone();
    let (gpu, history_len, name_system) = (options.gpu, options.history_len(), options.show_system);
    let interval = Duration::from_secs(u64::from(options.interval_seconds()));
    let mut keeper = Keeper::new(options);
    let thread = std::thread::Builder::new().name("zuno-open-apps".into()).spawn(move || {
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        {
            let icons = IconCache::new(
                IconCache::default_dir(),
                icon_cache,
                Arc::new(move || {
                    let _ = icon_wake.send(Wake::IconsReady);
                }),
            );
            let mut sampler = Sampler::with_icons(apps, gpu, icons);
            sampler.name_system = name_system;
            let emit_prime = last.is_none();
            if let Some(last) = &last {
                sampler.resume(last);
            }
            let mut last_snapshot = last;
            pace(&woken, (WARM_UP, interval), |step| match step {
                Step::Prime => {
                    let snapshot = sampler.sample(history_len);
                    if emit_prime {
                        last_snapshot = Some(snapshot.clone());
                        if !emit(snapshot) {
                            return false;
                        }
                    }
                    // Open PDH/DXGI after emitting prime so its cost overlaps with WARM_UP.
                    sampler.open_gpu();
                    true
                }
                Step::Sample => {
                    let snapshot = sampler.sample(history_len);
                    keeper.keep(&snapshot, false);
                    last_snapshot = Some(snapshot.clone());
                    emit(snapshot)
                }
                Step::IconsReady => {
                    // One of an earlier run is about to be replaced.
                    let Some(snapshot) = last_snapshot.as_mut().filter(|s| !s.restored) else { return true };
                    !sampler.patch_icons(snapshot) || emit(snapshot.clone())
                }
            });
            if let Some(snapshot) = &last_snapshot {
                keeper.keep(snapshot, true);
            }
        }
        if com.is_ok() {
            unsafe { CoUninitialize() };
        }
    });
    if let Err(e) = thread {
        eprintln!("open apps sampler not started: {e}");
    }
    Handle { wake }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unnamed_processes_are_protected() {
        assert!(protected_name(""));
        assert!(protected_name(" "));
        assert!(protected_name("csrss.exe"));
        assert!(!protected_name("notepad.exe"));
    }

    #[test]
    fn a_baseline_comes_before_the_samples() {
        let (wake, woken) = mpsc::channel::<Wake>();
        let ms = Duration::from_millis;
        let mut steps = Vec::new();
        pace(&woken, (ms(5), ms(5)), |step| {
            steps.push(step);
            steps.len() < 4
        });
        assert_eq!(steps, [Step::Prime, Step::Sample, Step::Sample, Step::Sample]);
        drop(wake);
    }

    #[test]
    fn dropping_the_handle_ends_a_waiting_thread() {
        let (wake, woken) = mpsc::channel::<Wake>();
        let ms = Duration::from_millis;
        let thread = std::thread::spawn(move || pace(&woken, (Duration::from_secs(60), ms(1)), |_| true));
        std::thread::sleep(ms(20));
        drop(wake);
        thread.join().unwrap();
    }

    #[test]
    fn a_new_sampler_goes_on_with_the_charts_of_the_last_one() {
        let mut first = Sampler::new(Vec::new(), false);
        first.sample(15);
        std::thread::sleep(Duration::from_millis(30));
        let last = first.sample(15);
        assert_eq!(last.reading, 1);
        let mut next = Sampler::new(Vec::new(), false);
        next.resume(&last);
        next.sample(15);
        std::thread::sleep(Duration::from_millis(30));
        let snapshot = next.sample(15);
        assert_eq!(snapshot.reading, 2);
        assert_eq!(snapshot.system.cpu_history.len(), 2);
        assert_eq!(snapshot.system.cpu_history[0], last.system.cpu_history[0]);
    }

    #[test]
    fn an_open_app_and_its_unrelated_background_never_share_a_key() {
        let background = HashMap::from([("python.exe".to_string(), 1), ("other.exe".to_string(), 2)]);
        let apart = apart(background, |key| key == "python.exe");
        assert_eq!(apart.len(), 2);
        assert_eq!(apart.get("other.exe"), Some(&2));
        assert!(!apart.contains_key("python.exe"));
    }

    #[test]
    fn catalog_matches_background_apps_and_unique_args_exes_but_skips_shared_hosts() {
        use crate::catalog::model::{AppKind, LinkTarget, SHELL_PREFIX};
        let mk = |name: &str, exe: &str, args: Option<&str>, icon: &str| {
            let target = LinkTarget { exe: Some(exe.into()), args: args.map(Into::into), ..Default::default() };
            let mut app = CatalogApp::new(name.into(), AppKind::Win32, target, format!("{SHELL_PREFIX}{exe}"));
            app.icon = Some(icon.into());
            app
        };
        let apps = vec![
            mk("Spotify", r"C:\Apps\Spotify\Spotify.exe", None, "spotify-stem"),
            mk("Custom Tool", r"C:\Apps\Tool\tool.exe", Some("--tray"), "tool-stem"),
            mk("Web App", r"C:\Program Files\Google\Chrome\chrome.exe", Some("--app=https://a"), "pwa-stem"),
            mk("Shared A", r"C:\Apps\Runner\runner.exe", Some("--a"), "a-stem"),
            mk("Shared B", r"C:\Apps\Runner\runner.exe", Some("--b"), "b-stem"),
        ];
        let mut sampler =
            Sampler::with_icons(apps, false, IconCache::new(None, SharedIconCache::new(), Arc::new(|| {})));

        // Background process matching catalog gets friendly name + catalog icon.
        let (key, name, icon) = sampler.background_identity("Spotify.exe", r"c:\apps\spotify\spotify.exe", None, false);
        assert_eq!(key, r"win32:c:\apps\spotify\spotify.exe");
        assert_eq!(name, "Spotify");
        assert_eq!(icon.as_deref(), Some("spotify-stem"));

        // Known Windows background names stay intact.
        let (key, name, icon) =
            sampler.background_identity("SearchHost.exe", r"c:\windows\searchhost.exe", None, false);
        assert_eq!((key.as_str(), name.as_str(), icon), ("Windows Search", "Windows Search", None));

        // Unique non-host exe with shortcut args matches catalog.
        let (_, name, icon) = sampler.background_identity("tool.exe", r"c:\apps\tool\tool.exe", None, false);
        assert_eq!(name, "Custom Tool");
        assert_eq!(icon.as_deref(), Some("tool-stem"));

        // Shared host (chrome.exe) or multi-entry args exe (runner.exe) is NOT misattributed.
        assert!(sampler.catalog.find(r"c:\program files\google\chrome\chrome.exe", None).is_none());
        assert!(sampler.catalog.find(r"c:\apps\runner\runner.exe", None).is_none());
    }

    #[test]
    fn prime_sample_exposes_apps_and_memory_without_polluting_cpu_history() {
        let mut sampler = Sampler::new(Vec::new(), true);
        assert!(matches!(sampler.gpu, GpuSlot::Pending), "GPU must not open before prime");
        let prime = sampler.sample(15);
        assert_eq!(prime.system.cpu, None);
        assert!(prime.system.cpu_history.is_empty());
        assert_eq!(prime.system.gpu, None);
        assert!(prime.system.gpu_history.is_empty());
        assert!(prime.system.memory_total > prime.system.memory_used);
        assert!(prime.system.cores > 0);
        let own = std::process::id();
        let usage = prime
            .apps
            .iter()
            .chain(&prime.background)
            .find(|u| u.processes.iter().any(|p| p.pid == own))
            .expect("this process is listed on prime");
        assert!(usage.memory > 0);
        assert!(usage.history.is_empty(), "prime must not push fake 0.0 into per-app history");
        assert!(sampler.scores.is_empty(), "prime must not seed smoothed scores with 0 CPU");
        assert!(matches!(sampler.gpu, GpuSlot::Pending), "prime must not block on GPU open");
    }

    #[test]
    fn a_sample_sees_this_process_and_the_machine() {
        let mut sampler = Sampler::new(Vec::new(), true);
        let prime = sampler.sample(15);
        assert_eq!(prime.system.cpu, None);
        sampler.open_gpu();
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(200) {
            std::hint::spin_loop();
        }
        let snapshot = sampler.sample(15);
        let own = std::process::id();
        let usage = snapshot
            .apps
            .iter()
            .chain(&snapshot.background)
            .find(|u| u.processes.iter().any(|p| p.pid == own))
            .expect("this process is listed");
        assert!(snapshot.system.cpu.is_some());
        assert_eq!(snapshot.system.cpu_history.len(), 1);
        assert_eq!(usage.history.len(), 1);
        assert!(usage.cpu > 0.0 && usage.memory > 0, "{usage:?}");
        assert!(usage.protected, "the running Zuno cannot be ended");
        assert!(snapshot.system.memory_total > snapshot.system.memory_used);
        assert!(snapshot.system.cores > 0);
    }

    /// Not part of the suite: prints what a sample sees and costs. Run with `--ignored --nocapture`.
    #[test]
    #[ignore = "diagnostic"]
    fn print_a_sample() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        for gpu in [false, true] {
            let mut sampler = Sampler::new(Vec::new(), gpu);
            sampler.sample(15);
            let mut total = Duration::ZERO;
            let mut snapshot = Snapshot::default();
            for _ in 0..5 {
                std::thread::sleep(Duration::from_millis(500));
                let started = Instant::now();
                snapshot = sampler.sample(15);
                total += started.elapsed();
            }
            println!("gpu={gpu}: {:.1} ms per sample", total.as_secs_f64() * 200.0);
            println!("{:?}", snapshot.system);
            let mut apps: Vec<&Usage> = snapshot.apps.iter().collect();
            super::super::order(&mut apps, super::super::Sort::Usage);
            let (hidden, kept): (Vec<_>, Vec<_>) = snapshot.background.iter().partition(|u| u.system);
            for (title, list) in [("HIDDEN", hidden), ("KEPT", kept)] {
                let names: Vec<_> =
                    list.iter().map(|u| format!("{} [{}] x{}", u.name, u.exe, u.processes.len())).collect();
                println!("{title}: {}", names.join(", "));
            }
            let windows: Vec<_> = apps.iter().map(|u| (&u.name, u.system, u.protected)).collect();
            println!("WINDOWS (name, system, protected): {windows:?}");
            for u in apps.iter().take(8) {
                println!(
                    "{:30} {:5.1}% {:6} MB gpu {:4.1} x{}",
                    u.name,
                    u.cpu,
                    u.memory >> 20,
                    u.gpu,
                    u.processes.len()
                );
            }
        }
    }
}
