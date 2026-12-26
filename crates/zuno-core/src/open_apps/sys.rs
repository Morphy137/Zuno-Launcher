//! The machine side of a sample: every process in one `NtQuerySystemInformation` call (no handle
//! per process), memory, processor facts and file descriptions.

use std::ffi::c_void;

use windows::{
    Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS},
    Win32::{
        Foundation::UNICODE_STRING,
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{
            Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW},
            SystemInformation::{
                GetLogicalProcessorInformationEx, GetSystemWindowsDirectoryW, GlobalMemoryStatusEx, MEMORYSTATUSEX,
                RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
            },
            Threading::{ALL_PROCESSOR_GROUPS, GetActiveProcessorCount},
        },
    },
    core::{HSTRING, PCWSTR, w},
};

const SYSTEM_PROCESS_INFORMATION_CLASS: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(5);
const STATUS_INFO_LENGTH_MISMATCH: u32 = 0xC000_0004;

/// `SYSTEM_PROCESS_INFORMATION` up to the I/O counters; `windows` only declares it as reserved
/// bytes.
#[repr(C)]
struct ProcessInfo {
    next_entry_offset: u32,
    number_of_threads: u32,
    working_set_private_size: u64,
    hard_fault_count: u32,
    number_of_threads_high_watermark: u32,
    cycle_time: u64,
    create_time: u64,
    user_time: u64,
    kernel_time: u64,
    image_name: UNICODE_STRING,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
    handle_count: u32,
    session_id: u32,
    unique_process_key: usize,
    peak_virtual_size: usize,
    virtual_size: usize,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_page_count: usize,
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
}

pub struct Process {
    pub pid: u32,
    pub parent: u32,
    pub created: u64,
    /// The session it runs in; services have one of their own, 0.
    pub session: u32,
    pub name: String,
    /// Kernel + user time, 100 ns ticks.
    pub cpu_time: u64,
    /// Resident working set, bytes, including shared pages reported for each process.
    pub memory: u64,
    /// Bytes read and written since the process started.
    pub io: u64,
}

/// Every process, PID 0 (idle time) included. `buffer` is reused between calls.
pub fn processes(buffer: &mut Vec<u64>) -> Vec<Process> {
    if buffer.is_empty() {
        buffer.resize(64 * 1024, 0);
    }
    loop {
        let bytes = (buffer.len() * 8) as u32;
        let mut needed = 0;
        let status = unsafe {
            NtQuerySystemInformation(
                SYSTEM_PROCESS_INFORMATION_CLASS,
                buffer.as_mut_ptr().cast::<c_void>(),
                bytes,
                &mut needed,
            )
        };
        if status.0 as u32 == STATUS_INFO_LENGTH_MISMATCH {
            let size = (needed as usize / 8 + 8 * 1024).max(buffer.len() * 2);
            buffer.resize(size, 0);
            continue;
        }
        if status.is_err() {
            return Vec::new();
        }
        break;
    }
    let mut out = Vec::with_capacity(512);
    let base = buffer.as_ptr().cast::<u8>();
    let mut offset = 0;
    loop {
        // Safety: the kernel filled `buffer` with a chain of entries; each offset stays inside it
        // and the image name points into the same buffer.
        let info = unsafe { &*base.add(offset).cast::<ProcessInfo>() };
        let name = &info.image_name;
        let name = if name.Buffer.is_null() {
            String::new()
        } else {
            let units = unsafe { std::slice::from_raw_parts(name.Buffer.0, usize::from(name.Length) / 2) };
            String::from_utf16_lossy(units)
        };
        let pid = info.unique_process_id as u32;
        out.push(Process {
            pid,
            parent: info.inherited_from_unique_process_id as u32,
            created: info.create_time,
            session: info.session_id,
            name: if pid == 0 { "System Idle Process".into() } else { name },
            cpu_time: info.user_time.wrapping_add(info.kernel_time),
            memory: info.working_set_size as u64,
            io: info.read_transfer_count.wrapping_add(info.write_transfer_count),
        });
        if info.next_entry_offset == 0 {
            break;
        }
        offset += info.next_entry_offset as usize;
    }
    out
}

/// Physical memory: used and total, bytes.
pub fn memory() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    match unsafe { GlobalMemoryStatusEx(&mut status) } {
        Ok(()) => (status.ullTotalPhys.saturating_sub(status.ullAvailPhys), status.ullTotalPhys),
        Err(_) => (0, 0),
    }
}

pub fn logical_processors() -> u32 {
    unsafe { GetActiveProcessorCount(ALL_PROCESSOR_GROUPS) }.max(1)
}

pub fn physical_cores() -> u32 {
    let mut len = 0;
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len);
        let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
        let first = buffer.as_mut_ptr().cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
        if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(first), &mut len).is_err() {
            return logical_processors();
        }
        let base = buffer.as_ptr().cast::<u8>();
        let (mut offset, mut cores) = (0usize, 0u32);
        while offset < len as usize {
            let entry = &*base.add(offset).cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>();
            cores += 1;
            offset += entry.Size.max(1) as usize;
        }
        cores
    }
}

/// Nominal processor speed, MHz.
pub fn base_mhz() -> u32 {
    let mut value = 0u32;
    let mut len = 4u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("~MHz"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut len),
        )
    };
    if result.is_ok() { value } else { 0 }
}

/// The Windows folder, lower-cased.
pub fn windows_dir() -> String {
    let mut path = [0u16; 260];
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut path)) } as usize;
    let path = path.get(..len).filter(|p| !p.is_empty()).map(String::from_utf16_lossy);
    path.unwrap_or_else(|| r"C:\Windows".into()).to_lowercase()
}

/// Characters of the longest description taken for a name.
const LONGEST_NAME: usize = 40;

/// What a file states about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label {
    /// The program's name ("Windows Explorer").
    pub description: Option<String>,
    pub company: Option<String>,
}

pub fn label(path: &str) -> Label {
    read_label(path).unwrap_or_default()
}

fn read_label(path: &str) -> Option<Label> {
    let file = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&file, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&file, None, size, data.as_mut_ptr().cast()).ok()?;
        let query = |block: PCWSTR| {
            let mut value: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            VerQueryValueW(data.as_ptr().cast(), block, &mut value, &mut len)
                .as_bool()
                .then_some((value, len))
                .filter(|(v, l)| !v.is_null() && *l > 0)
        };
        let (translation, len) = query(w!(r"\VarFileInfo\Translation"))?;
        if len < 4 {
            return None;
        }
        let language = *translation.cast::<[u16; 2]>();
        let text = |name: &str| {
            let block = HSTRING::from(format!(r"\StringFileInfo\{:04x}{:04x}\{name}", language[0], language[1]));
            let (text, len) = query(PCWSTR(block.as_ptr()))?;
            let units = std::slice::from_raw_parts(text.cast::<u16>(), len as usize);
            let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
            let text = String::from_utf16_lossy(&units[..end]).trim().to_string();
            (!text.is_empty()).then_some(text)
        };
        // Some describe the program in a sentence: that is no name.
        let description = text("FileDescription").filter(|d| d.chars().count() <= LONGEST_NAME);
        Some(Label { description, company: text("CompanyName") })
    }
}
