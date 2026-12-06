//! Dev harness for set placement, outside the app (timings and live checks):
//!
//! ```text
//! cargo run -p zuno-core --example placement -- displays
//! cargo run -p zuno-core --example placement -- apply   <set.json>   # launch + place, print timings
//! cargo run -p zuno-core --example placement -- capture <set.json>   # save current positions into the file
//! cargo run -p zuno-core --example placement -- tile    <set.json>   # arrange the set's windows in a grid
//! cargo run -p zuno-core --example placement -- scatter <set.json>   # move the set's windows elsewhere
//! cargo run -p zuno-core --example placement -- close   <set.json>   # close the windows `apply` opened
//! ```
//!
//! `<set.json>` is a config `Set` (`id`, `name`, `items`, `layout`). Windows opened by `apply`
//! are remembered next to it (`<set.json>.windows`) so `capture` finds folders and scripts too.

#[cfg(windows)]
fn main() {
    use std::{collections::BTreeMap, fs};

    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
    use zuno_core::{
        catalog::{CatalogCache, lookup::Lookup},
        config::Set,
        placement::{self, layout::Frame, matching, native, session},
    };

    // The app gets Per-Monitor-V2 from its manifest; the harness opts in here.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("displays");
    if command == "windows" {
        for w in placement::open_windows() {
            println!("{:>10} {:?} {:?} {:?}", w.hwnd, w.title, w.identity.exe, w.identity.aumid);
        }
        return;
    }
    if command == "probe" {
        let pid: u32 = args[1].parse().expect("pid");
        println!("console host of {pid}: {:?}", native::console_host_window(pid));
        return;
    }
    if command == "displays" {
        for d in native::displays() {
            println!("{} primary={} bounds={:?} work={:?} dpi={}", d.id, d.primary, d.bounds, d.work, d.dpi);
        }
        return;
    }
    let path = args.get(1).expect("set.json path");
    let windows_path = format!("{path}.windows");
    let mut set: Set = serde_json::from_str(&fs::read_to_string(path).expect("read set")).expect("parse set");
    let remembered: BTreeMap<String, isize> =
        fs::read_to_string(&windows_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let apps = CatalogCache::default_dir().map(|d| CatalogCache::new(d).load().apps).unwrap_or_default();
    let lookup = Lookup::new(&apps);
    let windir = placement::windows_dir();
    let probes: Vec<_> = set
        .items
        .iter()
        .map(|item| placement::probe(item, &lookup, &windir, remembered.get(&item.id).copied()))
        .collect();
    let found = || matching::assign(&probes, &placement::open_windows());

    match command {
        "apply" => {
            let open = found();
            let requests = set
                .items
                .iter()
                .zip(&probes)
                .zip(open)
                .map(|((item, probe), open)| session::Request {
                    key: item.id.clone(),
                    item: item.clone(),
                    identity: probe.identity.clone(),
                    layout: set.layout.get(&item.id).cloned(),
                    // Only windows this harness opened are reused, like the app does.
                    window: open.filter(|w| remembered.get(&item.id) == Some(w)),
                    launch: true,
                })
                .collect();
            let reports = session::apply(requests, |_| {});
            println!(
                "{:<44} {:<9} {:<12} {:>8} {:>7} {:>7} {:>6}",
                "item", "outcome", "found", "launch", "found", "placed", "done"
            );
            let mut windows = remembered.clone();
            for r in &reports {
                let ms = |v: Option<u64>| v.map_or("-".into(), |v| v.to_string());
                println!(
                    "{:<44} {:<9} {:<12} {:>8} {:>7} {:>7} {:>6}{}",
                    r.key,
                    format!("{:?}", r.outcome),
                    r.found.map_or("-".into(), |f| format!("{f:?}")),
                    ms(r.launched_ms),
                    ms(r.found_ms),
                    ms(r.placed_ms),
                    r.done_ms,
                    r.failure.map_or(String::new(), |f| format!("  {f:?} {}", r.detail.clone().unwrap_or_default())),
                );
                if let Some(w) = r.window {
                    windows.insert(r.key.clone(), w);
                }
            }
            fs::write(&windows_path, serde_json::to_string(&windows).unwrap()).expect("write windows");
        }
        "capture" => {
            let displays = native::displays();
            set.layout = set
                .items
                .iter()
                .zip(found())
                .filter_map(|(item, w)| Some((item.id.clone(), placement::capture(w?, &displays)?)))
                .collect();
            println!("captured {} of {} items", set.layout.len(), set.items.len());
            fs::write(path, serde_json::to_string_pretty(&set).unwrap()).expect("write set");
        }
        "scatter" => {
            for (i, w) in found().into_iter().enumerate() {
                if let Some(w) = w {
                    let step = 40 * i as i32;
                    let _ = native::place(w, Frame::new(60 + step, 60 + step, 700, 500), false);
                }
            }
        }
        "tile" => {
            // Stands in for the user arranging the set: a 3×3 grid on the primary work area.
            let work = native::displays().into_iter().find(|d| d.primary).expect("primary").work;
            let (w, h) = (work.width / 3, work.height / 3);
            for (i, window) in found().into_iter().enumerate() {
                if let Some(window) = window {
                    let (col, row) = (i as i32 % 3, i as i32 / 3);
                    let _ = native::place(window, Frame::new(work.x + col * w, work.y + row * h, w, h), false);
                }
            }
        }
        "close" => {
            use windows::Win32::{
                Foundation::{HWND, LPARAM, WPARAM},
                UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE},
            };
            for w in remembered.values() {
                unsafe {
                    let _ = PostMessageW(Some(HWND(*w as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            let _ = fs::remove_file(&windows_path);
        }
        other => eprintln!("unknown command {other}"),
    }
}

#[cfg(not(windows))]
fn main() {}
