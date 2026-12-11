//! Volume of the app behind a media session, through Core Audio: its sessions on the default
//! output (what the Windows volume mixer shows), or the output's own volume when none matches.
//! Every call is self-contained and short; call it off the UI thread.

use windows::{
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            Endpoints::IAudioEndpointVolume, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
    core::{Interface, Result},
};

use crate::{
    widgets::media::audio_executables,
    window::desktop::{aumid_of, image_of},
};

/// The volume of `source`, 0..=1.
pub fn get(source: &str) -> Option<f32> {
    with_com(|| {
        let device = default_output()?;
        if let Some(volume) = app_volumes(&device, source)?.first() {
            return unsafe { volume.GetMasterVolume() };
        }
        unsafe { endpoint(&device)?.GetMasterVolumeLevelScalar() }
    })
}

/// Sets the volume of `source`.
pub fn set(source: &str, level: f32) {
    let level = level.clamp(0.0, 1.0);
    with_com(|| {
        let device = default_output()?;
        let volumes = app_volumes(&device, source)?;
        for volume in &volumes {
            unsafe { volume.SetMasterVolume(level, std::ptr::null())? };
        }
        if volumes.is_empty() {
            unsafe { endpoint(&device)?.SetMasterVolumeLevelScalar(level, std::ptr::null())? };
        }
        Ok(())
    });
}

/// Moves the volume of `source` by `delta` and returns the new level.
pub fn nudge(source: &str, delta: f32) -> Option<f32> {
    let level = (get(source)? + delta).clamp(0.0, 1.0);
    set(source, level);
    Some(level)
}

fn with_com<T>(f: impl FnOnce() -> Result<T>) -> Option<T> {
    unsafe {
        // Fails when the thread already uses another model; COM still works then.
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = f();
        if init.is_ok() {
            CoUninitialize();
        }
        result.ok()
    }
}

fn default_output() -> Result<IMMDevice> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia)
    }
}

fn endpoint(device: &IMMDevice) -> Result<IAudioEndpointVolume> {
    unsafe { device.Activate(CLSCTX_ALL, None) }
}

/// The audio sessions of the processes behind `source`.
fn app_volumes(device: &IMMDevice, source: &str) -> Result<Vec<ISimpleAudioVolume>> {
    let executables = audio_executables(source);
    let mut found = Vec::new();
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for i in 0..sessions.GetCount()? {
            let Ok(control) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else {
                continue;
            };
            let Ok(pid) = control.GetProcessId() else { continue };
            if pid != 0 && is_source(pid, source, &executables) {
                found.push(control.cast::<ISimpleAudioVolume>()?);
            }
        }
    }
    Ok(found)
}

fn is_source(pid: u32, source: &str, executables: &[String]) -> bool {
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        return false;
    };
    let aumid = aumid_of(process);
    let image = image_of(process);
    let _ = unsafe { CloseHandle(process) };
    aumid.is_some_and(|a| a.eq_ignore_ascii_case(source))
        || image
            .and_then(|path| path.rsplit('\\').next().map(str::to_lowercase))
            .is_some_and(|name| executables.contains(&name))
}
