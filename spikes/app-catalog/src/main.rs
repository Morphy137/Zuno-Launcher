mod appsfolder;
mod icons;
mod model;
mod startmenu;
mod sys;

use model::{App, Dropped};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1000.0 * 10.0).round() / 10.0
}

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    let v = f();
    (v, t.elapsed())
}

fn mem_line(stage: &str) {
    let (cur, peak) = sys::memory_mib();
    println!("  mem after {stage:<22} working set {cur:6.1} MiB, peak {peak:6.1} MiB");
}

struct StrategyB {
    apps: Vec<App>,
    lnk_files: usize,
    unresolved: Vec<String>,
    lnk_time: Duration,
    store_time: Duration,
}

fn run_startmenu() -> StrategyB {
    let (lnk, lnk_time) = timed(|| startmenu::scan_lnk().expect("lnk scan"));
    // WinRT PackageManager on its own MTA thread.
    let (store, store_time) = timed(|| {
        std::thread::spawn(|| {
            sys::init_mta();
            startmenu::scan_store().expect("store scan")
        })
        .join()
        .unwrap()
    });
    let mut apps = lnk.apps;
    apps.extend(store);
    StrategyB { apps, lnk_files: lnk.lnk_files, unresolved: lnk.unresolved, lnk_time, store_time }
}

#[derive(Serialize)]
struct Catalog<'a> {
    source: &'static str,
    count: usize,
    apps: &'a [App],
}

#[derive(Serialize)]
struct Compare {
    appsfolder_count: usize,
    startmenu_count: usize,
    common: usize,
    only_in_appsfolder: Vec<String>,
    only_in_startmenu: Vec<String>,
    startmenu_unresolved_lnk: Vec<String>,
}

fn write_json<T: Serialize>(path: PathBuf, v: &T) {
    std::fs::write(path, serde_json::to_string_pretty(v).unwrap()).expect("write json");
}

fn scan(out: PathBuf, threads: usize, no_icons: bool, bench: bool) {
    std::fs::create_dir_all(&out).expect("create out dir");
    println!("== Strategy A: shell:AppsFolder");
    let (a_raw, a_cold) = timed(|| appsfolder::scan().expect("appsfolder scan"));
    mem_line("A cold scan");
    let (_, a_warm) = timed(|| appsfolder::scan().expect("appsfolder scan"));
    let a_raw_count = a_raw.len();
    let (mut a, a_dropped): (Vec<App>, Vec<Dropped>) = model::clean(a_raw);
    println!("  raw {a_raw_count} -> {} apps ({} dropped)", a.len(), a_dropped.len());
    println!("  cold scan {} ms, warm scan {} ms", ms(a_cold), ms(a_warm));
    mem_line("A warm scan");

    let mut icon_time = None;
    if !no_icons {
        let t = icons::extract_all(&mut a, &out, threads);
        icon_time = Some(t);
        let with = a.iter().filter(|x| x.icon32.is_some() && x.icon64.is_some()).count();
        println!("  icons: {with}/{} apps x 2 sizes in {} ms with {threads} thread(s) ({:.1} ms/app)", a.len(), ms(t), ms(t) / a.len() as f64);
        let by_src = a.iter().fold(BTreeMap::new(), |mut m: BTreeMap<_, usize>, x| {
            *m.entry(x.icon_source.unwrap_or("none")).or_default() += 1;
            m
        });
        println!("  icon sources: {by_src:?}");
        use std::sync::atomic::Ordering::Relaxed;
        println!(
            "  alpha stats: semi-transparent px {}, with colour > alpha (=> straight alpha) {}, images without alpha {}",
            icons::STATS.semi_transparent_px.load(Relaxed),
            icons::STATS.straight_evidence_px.load(Relaxed),
            icons::STATS.all_zero_alpha_images.load(Relaxed)
        );
        mem_line("icon extraction");
        if bench {
            for n in [1usize, 2, 4, 8] {
                let mut copy = a.clone();
                let dir = out.join(".bench");
                let t = icons::extract_all(&mut copy, &dir, n);
                println!("  bench: {n} thread(s): {} ms", ms(t));
                let _ = std::fs::remove_dir_all(&dir);
            }
            mem_line("icon bench");
        }
    }

    println!("== Strategy B: Start Menu .lnk + PackageManager");
    let b_cold = run_startmenu();
    mem_line("B cold scan");
    let b_warm = run_startmenu();
    let b_raw_count = b_cold.apps.len();
    let (b, _b_dropped) = model::clean(b_cold.apps.clone());
    println!(
        "  {} .lnk files ({} unresolved), raw {b_raw_count} -> {} apps",
        b_cold.lnk_files,
        b_cold.unresolved.len(),
        b.len()
    );
    println!(
        "  cold: lnk {} ms + store {} ms = {} ms;  warm: lnk {} ms + store {} ms = {} ms",
        ms(b_cold.lnk_time),
        ms(b_cold.store_time),
        ms(b_cold.lnk_time + b_cold.store_time),
        ms(b_warm.lnk_time),
        ms(b_warm.store_time),
        ms(b_warm.lnk_time + b_warm.store_time)
    );
    mem_line("B warm scan");

    let a_keys: BTreeMap<String, &App> = a.iter().map(|x| (model::dedupe_key(x), x)).collect();
    let b_keys: BTreeMap<String, &App> = b.iter().map(|x| (model::dedupe_key(x), x)).collect();
    let only_a: Vec<String> = a_keys.iter().filter(|(k, _)| !b_keys.contains_key(*k)).map(|(_, v)| format!("{} [{}]", v.name, v.id)).collect();
    let only_b: Vec<String> = b_keys.iter().filter(|(k, _)| !a_keys.contains_key(*k)).map(|(_, v)| format!("{} [{}]", v.name, v.id)).collect();
    let common = a_keys.keys().filter(|k| b_keys.contains_key(*k)).count();
    println!("== Compare: {common} in common, {} only in AppsFolder, {} only in Start Menu/PackageManager", only_a.len(), only_b.len());

    write_json(out.join("catalog.json"), &Catalog { source: "appsfolder", count: a.len(), apps: &a });
    write_json(out.join("dropped.json"), &a_dropped);
    write_json(out.join("catalog-startmenu.json"), &Catalog { source: "startmenu+packagemanager", count: b.len(), apps: &b });
    write_json(
        out.join("compare.json"),
        &Compare {
            appsfolder_count: a.len(),
            startmenu_count: b.len(),
            common,
            only_in_appsfolder: only_a,
            only_in_startmenu: only_b,
            startmenu_unresolved_lnk: b_cold.unresolved,
        },
    );

    println!("== Summary");
    println!("  A cold {} ms | A warm {} ms | B cold {} ms | B warm {} ms | icons {} ms", ms(a_cold), ms(a_warm), ms(b_cold.lnk_time + b_cold.store_time), ms(b_warm.lnk_time + b_warm.store_time), icon_time.map_or("-".into(), |t| ms(t).to_string()));
    let (_, peak) = sys::memory_mib();
    println!("  peak working set: {peak:.1} MiB");
    println!("  wrote {}", out.join("catalog.json").display());
}

fn main() {
    sys::init_sta();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| args.iter().any(|a| a == name);
    let value = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    match args.first().map(String::as_str) {
        Some("scan") => {
            let Some(out) = value("--out") else {
                eprintln!("scan requires --out <dir>");
                std::process::exit(2);
            };
            let threads = value("--threads").and_then(|t| t.parse().ok()).unwrap_or(4);
            scan(PathBuf::from(out), threads, flag("--no-icons"), flag("--bench"));
        }
        Some("props") => appsfolder::dump_props(args.get(1).map(String::as_str).unwrap_or("")).unwrap(),
        _ => {
            eprintln!("usage: spike-catalog scan --out <dir> [--threads N] [--no-icons] [--bench]\n       spike-catalog props <name-substring>");
            std::process::exit(2);
        }
    }
}
