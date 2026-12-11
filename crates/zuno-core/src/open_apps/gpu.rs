//! GPU use from the PDH "GPU Engine" counters (3D engines only), per process and for the busiest
//! adapter, with that adapter's name (DXGI) and dedicated memory in use.

use std::collections::HashMap;

use windows::{
    Win32::{
        Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1},
        System::Performance::{
            PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY,
            PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
        },
    },
    core::{PCWSTR, w},
};

const PDH_MORE_DATA: u32 = 0x8000_07D2;

struct Adapter {
    /// `luid_0x…_0x…`, as the counter instances name it.
    luid: String,
    name: String,
    dedicated: usize,
}

#[derive(Default)]
pub struct Reading {
    /// Percent per PID, its busiest 3D engine.
    pub processes: HashMap<u32, f32>,
    pub total: f32,
    pub name: Option<String>,
    /// Dedicated memory in use on that adapter, bytes.
    pub memory: Option<u64>,
}

pub struct Gpu {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: Option<PDH_HCOUNTER>,
    adapters: Vec<Adapter>,
    buffer: Vec<u64>,
}

impl Gpu {
    /// `None` when the system has no GPU counters (old drivers, some virtual machines).
    pub fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path: PCWSTR| {
            let mut counter = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, path, 0, &mut counter) } == 0).then_some(counter)
        };
        let Some(engines) = add(w!(r"\GPU Engine(*engtype_3D)\Utilization Percentage")) else {
            unsafe { PdhCloseQuery(query) };
            return None;
        };
        let memory = add(w!(r"\GPU Adapter Memory(*)\Dedicated Usage"));
        // Rates need a previous collection.
        unsafe { PdhCollectQueryData(query) };
        Some(Self { query, engines, memory, adapters: adapters(), buffer: Vec::new() })
    }

    pub fn read(&mut self) -> Option<Reading> {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return None;
        }
        let mut engines: HashMap<(String, u32), f32> = HashMap::new();
        let mut per_engine: HashMap<(u32, String, u32), f32> = HashMap::new();
        let ok = array(self.engines, PDH_FMT_DOUBLE, &mut self.buffer, |instance, item| {
            let value = unsafe { item.FmtValue.Anonymous.doubleValue } as f32;
            if let Some((pid, luid, engine)) = parse_engine(instance) {
                *engines.entry((luid.to_string(), engine)).or_default() += value;
                *per_engine.entry((pid, luid.to_string(), engine)).or_default() += value;
            }
        });
        if !ok {
            return None;
        }
        let mut processes: HashMap<u32, f32> = HashMap::new();
        for ((pid, _, _), value) in per_engine {
            let slot = processes.entry(pid).or_default();
            *slot = slot.max(value.min(100.0));
        }
        let busiest = engines.iter().max_by(|a, b| a.1.total_cmp(b.1));
        let total = busiest.map_or(0.0, |(_, v)| v.min(100.0));
        // Idle machines keep the adapter with the most memory of its own.
        let adapter = busiest
            .filter(|(_, v)| **v >= 1.0)
            .and_then(|((luid, _), _)| self.adapters.iter().find(|a| a.luid.eq_ignore_ascii_case(luid)))
            .or_else(|| self.adapters.iter().max_by_key(|a| a.dedicated));
        let mut memory = None;
        if let (Some(counter), Some(adapter)) = (self.memory, adapter) {
            array(counter, PDH_FMT_LARGE, &mut self.buffer, |instance, item| {
                if instance.to_ascii_lowercase().starts_with(&adapter.luid) {
                    let bytes = unsafe { item.FmtValue.Anonymous.largeValue }.max(0) as u64;
                    memory = Some(memory.unwrap_or(0) + bytes);
                }
            });
        }
        Some(Reading { processes, total, name: adapter.map(|a| a.name.clone()), memory })
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// Calls `each` for every instance of a wildcard counter.
fn array(
    counter: PDH_HCOUNTER,
    format: PDH_FMT,
    buffer: &mut Vec<u64>,
    mut each: impl FnMut(&str, &PDH_FMT_COUNTERVALUE_ITEM_W),
) -> bool {
    // Instances come and go between the sizing call and the read, so retry a few times.
    for _ in 0..3 {
        let mut size = (buffer.len() * 8) as u32;
        let mut count = 0;
        let items = (!buffer.is_empty()).then(|| buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>());
        let status = unsafe { PdhGetFormattedCounterArrayW(counter, format, &mut size, &mut count, items) };
        if status == PDH_MORE_DATA {
            buffer.resize((size as usize).div_ceil(8) + 512, 0);
            continue;
        }
        if status != 0 {
            return false;
        }
        let Some(items) = items else { return count == 0 };
        // Safety: PDH wrote `count` items followed by the strings they point at into `buffer`.
        let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
        let mut name = String::new();
        for item in items {
            if item.FmtValue.CStatus > 1 {
                continue;
            }
            name.clear();
            let units = unsafe { item.szName.as_wide() };
            name.extend(char::decode_utf16(units.iter().copied()).map(|c| c.unwrap_or('?')));
            each(&name, item);
        }
        return true;
    }
    false
}

/// `pid_1234_luid_0x00000000_0x0000d1f1_phys_0_eng_0_engtype_3D` → (1234, adapter, 0).
fn parse_engine(instance: &str) -> Option<(u32, &str, u32)> {
    let rest = instance.strip_prefix("pid_")?;
    let (pid, rest) = rest.split_once('_')?;
    let (luid, rest) = rest.split_once("_phys_")?;
    let (_, rest) = rest.split_once("_eng_")?;
    let (engine, _) = rest.split_once('_')?;
    Some((pid.parse().ok()?, luid, engine.parse().ok()?))
}

fn adapters() -> Vec<Adapter> {
    let mut out = Vec::new();
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return out };
        let mut index = 0;
        while let Ok(adapter) = factory.EnumAdapters1(index) {
            index += 1;
            let Ok(desc) = adapter.GetDesc1() else { continue };
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            out.push(Adapter {
                // PDH writes the LUID in upper-case hex after a lower-case prefix.
                luid: format!("luid_0x{:08X}_0x{:08X}", desc.AdapterLuid.HighPart, desc.AdapterLuid.LowPart),
                name: short_name(&String::from_utf16_lossy(&desc.Description[..end])),
                dedicated: desc.DedicatedVideoMemory,
            });
        }
    }
    for adapter in &mut out {
        adapter.luid.make_ascii_lowercase();
    }
    out
}

/// "NVIDIA GeForce RTX 4070" → "RTX 4070": the widget has room for the model only.
fn short_name(name: &str) -> String {
    let mut short = name.replace("(R)", "").replace("(TM)", "").replace(['\u{ae}', '\u{2122}'], "");
    // Some AMD drivers spell the trademark sign as a bare "T".
    short = short.replace("RadeonT ", "Radeon ");
    for word in ["NVIDIA ", "GeForce ", "AMD ", "Intel ", " Graphics", " Laptop GPU"] {
        short = short.replace(word, "");
    }
    let short = short.trim();
    if short.is_empty() { name.to_string() } else { short.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_instances_parse() {
        let name = "pid_1234_luid_0x00000000_0x0000d1f1_phys_0_eng_3_engtype_3D";
        assert_eq!(parse_engine(name), Some((1234, "luid_0x00000000_0x0000d1f1", 3)));
        assert_eq!(parse_engine("luid_0x0_phys_0"), None);
        assert_eq!(short_name("NVIDIA GeForce RTX 4070"), "RTX 4070");
        assert_eq!(short_name("Intel(R) UHD Graphics"), "UHD");
    }
}
