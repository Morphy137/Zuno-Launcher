//! Windows side of the Focus widget: the end sound, lowering the volume of media apps and the
//! location used for sunrise and sunset. Everything here is a public API and runs only when asked.

use std::{collections::HashMap, sync::OnceLock, sync::mpsc};

use windows::{
    Devices::Geolocation::Geolocator,
    Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager,
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::{
            IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
            PlaySoundW, SND_ALIAS, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, eMultimedia, eRender,
        },
        System::{
            Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            SystemInformation::{GetLocalTime, GetSystemTime},
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::{Interface, PWSTR, Result, w},
};

use super::{Clock, EndSound};

/// Media apps keep this share of their volume while focusing.
const DUCKED: f32 = 0.3;

// ---- End sound ----------------------------------------------------------------------------------

/// Plays the end-of-phase sound without waiting for it.
pub fn play(sound: EndSound) {
    let played = unsafe {
        match sound {
            EndSound::None => return,
            EndSound::System => PlaySoundW(w!("SystemNotification"), None, SND_ALIAS | SND_ASYNC),
            EndSound::Chime => {
                static CHIME: OnceLock<Vec<u8>> = OnceLock::new();
                // With SND_MEMORY the "name" is the WAV itself; the buffer is static.
                let wav = CHIME.get_or_init(chime);
                PlaySoundW(
                    windows::core::PCWSTR(wav.as_ptr().cast()),
                    None,
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                )
            }
        }
    };
    if !played.as_bool() {
        eprintln!("focus end sound not played");
    }
}

/// A soft two-note chime, synthesized so no asset is shipped (16-bit mono WAV).
fn chime() -> Vec<u8> {
    const RATE: u32 = 22_050;
    // (frequency, start seconds)
    const NOTES: [(f32, f32); 2] = [(880.0, 0.0), (1318.5, 0.18)];
    let samples = (RATE as f32 * 1.1) as u32;
    let mut wav = Vec::with_capacity(44 + samples as usize * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + samples * 2).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples * 2).to_le_bytes());
    for i in 0..samples {
        let t = i as f32 / RATE as f32;
        let value: f32 = NOTES
            .iter()
            .filter(|(_, start)| t >= *start)
            .map(|(frequency, start)| {
                let age = t - start;
                // A short attack avoids a click; the tail decays on its own.
                let envelope = (age / 0.008).min(1.0) * (-age * 4.5).exp();
                (age * frequency * std::f32::consts::TAU).sin() * envelope * 0.22
            })
            .sum();
        wav.extend_from_slice(&((value * f32::from(i16::MAX)) as i16).to_le_bytes());
    }
    wav
}

// ---- Media volume -------------------------------------------------------------------------------

/// Lowers and restores the volume of apps that own a media session, on its own thread so a slow
/// audio service never blocks the UI. Dropping it restores the volumes and waits for that.
pub struct Ducker {
    commands: Option<mpsc::Sender<bool>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Ducker {
    pub fn start() -> Self {
        let (commands, receiver) = mpsc::channel::<bool>();
        let thread = std::thread::Builder::new()
            .name("zuno-focus-volume".into())
            .spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                // Session instance id → (volume before, volume we set).
                let mut lowered: HashMap<String, (f32, f32)> = HashMap::new();
                while let Ok(lower) = receiver.recv() {
                    if let Err(e) = apply(lower, &mut lowered) {
                        eprintln!("focus volume change failed: {e:?}");
                    }
                }
                let _ = apply(false, &mut lowered);
            })
            .map_err(|e| eprintln!("cannot start the focus volume thread: {e}"))
            .ok();
        Self { commands: Some(commands), thread }
    }

    pub fn set(&self, lower: bool) {
        if let Some(commands) = &self.commands {
            let _ = commands.send(lower);
        }
    }
}

impl Drop for Ducker {
    fn drop(&mut self) {
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn apply(lower: bool, lowered: &mut HashMap<String, (f32, f32)>) -> Result<()> {
    let sources = if lower { media_sources().unwrap_or_default() } else { Vec::new() };
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        for index in 0..sessions.GetCount()? {
            let Ok(control) = sessions.GetSession(index).and_then(|s| s.cast::<IAudioSessionControl2>()) else {
                continue;
            };
            let Ok(volume) = control.cast::<ISimpleAudioVolume>() else { continue };
            let Ok(raw) = control.GetSessionInstanceIdentifier() else { continue };
            let id = raw.to_string().unwrap_or_default();
            windows::Win32::System::Com::CoTaskMemFree(Some(raw.0.cast_const().cast()));
            let current = volume.GetMasterVolume()?;
            if lower {
                let matches = control
                    .GetProcessId()
                    .ok()
                    .and_then(process_name)
                    .is_some_and(|name| owns_media(&name, &sources));
                if matches && !lowered.contains_key(&id) {
                    let target = current * DUCKED;
                    volume.SetMasterVolume(target, std::ptr::null())?;
                    lowered.insert(id, (current, target));
                }
            } else if let Some((before, set)) = lowered.get(&id).copied() {
                // A volume the user changed in the meantime is theirs.
                if (current - set).abs() < 0.01 {
                    volume.SetMasterVolume(before, std::ptr::null())?;
                }
            }
        }
    }
    if !lower {
        lowered.clear();
    }
    Ok(())
}

/// AUMIDs (or executable names) of the apps with a media session.
fn media_sources() -> Result<Vec<String>> {
    let sessions = Manager::RequestAsync()?.join()?.GetSessions()?;
    Ok(sessions.into_iter().filter_map(|s| s.SourceAppUserModelId().ok()).map(|s| s.to_string()).collect())
}

fn process_name(pid: u32) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let result =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        result.ok()?;
    }
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    path.rsplit('\\').next().map(str::to_string)
}

/// Whether the process `exe` is the app behind one of the media `sources`: `Spotify.exe` matches
/// `Spotify.exe` and the packaged `SpotifyAB.SpotifyMusic_…!Spotify`.
fn owns_media(exe: &str, sources: &[String]) -> bool {
    let exe = exe.to_ascii_lowercase();
    let stem = exe.strip_suffix(".exe").unwrap_or(&exe);
    stem.len() >= 3 && sources.iter().any(|s| s.to_ascii_lowercase().contains(stem))
}

// ---- Time and place -----------------------------------------------------------------------------

/// The local time of day.
pub fn now() -> Clock {
    let now = unsafe { GetLocalTime() };
    Clock::new(now.wHour, now.wMinute)
}

/// Seconds already elapsed in the current minute.
pub fn second() -> u16 {
    unsafe { GetLocalTime() }.wSecond
}

/// The local time zone, minutes ahead of UTC (daylight saving included).
pub fn utc_offset() -> i32 {
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let minutes = |t: windows::Win32::Foundation::SYSTEMTIME| i32::from(t.wHour) * 60 + i32::from(t.wMinute);
    let mut offset = minutes(local) - minutes(utc);
    if local.wDay != utc.wDay {
        // The two are on different days; time zones stay within -12..+14 h.
        offset += if offset < 0 { 24 * 60 } else { -24 * 60 };
    }
    offset
}

/// This PC's latitude and longitude from Windows location, if the user allows it. Blocks while
/// Windows finds it: call from a background thread.
pub fn location() -> Option<(f64, f64)> {
    let read = || -> Result<(f64, f64)> {
        let position = Geolocator::new()?.GetGeopositionAsync()?.join()?.Coordinate()?.Point()?.Position()?;
        Ok((position.Latitude, position.Longitude))
    };
    read().map_err(|e| eprintln!("location unavailable: {e:?}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_sources_name_their_process() {
        let sources = vec!["SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".to_string(), "MSEdge".to_string()];
        assert!(owns_media("Spotify.exe", &sources));
        assert!(owns_media("msedge.exe", &sources));
        assert!(!owns_media("zuno.exe", &sources));
        assert!(!owns_media("ms.exe", &sources));
    }

    #[test]
    fn the_chime_is_a_complete_wav() {
        let wav = chime();
        let data = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 44 + data);
    }
}
