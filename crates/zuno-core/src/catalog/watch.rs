//! Freshness without polling. Three signals, all event-driven and idle at zero CPU:
//! - `ReadDirectoryChangesW` on the two Start Menu `Programs` roots (Win32 installs/removals),
//! - `PackageCatalog` events (Store installs, updates, removals),
//! - the caller's own "window shown after a long time" safety net.
//!
//! Installers write many files, so every signal funnels into one debouncer that fires the
//! callback once things go quiet (and at the latest after [`MAX_WAIT`]).

use std::{
    path::PathBuf,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

use windows::{
    ApplicationModel::{
        PackageCatalog, PackageInstallingEventArgs, PackageUninstallingEventArgs, PackageUpdatingEventArgs,
    },
    Foundation::TypedEventHandler,
    Win32::{
        Foundation::{CloseHandle, GENERIC_READ},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_CREATION,
            FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
            FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
        },
        System::Com::CoIncrementMTAUsage,
    },
};

const DEBOUNCE: Duration = Duration::from_millis(1500);
const MAX_WAIT: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    StartMenu,
    Package,
}

/// Handle of the running watchers. They live for the whole process; the type exists so the
/// host has something to keep in its state and a place to grow a `stop()` later.
pub struct Watcher {
    package_events: bool,
}

impl Watcher {
    /// Whether the Store event subscription is active (the directory watch always is).
    pub fn package_events(&self) -> bool {
        self.package_events
    }
}

/// Starts the watchers. `on_change` runs on the debouncer thread, once per burst of changes.
pub fn start(on_change: impl Fn(&[Source]) + Send + 'static) -> Watcher {
    let (tx, rx) = mpsc::channel::<Source>();
    thread::Builder::new()
        .name("zuno-catalog-debounce".into())
        .spawn(move || debounce(rx, on_change))
        .expect("spawn debouncer");

    for root in start_menu_roots() {
        let tx = tx.clone();
        let spawned =
            thread::Builder::new().name("zuno-startmenu-watch".into()).spawn(move || watch_directory(root, tx));
        if let Err(e) = spawned {
            eprintln!("start menu watcher not started: {e}");
        }
    }

    Watcher { package_events: subscribe_packages(tx) }
}

fn debounce(rx: mpsc::Receiver<Source>, on_change: impl Fn(&[Source])) {
    while let Ok(first) = rx.recv() {
        let burst_start = Instant::now();
        let mut sources = vec![first];
        loop {
            let remaining = MAX_WAIT.saturating_sub(burst_start.elapsed());
            match rx.recv_timeout(DEBOUNCE.min(remaining)) {
                Ok(source) if !remaining.is_zero() => {
                    if !sources.contains(&source) {
                        sources.push(source);
                    }
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        on_change(&sources);
    }
}

fn start_menu_roots() -> Vec<PathBuf> {
    ["ProgramData", "APPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"))
        .filter(|p| p.is_dir())
        .collect()
}

/// Blocks in `ReadDirectoryChangesW` (no CPU while nothing changes) and reports every change.
fn watch_directory(root: PathBuf, tx: Sender<Source>) {
    let wide: Vec<u16> = root.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe {
        CreateFileW(
            windows::core::PCWSTR(wide.as_ptr()),
            FILE_LIST_DIRECTORY.0 | GENERIC_READ.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    };
    let Ok(handle) = handle else {
        eprintln!("cannot watch {}", root.display());
        return;
    };
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_DIR_NAME
        | FILE_NOTIFY_CHANGE_LAST_WRITE
        | FILE_NOTIFY_CHANGE_CREATION;
    // u32 backing store keeps the buffer aligned for FILE_NOTIFY_INFORMATION.
    let mut buffer = vec![0u32; 4096];
    loop {
        let mut returned = 0u32;
        let result = unsafe {
            ReadDirectoryChangesW(
                handle,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 4) as u32,
                true,
                filter,
                Some(&mut returned),
                None,
                None,
            )
        };
        if result.is_err() {
            break;
        }
        // `returned == 0` means the buffer overflowed: something changed, we just lost the details.
        eprintln!("start menu change under {}", root.display());
        if tx.send(Source::StartMenu).is_err() {
            break;
        }
    }
    unsafe {
        let _ = CloseHandle(handle);
    }
}

/// Subscribes to completed package installs, updates and removals for the current user.
/// Returns false (with a log line) if WinRT refuses; the directory watch still covers Win32.
///
/// The catalog object is not `Send`, so a dedicated thread creates it, subscribes and then parks
/// for the rest of the process, keeping it alive at zero cost.
fn subscribe_packages(tx: Sender<Source>) -> bool {
    // WinRT callbacks arrive on MTA threads; keep one alive for the whole process, since the
    // UI thread is an STA.
    unsafe {
        let _ = CoIncrementMTAUsage();
    }
    let (ready_tx, ready_rx) = mpsc::channel::<bool>();
    let spawned =
        thread::Builder::new().name("zuno-package-events".into()).spawn(move || match register_package_events(tx) {
            Ok(catalog) => {
                let _ = ready_tx.send(true);
                let _keep_alive = catalog;
                loop {
                    thread::park();
                }
            }
            Err(e) => {
                eprintln!("package catalog events unavailable: {e}");
                let _ = ready_tx.send(false);
            }
        });
    spawned.is_ok() && ready_rx.recv().unwrap_or(false)
}

fn register_package_events(tx: Sender<Source>) -> windows::core::Result<PackageCatalog> {
    let catalog = PackageCatalog::OpenForCurrentUser()?;
    let on_install = tx.clone();
    catalog.PackageInstalling(&TypedEventHandler::new(
        move |_, args: windows::core::Ref<PackageInstallingEventArgs>| {
            if args.as_ref().is_some_and(|a| a.IsComplete().unwrap_or(true)) {
                eprintln!("package event: installed");
                let _ = on_install.send(Source::Package);
            }
            Ok(())
        },
    ))?;
    let on_update = tx.clone();
    catalog.PackageUpdating(&TypedEventHandler::new(
        move |_, args: windows::core::Ref<PackageUpdatingEventArgs>| {
            if args.as_ref().is_some_and(|a| a.IsComplete().unwrap_or(true)) {
                eprintln!("package event: updated");
                let _ = on_update.send(Source::Package);
            }
            Ok(())
        },
    ))?;
    catalog.PackageUninstalling(&TypedEventHandler::new(
        move |_, args: windows::core::Ref<PackageUninstallingEventArgs>| {
            if args.as_ref().is_some_and(|a| a.IsComplete().unwrap_or(true)) {
                eprintln!("package event: uninstalled");
                let _ = tx.send(Source::Package);
            }
            Ok(())
        },
    ))?;
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    #[test]
    fn a_burst_of_signals_fires_once_with_all_sources() {
        let (tx, rx) = mpsc::channel();
        let calls = Arc::new(Mutex::new(Vec::<Vec<Source>>::new()));
        let seen = calls.clone();
        let worker = thread::spawn(move || debounce(rx, move |s| seen.lock().unwrap().push(s.to_vec())));
        for source in [Source::StartMenu, Source::StartMenu, Source::Package, Source::StartMenu] {
            tx.send(source).unwrap();
            thread::sleep(Duration::from_millis(20));
        }
        thread::sleep(DEBOUNCE + Duration::from_millis(400));
        drop(tx);
        worker.join().unwrap();
        assert_eq!(*calls.lock().unwrap(), [vec![Source::StartMenu, Source::Package]]);
    }

    #[test]
    fn separated_bursts_fire_separately() {
        let (tx, rx) = mpsc::channel();
        let calls = Arc::new(Mutex::new(0));
        let seen = calls.clone();
        let worker = thread::spawn(move || debounce(rx, move |_| *seen.lock().unwrap() += 1));
        tx.send(Source::StartMenu).unwrap();
        thread::sleep(DEBOUNCE + Duration::from_millis(400));
        tx.send(Source::Package).unwrap();
        thread::sleep(DEBOUNCE + Duration::from_millis(400));
        drop(tx);
        worker.join().unwrap();
        assert_eq!(*calls.lock().unwrap(), 2);
    }
}
