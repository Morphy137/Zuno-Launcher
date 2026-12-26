//! Zuno's installer and uninstaller window.
//!
//! The same executable has two lives. With the NSIS package appended to it (`installer/build.ps1`) it is the
//! setup people download; without it, installed next to `zuno.exe`, it is the uninstaller. The copying, the
//! registry and the clean-up stay in `installer/zuno.nsi`, run silently behind the window, so unattended
//! updates (`/S /UPDATE /R`) skip the window and behave as they always did.
#![windows_subsystem = "windows"]

mod package;
mod setup;
mod system;
mod window;

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{Duration, Instant},
};

use package::Package;
use setup::{Job, Setup};

/// Exit code of a setup that could not even start.
const FAILED: u8 = 2;

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(FAILED)),
        Err(e) => {
            system::message(&e.to_string());
            ExitCode::from(FAILED)
        }
    }
}

fn run() -> std::io::Result<i32> {
    let exe = std::env::current_exe()?;
    let arguments = system::raw_arguments();
    let Some(package) = Package::open(&exe)? else {
        return uninstall(&exe, &arguments);
    };
    let work = WorkDir::create()?;
    if setup::is_unattended(&arguments) {
        let program = package.extract(&work.0)?;
        return setup::run(&program, &arguments);
    }
    if !system::claim_single_window() {
        return Ok(0);
    }
    let setup = Setup::install(&arguments, package.size_mb());
    let job = Job::Install { package, work: work.0.clone() };
    match window::open(setup, job, &work.0) {
        Ok(()) => Ok(0),
        // No WebView2 on this PC: NSIS has pages of its own.
        Err(job) => setup::run(&job.program()?, &arguments),
    }
}

/// The program cannot delete itself while it runs, so it works from a copy in the temporary folder.
fn uninstall(exe: &Path, arguments: &str) -> std::io::Result<i32> {
    let Some(folder) = arguments.strip_prefix("/UNINSTALL=") else {
        let folder = exe.parent().unwrap_or(Path::new("."));
        let copy = std::env::temp_dir().join(format!("{}-uninstall.exe", setup::PRODUCT));
        // It fails when the copy is already open: starting it again brings that window forward.
        if let Err(e) = fs::copy(exe, &copy)
            && !copy.exists()
        {
            return Err(e);
        }
        let child = system::raw_command(&copy, &format!("/UNINSTALL={}", folder.display())).spawn()?;
        system::let_take_foreground(child.id());
        return Ok(0);
    };
    if !system::claim_single_window() {
        return Ok(0);
    }
    let folder = PathBuf::from(folder);
    let work = WorkDir::create()?;
    let job = Job::Uninstall { folder: folder.clone(), work: work.0.clone() };
    match window::open(Setup::uninstall(folder.clone()), job, &work.0) {
        Ok(()) => Ok(0),
        Err(_) => Ok(Command::new(folder.join("uninstall.exe")).status()?.code().unwrap_or(0)),
    }
}

/// A folder of this run's own, gone when it ends.
struct WorkDir(PathBuf);

impl WorkDir {
    fn create() -> std::io::Result<Self> {
        let dir = std::env::temp_dir().join(format!("{}-setup-{}", setup::PRODUCT, std::process::id()));
        if dir.exists() {
            fs::remove_dir_all(&dir)?;
        }
        fs::create_dir(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        // The browser process lets go of its data shortly after the window closes.
        let deadline = Instant::now() + Duration::from_secs(5);
        while fs::remove_dir_all(&self.0).is_err() && self.0.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
