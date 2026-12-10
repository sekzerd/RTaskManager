//! System sampling layer: wraps `sysinfo` and produces immutable snapshots that
//! the UI renders. One sampler thread refreshes the data and pushes snapshots to
//! the view through a channel.

use std::collections::HashMap;

use sysinfo::{Disks, Networks, ProcessesToUpdate, System, Users};

/// A single process row, already converted to the units the UI displays.
#[derive(Clone, Debug, Default)]
pub struct ProcRow {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub exe: String,
    pub cmd: String,
    pub user: String,
    pub status: String,
    /// Percent of total machine CPU (sysinfo reports percent of one core).
    pub cpu: f32,
    pub mem: u64,
    pub virt: u64,
    pub disk_read: u64,
    pub disk_write: u64,
    pub start_time: u64,
    pub run_secs: u64,
    pub threads: usize,
    /// Owns a visible top-level window (shown under 应用).
    pub has_window: bool,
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

#[derive(Clone, Debug, Default)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

#[derive(Clone, Debug, Default)]
pub struct NetInfo {
    pub name: String,
    pub mac: String,
    pub rx_rate: u64,
    pub tx_rate: u64,
    pub total_rx: u64,
    pub total_tx: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub procs: Vec<ProcRow>,
    pub cpu_total: f32,
    pub cpu_cores: Vec<f32>,
    pub cpu_brand: String,
    pub cpu_freq_mhz: u64,
    pub ncpus: usize,
    pub physical_cores: usize,
    pub mem_used: u64,
    pub mem_total: u64,
    pub mem_available: u64,
    pub swap_used: u64,
    pub swap_total: u64,
    pub disks: Vec<DiskInfo>,
    pub nets: Vec<NetInfo>,
    pub uptime: u64,
    pub host_name: String,
    pub load_avg: f32,
    pub thread_count: usize,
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

pub fn strip_exe_suffix(name: &str) -> String {
    let lower = name.to_lowercase();
    for suffix in [".exe", ".com", ".bat"] {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    name.to_string()
}

pub struct Sampler {
    system: System,
    disks: Disks,
    networks: Networks,
    users: Users,
    user_names: HashMap<String, String>,
    efficiency: HashMap<u32, bool>,
}

impl Sampler {
    pub fn new() -> Self {
        let mut system = System::new_all().expect("sysinfo: cannot query system information");
        system.refresh_all();
        Self {
            system,
            disks: Disks::new_with_refreshed_list().expect("sysinfo: disks"),
            networks: Networks::new_with_refreshed_list().expect("sysinfo: networks"),
            users: Users::new_with_refreshed_list().expect("sysinfo: users"),
            user_names: HashMap::new(),
            efficiency: HashMap::new(),
        }
    }

    pub fn sample(&mut self) -> Snapshot {
        self.system.refresh_processes(ProcessesToUpdate::All, true);
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.disks.refresh(true);
        self.networks.refresh(true);

        let ncpus = self.system.cpus().len().max(1) as f32;
        let windows = crate::win::window_owners();
        let threads = crate::win::thread_counts();
        let private_ws = crate::win::private_working_sets();
        let mut procs = Vec::with_capacity(self.system.processes().len());

        for (pid, process) in self.system.processes() {
            let user = if let Some(uid) = process.user_id() {
                let key = format!("{uid:?}");
                if let Some(name) = self.user_names.get(&key) {
                    name.clone()
                } else {
                    let name = self
                        .users
                        .get_user_by_id(uid)
                        .map(|u| u.name().to_string())
                        .unwrap_or_default();
                    self.user_names.insert(key, name.clone());
                    name
                }
            } else {
                String::new()
            };

            let exe = process
                .exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let cmd = process
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let disk = process.disk_usage();

            procs.push(ProcRow {
                pid: pid.as_u32(),
                parent: process.parent().map(|p| p.as_u32()),
                name: process.name().to_string_lossy().to_string(),
                exe: exe.clone(),
                cmd: if cmd.is_empty() { exe } else { cmd },
                user,
                status: status_label(process.status()),
                cpu: (process.cpu_usage() / ncpus).clamp(0.0, 100.0),
                mem: private_ws
                    .get(&pid.as_u32())
                    .copied()
                    .filter(|v| *v > 0)
                    .unwrap_or_else(|| process.memory()),
                virt: process.virtual_memory(),
                disk_read: disk.read_bytes,
                disk_write: disk.written_bytes,
                start_time: process.start_time(),
                run_secs: process.run_time(),
                threads: threads.get(&pid.as_u32()).copied().unwrap_or(0),
                has_window: windows.contains(&pid.as_u32())
                    && !crate::win::is_host_process(&process.name().to_string_lossy()),
                efficiency: *self
                    .efficiency
                    .entry(pid.as_u32())
                    .or_insert_with(|| crate::win::efficiency_mode(pid.as_u32())),
            });
        }
        procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));

        let cpu_cores = self.system.cpus().iter().map(|c| c.usage()).collect();
        let cpu_brand = self
            .system
            .cpus()
            .first()
            .map(|c| c.brand().trim().to_string())
            .unwrap_or_default();
        let cpu_freq_mhz = {
            let freqs: Vec<u64> = self.system.cpus().iter().map(|c| c.frequency()).collect();
            if freqs.is_empty() {
                0
            } else {
                freqs.iter().sum::<u64>() / freqs.len() as u64
            }
        };

        let disks = self
            .disks
            .iter()
            .map(|d| DiskInfo {
                name: {
                    let n = d.name().to_string_lossy().to_string();
                    if n.is_empty() {
                        d.mount_point().display().to_string()
                    } else {
                        n
                    }
                },
                mount: d.mount_point().display().to_string(),
                total: d.total_space(),
                available: d.available_space(),
            })
            .collect();

        let nets = self
            .networks
            .iter()
            .map(|(name, data)| NetInfo {
                name: name.to_string_lossy().to_string(),
                mac: data.mac_address().to_string(),
                rx_rate: data.received(),
                tx_rate: data.transmitted(),
                total_rx: data.total_received(),
                total_tx: data.total_transmitted(),
            })
            .collect();

        let thread_count = procs.iter().map(|p| p.threads).sum();

        Snapshot {
            procs,
            cpu_total: self.system.global_cpu_usage(),
            cpu_cores,
            cpu_brand,
            cpu_freq_mhz,
            ncpus: ncpus as usize,
            physical_cores: System::physical_core_count().unwrap_or(0),
            mem_used: self.system.used_memory(),
            mem_total: self.system.total_memory(),
            mem_available: self.system.available_memory(),
            swap_used: self.system.used_swap(),
            swap_total: self.system.total_swap(),
            disks,
            nets,
            uptime: System::uptime().unwrap_or(0),
            host_name: System::host_name().unwrap_or_default(),
            load_avg: System::load_average().map(|l| l.one as f32).unwrap_or(0.0),
            thread_count,
        }
    }
}

fn status_label(status: sysinfo::ProcessStatus) -> String {
    use sysinfo::ProcessStatus as S;
    match status {
        S::Run => "正在运行",
        S::Sleep => "睡眠",
        S::Idle => "空闲",
        S::Stop => "已暂停",
        S::Zombie => "僵尸",
        S::Tracing => "被调试",
        S::Dead => "已终止",
        S::Wakekill => "唤醒中",
        S::Waking => "唤醒中",
        S::Parked => "已停驻",
        S::LockBlocked => "锁定中",
        _ => "未知",
    }
    .to_string()
}

/// Kill a process by pid, returning a human readable error on failure.
pub fn kill_process(pid: u32) -> Result<(), String> {
    crate::win::terminate_process(pid)
}
