use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED};
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Threading::GetCurrentProcess;

pub fn init_sta() {
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
}

pub fn init_mta() {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
}

/// Converts a COM-allocated wide string to `String` and frees it.
pub fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string().unwrap_or_default() };
    unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
    s
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn pcwstr(w: &[u16]) -> PCWSTR {
    PCWSTR(w.as_ptr())
}

pub fn from_wide_buf(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// (current, peak) working set in MiB.
pub fn memory_mib() -> (f64, f64) {
    let mut c = PROCESS_MEMORY_COUNTERS::default();
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe { let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb); }
    let mib = |b: usize| b as f64 / (1024.0 * 1024.0);
    (mib(c.WorkingSetSize), mib(c.PeakWorkingSetSize))
}

pub fn expand_env(s: &str) -> String {
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
    let w = wide(s);
    let mut buf = vec![0u16; 4096];
    let n = unsafe { ExpandEnvironmentStringsW(pcwstr(&w), Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() {
        return s.to_string();
    }
    from_wide_buf(&buf)
}

pub fn hs(h: &windows::core::HSTRING) -> String {
    h.to_string_lossy()
}
