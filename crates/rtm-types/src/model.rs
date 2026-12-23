//! Plain data shared by the UI process and the monitoring agent.
//!
//! Everything here is `serde`-roundtrippable, so the wire protocol and the UI
//! state are the same types: a snapshot produced by the agent can be rendered
//! without a translation layer, and there is exactly one definition of each
//! row to keep in sync.

use serde::{Deserialize, Serialize};

/// One process row, already converted to the units the UI displays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProcRow {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub exe: String,
    pub cmd: String,
    pub user: String,
    /// English source key (`Running`, `Sleeping`, ...); translated by the UI.
    pub status: String,
    /// Percent of total machine CPU.
    pub cpu: f32,
    pub mem: u64,
    pub virt: u64,
    pub disk_read: u64,
    pub disk_write: u64,
    /// Bytes per second received / sent, from the ETW session; 0 when the
    /// app does not run elevated (the session needs it).
    pub net_rx: u64,
    pub net_tx: u64,
    pub start_time: u64,
    pub run_secs: u64,
    pub threads: usize,
    pub handles: u32,
    /// GPU engine utilisation, percent, summed across engines.
    pub gpu: f32,
    /// Owns a visible top-level window (shown under "Apps").
    pub has_window: bool,
    /// Owns a window pinned above the others, so the menu can offer the
    /// opposite of what it currently is.
    pub topmost: bool,
    /// Runs in Windows efficiency mode (EcoQoS).
    pub efficiency: bool,
}

impl ProcRow {
    pub fn disk_total(&self) -> u64 {
        self.disk_read + self.disk_write
    }

    /// Key used to group processes that belong to the same application.
    pub fn app_key(&self) -> String {
        if self.exe.is_empty() {
            format!("name:{}", self.name)
        } else {
            self.exe.to_lowercase()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NetInfo {
    pub name: String,
    pub mac: String,
    pub rx_rate: u64,
    pub tx_rate: u64,
    pub total_rx: u64,
    pub total_tx: u64,
}

/// One complete system sample. Built by the agent, rendered by the UI.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub procs: Vec<ProcRow>,
    pub cpu_total: f32,
    pub cpu_brand: String,
    pub cpu_freq_mhz: u64,
    pub ncpus: usize,
    /// Utilisation of every logical processor, in the order Windows numbers
    /// them: the Performance page's per-core view.
    pub cores: Vec<f32>,
    pub physical_cores: usize,
    pub mem_used: u64,
    pub mem_total: u64,
    pub mem_available: u64,
    pub disks: Vec<DiskInfo>,
    pub nets: Vec<NetInfo>,
    pub uptime: u64,
    pub host_name: String,
    pub thread_count: usize,
    pub gpu_util: f32,
    pub gpu_dedicated_used: u64,
    pub gpu_shared_used: u64,
    pub gpu_name: String,
    pub gpu_driver: String,
    pub gpu_memory: u64,
    /// GPU core temperature in Celsius; 0 when the adapter reports none.
    pub gpu_temperature: f32,
    /// Per-engine utilisation, percent: 3D, Copy, Video Encode, Video Decode.
    pub gpu_3d: f32,
    pub gpu_copy: f32,
    pub gpu_video_encode: f32,
    pub gpu_video_decode: f32,
    pub disk_active: f32,
    pub disk_latency_ms: f32,
    pub pool_paged: u64,
    pub pool_nonpaged: u64,
    pub cache_bytes: u64,
    pub commit: u64,
    pub commit_limit: u64,
    pub handles_total: u64,
}

impl Snapshot {
    pub fn mem_percent(&self) -> f32 {
        if self.mem_total == 0 {
            0.0
        } else {
            self.mem_used as f32 / self.mem_total as f32 * 100.0
        }
    }

    pub fn disk_percent(&self) -> f32 {
        let total: u64 = self.disks.iter().map(|d| d.total).sum();
        let free: u64 = self.disks.iter().map(|d| d.available).sum();
        if total == 0 {
            0.0
        } else {
            (total - free) as f32 / total as f32 * 100.0
        }
    }

    pub fn net_rx_rate(&self) -> u64 {
        self.nets.iter().map(|n| n.rx_rate).sum()
    }

    pub fn net_tx_rate(&self) -> u64 {
        self.nets.iter().map(|n| n.tx_rate).sum()
    }

    pub fn disk_read_rate(&self) -> u64 {
        self.procs.iter().map(|p| p.disk_read).sum()
    }

    pub fn disk_write_rate(&self) -> u64 {
        self.procs.iter().map(|p| p.disk_write).sum()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GpuAdapter {
    pub name: String,
    pub driver: String,
    pub memory: u64,
}

/// TCP or UDP endpoint owned by a local process.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ConnInfo {
    pub protocol: String,
    pub local: String,
    pub remote: String,
    pub state: String,
    pub pid: u32,
    /// Filled in by the UI from the process list, not by the agent.
    pub process: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ServiceItem {
    pub name: String,
    pub display: String,
    pub description: String,
    pub group: String,
    pub status: String,
    pub start_type: String,
    pub pid: u32,
    pub running: bool,
}

/// A service this app removed, kept out of the system as a registry export so
/// the recycle bin can put it back exactly as it was configured.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeletedService {
    /// The service's own name, the one the SCM knows it by.
    pub name: String,
    /// Its display name, for the list.
    pub display: String,
    /// Unix seconds when it was deleted.
    pub deleted_at: u64,
    /// The `.reg` export of its configuration key.
    pub backup: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
/// The CPU's hardware shape: physical cores, split into performance and
/// efficiency classes on a hybrid part, and the caches behind them.
pub struct CpuTopology {
    /// Physical cores (not logical processors).
    pub physical_cores: usize,
    /// Cores in the highest-performance class; all of them on a non-hybrid CPU.
    pub performance_cores: usize,
    /// Cores slower but cheaper than the performance ones; 0 when not hybrid.
    pub efficiency_cores: usize,
    /// Logical processors across every core.
    pub logical: usize,
    /// True when the cores fall into more than one efficiency class.
    pub hybrid: bool,
    /// Total size of the level's data and unified caches, and how many there are.
    pub l1_bytes: u64,
    pub l1_caches: usize,
    pub l2_bytes: u64,
    pub l2_caches: usize,
    pub l3_bytes: u64,
    pub l3_caches: usize,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub publisher: String,
    pub location: String,
    pub enabled: bool,
    /// Boot impact band (`Low`, `Medium`, `High`, `Very high`), empty when the
    /// log it comes from is unreadable (no elevation).
    pub impact: String,
    /// Where the value lives, so toggling hits the same hive.
    pub hive_user: bool,
    pub approved_key: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: u32,
    pub user: String,
    pub client: String,
    /// English source key for the connection state.
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppEntry {
    pub name: String,
    pub cpu_seconds: f64,
    pub network_bytes: u64,
    pub metered_bytes: u64,
    pub tile_updates: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum HistoryRange {
    Day,
    Week,
    Month,
}

impl HistoryRange {
    pub fn label_key(self) -> &'static str {
        match self {
            HistoryRange::Day => "Last 24 hours",
            HistoryRange::Week => "Last 7 days",
            HistoryRange::Month => "Last 30 days",
        }
    }

    pub fn days(self) -> i64 {
        match self {
            HistoryRange::Day => 1,
            HistoryRange::Week => 7,
            HistoryRange::Month => 30,
        }
    }
}

/// Drop a known executable extension, keeping the original capitalisation.
pub fn strip_exe_suffix(name: &str) -> String {
    let lower = name.to_lowercase();
    for suffix in [".exe", ".com", ".bat"] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_round_trips_through_json() {
        let snapshot = Snapshot {
            cpu_total: 12.5,
            procs: vec![ProcRow {
                pid: 42,
                name: "explorer.exe".into(),
                exe: r"C:\Windows\explorer.exe".into(),
                topmost: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = serde_json::to_string(&snapshot).unwrap();
        let back: Snapshot = serde_json::from_str(&text).unwrap();
        assert_eq!(back.procs.len(), 1);
        assert_eq!(back.procs[0].pid, 42);
        assert!(back.procs[0].topmost);
        assert_eq!(back.cpu_total, 12.5);
    }

    #[test]
    fn grouping_key_prefers_the_executable() {
        let mut row = ProcRow::default();
        row.name = "notepad.exe".into();
        assert_eq!(row.app_key(), "name:notepad.exe");
        row.exe = r"C:\Windows\notepad.exe".into();
        assert_eq!(row.app_key(), r"c:\windows\notepad.exe");
    }

    #[test]
    fn exe_suffix_is_dropped_case_insensitively() {
        assert_eq!(strip_exe_suffix("Explorer.EXE"), "Explorer");
        assert_eq!(strip_exe_suffix("setup"), "setup");
    }
}

/// The machine's hardware as Windows' own inventory describes it: what the
/// Performance page shows beside the live counters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hardware {
    /// Installed memory modules, one per stick.
    pub memory: Vec<MemoryModule>,
    /// Memory slots on the board, free and used.
    pub memory_slots: usize,
    /// `DDR5`, `DDR4`, … as SMBIOS names the modules.
    pub memory_type: String,
    /// The modules' rated speed in MT/s.
    pub memory_speed: u32,
    /// Physical drive models.
    pub physical_disks: Vec<String>,
    /// Mounted volumes with their file system and free space.
    pub volumes: Vec<Volume>,
    /// Network adapters with an address.
    pub adapters: Vec<Adapter>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemoryModule {
    pub locator: String,
    pub manufacturer: String,
    pub capacity: u64,
    pub speed: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub mount: String,
    pub label: String,
    pub file_system: String,
    pub total: u64,
    pub free: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Adapter {
    pub name: String,
    pub mac: String,
    pub ips: Vec<String>,
    pub dhcp: bool,
    pub gateway: String,
}
