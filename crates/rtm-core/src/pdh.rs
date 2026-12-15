//! PDH performance counters for the data the plain Win32 process APIs do not
//! expose: per-process GPU utilisation, GPU memory, physical-disk activity and
//! kernel memory pools.

#![allow(unsafe_op_in_unsafe_fn)]

use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct PdhSample {
    /// GPU engine utilisation per process id, in percent, summed across engines.
    pub gpu_by_pid: HashMap<u32, f32>,
    /// Machine-wide GPU utilisation in percent.
    pub gpu_util: f32,
    pub gpu_3d: f32,
    pub gpu_copy: f32,
    pub gpu_video_encode: f32,
    pub gpu_video_decode: f32,
    pub gpu_dedicated_used: u64,
    pub gpu_shared_used: u64,
    pub disk_active: f32,
    pub disk_latency_ms: f32,
    pub pool_paged: u64,
    pub pool_nonpaged: u64,
    pub cache_bytes: u64,
    pub commit: u64,
    pub commit_limit: u64,
}

/// A single PDH query holding every counter the app samples. One query and one
/// collection per tick keeps the cost flat instead of opening a query per
/// counter.
pub struct PerfCounters {
    query: windows::Win32::System::Performance::PDH_HQUERY,
    gpu_engine: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    gpu_dedicated: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    gpu_shared: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    disk_time: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    disk_latency: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    pool_paged: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    pool_nonpaged: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    cache_bytes: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    commit: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    commit_limit: Option<windows::Win32::System::Performance::PDH_HCOUNTER>,
    primed: bool,
}

impl PerfCounters {
    pub fn new() -> Option<Self> {
        use windows::Win32::System::Performance::*;
        use windows::core::PCWSTR;

        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let add = |path: &str| -> Option<PDH_HCOUNTER> {
                let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
                let mut counter = PDH_HCOUNTER::default();
                let status = PdhAddEnglishCounterW(query, PCWSTR(wide.as_ptr()), 0, &mut counter);
                (status == 0).then_some(counter)
            };

            let gpu_engine = add(r"\GPU Engine(*)\Utilization Percentage");
            let gpu_dedicated = add(r"\GPU Adapter Memory(*)\Dedicated Usage");
            let gpu_shared = add(r"\GPU Adapter Memory(*)\Shared Usage");
            let disk_time = add(r"\PhysicalDisk(_Total)\% Disk Time");
            let disk_latency = add(r"\PhysicalDisk(_Total)\Avg. Disk sec/Transfer");
            let pool_paged = add(r"\Memory\Pool Paged Bytes");
            let pool_nonpaged = add(r"\Memory\Pool Nonpaged Bytes");
            let cache_bytes = add(r"\Memory\Cache Bytes");
            let commit = add(r"\Memory\Committed Bytes");
            let commit_limit = add(r"\Memory\Commit Limit");

            // Prime the rate-based counters; the first collection only records a
            // baseline and would read as zero otherwise.
            let _ = PdhCollectQueryData(query);

            Some(Self {
                query,
                gpu_engine,
                gpu_dedicated,
                gpu_shared,
                disk_time,
                disk_latency,
                pool_paged,
                pool_nonpaged,
                cache_bytes,
                commit,
                commit_limit,
                primed: false,
            })
        }
    }

    pub fn sample(&mut self) -> PdhSample {
        use windows::Win32::System::Performance::PdhCollectQueryData;

        let mut out = PdhSample::default();
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return out;
            }
        }
        if !self.primed {
            self.primed = true;
            return out;
        }

        let mut total_gpu = 0.0f32;
        let mut engines = [0.0f32; 4];
        if let Some(counter) = self.gpu_engine {
            for (name, value) in read_array(counter) {
                let Some(pid) = instance_pid(&name) else {
                    continue;
                };
                let value = value.clamp(0.0, 100.0) as f32;
                *out.gpu_by_pid.entry(pid).or_insert(0.0) += value;
                total_gpu += value;
                if let Some(kind) = engine_kind(&name) {
                    engines[kind] += value;
                }
            }
        }
        out.gpu_util = total_gpu.clamp(0.0, 100.0);
        out.gpu_3d = engines[0].clamp(0.0, 100.0);
        out.gpu_copy = engines[1].clamp(0.0, 100.0);
        out.gpu_video_encode = engines[2].clamp(0.0, 100.0);
        out.gpu_video_decode = engines[3].clamp(0.0, 100.0);

        out.gpu_dedicated_used = self
            .gpu_dedicated
            .map(read_array)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, v)| v)
            .fold(0.0f64, f64::max) as u64;
        out.gpu_shared_used = self
            .gpu_shared
            .map(read_array)
            .unwrap_or_default()
            .into_iter()
            .map(|(_, v)| v)
            .fold(0.0f64, f64::max) as u64;
        out.disk_active = read_scalar(self.disk_time).clamp(0.0, 100.0) as f32;
        out.disk_latency_ms = (read_scalar(self.disk_latency) * 1000.0).max(0.0) as f32;
        out.pool_paged = read_scalar(self.pool_paged) as u64;
        out.pool_nonpaged = read_scalar(self.pool_nonpaged) as u64;
        out.cache_bytes = read_scalar(self.cache_bytes) as u64;
        out.commit = read_scalar(self.commit) as u64;
        out.commit_limit = read_scalar(self.commit_limit) as u64;
        out
    }
}

impl Drop for PerfCounters {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::System::Performance::PdhCloseQuery(self.query);
        }
    }
}

fn read_array(counter: windows::Win32::System::Performance::PDH_HCOUNTER) -> Vec<(String, f64)> {
    use windows::Win32::System::Performance::*;

    let mut size = 0u32;
    let mut count = 0u32;
    unsafe {
        let status =
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
        if status != PDH_MORE_DATA && status != 0 {
            return Vec::new();
        }
        if size == 0 || count == 0 {
            return Vec::new();
        }
        // `Vec<u8>` is not guaranteed to be aligned for the item struct.
        let words = (size as usize).div_ceil(8);
        let mut buffer = vec![0u64; words];
        let status = PdhGetFormattedCounterArrayW(
            counter,
            PDH_FMT_DOUBLE,
            &mut size,
            &mut count,
            Some(buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W),
        );
        if status != 0 {
            return Vec::new();
        }
        let items = std::slice::from_raw_parts(
            buffer.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W,
            count as usize,
        );
        items
            .iter()
            .filter(|item| item.FmtValue.CStatus == 0)
            .map(|item| {
                let name = if item.szName.is_null() {
                    String::new()
                } else {
                    item.szName.to_string().unwrap_or_default()
                };
                (name, item.FmtValue.Anonymous.doubleValue)
            })
            .collect()
    }
}

fn read_scalar(counter: Option<windows::Win32::System::Performance::PDH_HCOUNTER>) -> f64 {
    use windows::Win32::System::Performance::*;
    let Some(counter) = counter else {
        return 0.0;
    };
    let mut value = PDH_FMT_COUNTERVALUE::default();
    unsafe {
        if PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE, None, &mut value) != 0
            || value.CStatus != 0
        {
            return 0.0;
        }
        value.Anonymous.doubleValue
    }
}

/// `pid_1234_luid_..._engtype_3D` -> 1234.
fn instance_pid(instance: &str) -> Option<u32> {
    instance
        .strip_prefix("pid_")?
        .split('_')
        .next()?
        .parse()
        .ok()
}

/// Which of the four charted GPU engines a `\GPU Engine` instance belongs to,
/// from its `engtype_*` suffix (`3d`, `copy`, `videoencode`, `videodecode`).
fn engine_kind(instance: &str) -> Option<usize> {
    let kind = instance.rsplit("_engtype_").next()?;
    match kind.to_ascii_lowercase().as_str() {
        "3d" => Some(0),
        "copy" => Some(1),
        "videoencode" => Some(2),
        "videodecode" => Some(3),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_kind_reads_the_engtype_suffix() {
        let base = "pid_42_luid_0x0_0x1_phys_0_eng_2_engtype_";
        assert_eq!(engine_kind(&format!("{base}3d")), Some(0));
        assert_eq!(engine_kind(&format!("{base}Copy")), Some(1));
        assert_eq!(engine_kind(&format!("{base}videoencode")), Some(2));
        assert_eq!(engine_kind(&format!("{base}videoDecode")), Some(3));
        assert_eq!(engine_kind(&format!("{base}security")), None);
    }
}
