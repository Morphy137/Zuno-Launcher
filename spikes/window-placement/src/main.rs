//! S1 spike: capture window positions, launch apps and place their windows.

mod detect;
mod launch;
mod place;
mod win;

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};

use detect::{Detector, Hook, PickReason, StrategyTimes};
use launch::{Kind, Target};
use win::Rect;

const USAGE: &str = "usage:
  spike-placement monitors
  spike-placement capture
  spike-placement launch <target> --monitor N --rect x,y,w,h [--maximized] [--args \"...\"]
                  [--timeout-ms 15000] [--grace-ms 1500] [--settle-ms 3000]
  spike-placement apply <layout.json> [--settle-ms 3000]
  spike-placement close <hwnd>...

<target>: exe path, folder, .ps1 script, AUMID or shell:AppsFolder\\<AUMID>.
--rect is the visible frame relative to the monitor work area, in physical pixels.";

#[derive(Serialize)]
struct CapturedWindow {
    hwnd: isize,
    pid: u32,
    exe: Option<String>,
    aumid: Option<String>,
    title: String,
    monitor: Option<usize>,
    monitor_device: Option<String>,
    monitor_dpi: Option<u32>,
    window_dpi: u32,
    state: &'static str,
    /// Absolute visible frame (DWMWA_EXTENDED_FRAME_BOUNDS).
    rect: Rect,
    /// Visible frame relative to the monitor work area: feed this to `launch --rect`.
    rel_rect: Option<Rect>,
    /// WINDOWPLACEMENT restore rect (workspace coords, includes invisible borders).
    normal_rect: Option<Rect>,
}

#[derive(Deserialize, Clone)]
struct LayoutEntry {
    target: String,
    #[serde(default)]
    args: Option<String>,
    monitor: usize,
    rect: [i32; 4],
    #[serde(default)]
    maximized: bool,
}

#[derive(Deserialize)]
struct Layout {
    entries: Vec<LayoutEntry>,
}

#[derive(Clone, Copy)]
struct Timing {
    timeout_ms: u64,
    grace_ms: u64,
    settle_ms: u64,
}

#[derive(Serialize, Default)]
struct RunResult {
    target: String,
    kind: Option<Kind>,
    ok: bool,
    error: Option<String>,
    launched_pid: Option<u32>,
    launched_exe: Option<String>,
    launch_call_ms: Option<u64>,
    strategies: StrategyTimes,
    picked_by: Option<PickReason>,
    found_ms: Option<u64>,
    hwnd: Option<isize>,
    window_pid: Option<u32>,
    window_exe: Option<String>,
    window_aumid: Option<String>,
    window_title: Option<String>,
    window_dpi: Option<u32>,
    /// Launch start → window first observed at the target rect/state.
    placed_ms: Option<u64>,
    /// Launch start → last re-apply needed because the app moved itself.
    stable_ms: Option<u64>,
    set_window_pos_passes: u32,
    /// App refused the exact size (min/max track size); position honoured.
    clamped: bool,
    reapplies: u32,
    target_rect: Option<Rect>,
    final_rect: Option<Rect>,
    final_state: Option<&'static str>,
    final_monitor: Option<usize>,
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("monitors") => print(&win::monitors()),
        Some("capture") => print(&capture()),
        Some("launch") => cmd_launch(&args[1..]),
        Some("apply") => cmd_apply(&args[1..]),
        Some("bench") => bench(),
        Some("close") => {
            for h in args[1..].iter().filter_map(|a| a.parse::<isize>().ok()) {
                win::close(win::hwnd_from(h));
            }
            0
        }
        _ => {
            eprintln!("{USAGE}");
            2
        }
    };
    std::process::exit(code);
}

fn print<T: Serialize>(v: &T) -> i32 {
    println!("{}", serde_json::to_string_pretty(v).unwrap());
    0
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn timing(args: &[String]) -> Timing {
    let n = |name, d| flag(args, name).and_then(|v| v.parse().ok()).unwrap_or(d);
    Timing { timeout_ms: n("--timeout-ms", 15000), grace_ms: n("--grace-ms", 1500), settle_ms: n("--settle-ms", 3000) }
}

fn capture() -> Vec<CapturedWindow> {
    let mons = win::monitors();
    win::app_windows()
        .into_iter()
        .filter_map(|h| {
            let title = win::title(h);
            if title.is_empty() {
                return None;
            }
            let pid = win::pid_of(h);
            let mon = win::monitor_of(h, &mons);
            let state = win::show_state(h);
            let normal_rect = win::normal_rect(h);
            // Minimized frames sit at -32000; the restore rect is what a layout needs.
            let rect = match (state, normal_rect) {
                ("minimized", Some(n)) => n,
                _ => win::frame_bounds(h),
            };
            Some(CapturedWindow {
                hwnd: h.0 as isize,
                pid,
                exe: win::exe_path(pid),
                aumid: win::aumid(h),
                title,
                monitor: mon.map(|m| m.index),
                monitor_device: mon.map(|m| m.device.clone()),
                monitor_dpi: mon.map(|m| m.dpi),
                window_dpi: win::window_dpi(h),
                state,
                rel_rect: mon.map(|m| Rect { x: rect.x - m.work.x, y: rect.y - m.work.y, ..rect }),
                rect,
                normal_rect,
            })
        })
        .collect()
}

fn cmd_launch(args: &[String]) -> i32 {
    let Some(target) = args.first() else {
        eprintln!("{USAGE}");
        return 2;
    };
    let rect = flag(args, "--rect").and_then(|r| {
        let v: Vec<i32> = r.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
    });
    let (Some(monitor), Some(rect)) = (flag(args, "--monitor").and_then(|m| m.parse().ok()), rect) else {
        eprintln!("{USAGE}");
        return 2;
    };
    let entry = LayoutEntry {
        target: target.clone(),
        args: flag(args, "--args").map(String::from),
        monitor,
        rect,
        maximized: args.iter().any(|a| a == "--maximized"),
    };
    let hook = Hook::start();
    let r = run_entry(&hook, &entry, timing(args));
    let ok = r.ok;
    print(&r);
    if ok { 0 } else { 1 }
}

fn cmd_apply(args: &[String]) -> i32 {
    let Some(path) = args.first() else {
        eprintln!("{USAGE}");
        return 2;
    };
    let layout: Layout = match std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
    {
        Ok(l) => l,
        Err(e) => {
            eprintln!("cannot read layout: {e}");
            return 2;
        }
    };
    let t = timing(args);
    let hook = Hook::start();
    let start = Instant::now();
    // Sequential on purpose: with several launches in flight, "new window" strategies cannot
    // tell whose window appeared unless identity matching is reliable.
    let results: Vec<RunResult> = layout.entries.iter().map(|e| run_entry(&hook, e, t)).collect();
    let ok = results.iter().filter(|r| r.ok).count();
    #[derive(Serialize)]
    struct Summary<'a> {
        total_ms: u64,
        ok: usize,
        failed: usize,
        results: &'a [RunResult],
    }
    print(&Summary { total_ms: start.elapsed().as_millis() as u64, ok, failed: results.len() - ok, results: &results });
    if ok == results.len() { 0 } else { 1 }
}

fn run_entry(hook: &Hook, e: &LayoutEntry, t: Timing) -> RunResult {
    let target = Target::parse(&e.target, e.args.clone());
    let mut res = RunResult { target: e.target.clone(), kind: Some(target.kind), ..Default::default() };
    let mons = win::monitors();
    let Some(mon) = mons.get(e.monitor) else {
        res.error = Some(format!("monitor {} not found ({} available)", e.monitor, mons.len()));
        return res;
    };
    let goal = Rect { x: mon.work.x + e.rect[0], y: mon.work.y + e.rect[1], w: e.rect[2], h: e.rect[3] };
    res.target_rect = Some(goal);

    hook.clear();
    let before = win::app_window_set();
    let start = Instant::now();
    let ms = |at: Instant| at.duration_since(start).as_millis() as u64;
    let mut det = Detector::new(&target, before, start);
    match launch::launch(&target) {
        Ok(l) => {
            res.launched_pid = l.pid;
            res.launched_exe = l.exe.clone();
            det.set_launched(l);
        }
        Err(err) => {
            res.error = Some(format!("launch failed: {err}"));
            return res;
        }
    }
    res.launch_call_ms = Some(ms(Instant::now()));

    let deadline = start + Duration::from_millis(t.timeout_ms);
    let picked = loop {
        if let Some(p) = det.poll(&hook.drain(), t.grace_ms) {
            break Some(p);
        }
        if Instant::now() > deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let Some((hwnd_v, reason)) = picked else {
        res.strategies = det.times.clone();
        res.error = Some("no window found before timeout".into());
        return res;
    };
    let hwnd = win::hwnd_from(hwnd_v);
    res.found_ms = Some(ms(Instant::now()));
    res.picked_by = Some(reason);
    res.hwnd = Some(hwnd_v);
    let wpid = win::pid_of(hwnd);
    res.window_pid = Some(wpid);
    res.window_exe = win::exe_path(wpid);
    res.window_aumid = win::aumid(hwnd);

    match place::place(hwnd, goal, e.maximized) {
        Ok(p) => res.set_window_pos_passes = p,
        Err(err) => {
            // Typically E_ACCESSDENIED: UIPI blocks moving windows of elevated processes.
            res.error = Some(format!("SetWindowPos failed: {err}"));
        }
    }

    // Apps such as Chrome, VS Code or Terminal restore their own saved bounds shortly after
    // showing; watch for a while and re-apply when the window drifts.
    let mut last_change = Instant::now();
    while last_change.elapsed() < Duration::from_millis(t.settle_ms) {
        let _ = det.poll(&hook.drain(), t.grace_ms);
        if place::is_placed(hwnd, goal, e.maximized, mon.handle) {
            res.placed_ms.get_or_insert(ms(Instant::now()));
        } else if !res.clamped && res.reapplies < 10 {
            let before = win::frame_bounds(hwnd);
            res.reapplies += 1;
            let _ = place::place(hwnd, goal, e.maximized);
            let after = win::frame_bounds(hwnd);
            // A re-apply that changes nothing means the app enforces a minimum/maximum size
            // (WM_GETMINMAXINFO, e.g. Chrome ~500 px wide): accept it instead of fighting.
            if !e.maximized && after == before && (after.x, after.y) == (goal.x, goal.y) {
                res.clamped = true;
                res.placed_ms.get_or_insert(ms(Instant::now()));
            }
            last_change = Instant::now();
            res.stable_ms = Some(ms(last_change));
        }
        std::thread::sleep(Duration::from_millis(20));
    }

    res.strategies = det.times.clone();
    res.window_title = Some(win::title(hwnd));
    res.window_dpi = Some(win::window_dpi(hwnd));
    res.final_rect = Some(win::frame_bounds(hwnd));
    res.final_state = Some(win::show_state(hwnd));
    res.final_monitor = win::monitor_of(hwnd, &win::monitors()).map(|m| m.index);
    let final_rect = win::frame_bounds(hwnd);
    res.ok = place::is_placed(hwnd, goal, e.maximized, mon.handle)
        || (res.clamped && (final_rect.x, final_rect.y) == (goal.x, goal.y));
    if !res.ok && res.error.is_none() {
        res.error = Some("window not at target after settle".into());
    }
    res
}

/// Cost of one polling step's building blocks (for the event-driven vs polling decision).
fn bench() -> i32 {
    let n = 200;
    let t = Instant::now();
    for _ in 0..n {
        std::hint::black_box(win::app_windows());
    }
    let enum_us = t.elapsed().as_micros() / n;
    let t = Instant::now();
    for _ in 0..n {
        std::hint::black_box(win::process_tree(std::process::id()));
    }
    let tree_us = t.elapsed().as_micros() / n;
    let wins = win::app_windows();
    let t = Instant::now();
    for h in &wins {
        std::hint::black_box(win::aumid(*h));
    }
    let aumid_us = t.elapsed().as_micros() / wins.len().max(1) as u128;
    let t = Instant::now();
    for _ in 0..20 {
        std::hint::black_box(win::console_host_window(std::process::id()));
    }
    let console_us = t.elapsed().as_micros() / 20;
    println!("enum_app_windows_us={enum_us} process_tree_us={tree_us} aumid_per_window_us={aumid_us} console_probe_us={console_us} windows={}", wins.len());
    0
}
