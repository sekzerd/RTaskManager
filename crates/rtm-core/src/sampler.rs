//! System sampling: wraps `sysinfo`, PDH and a few Win32 queries into one
//! immutable `Snapshot` per tick. The agent owns a single long-lived `Sampler`,
//! because CPU percentages are deltas between two samples.

use std::collections::HashMap;

use rtm_types::{DiskInfo, GpuAdapter, NetInfo, ProcRow, Snapshot};
use sysinfo::{Disks, Networks, ProcessesToUpdate, System, Users};

pub struct Sampler {
    system: System,
    disks: Disks,
    networks: Networks,
    users: Users,
    user_names: HashMap<String, String>,
    pdh: Option<crate::pdh::PerfCounters>,
    gpu: GpuAdapter,
    /// Cumulative ETW byte counts from the last tick, for the per-second
    /// difference, and when they were read.
    net_totals: HashMap<u32, (u64, u64)>,
    net_at: Option<std::time::Instant>,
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
            pdh: crate::pdh::PerfCounters::new(),
            gpu: crate::win::gpu_adapters()
                .into_iter()
                .next()
                .unwrap_or_default(),
            net_totals: HashMap::new(),
            net_at: None,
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
        let extras = crate::win::process_extras();
        let pdh = self
            .pdh
            .as_mut()
            .map(|counters| counters.sample())
            .unwrap_or_default();
        // Per-process network: only while the ETW session runs (elevated).
        let net_totals = crate::etw::totals_snapshot();
        let now = std::time::Instant::now();
        let elapsed = self
            .net_at
            .map(|at| now.duration_since(at).as_secs_f64())
            .filter(|secs| *secs > 0.05)
            .unwrap_or(1.0);
        let net_rate = |pid: u32| -> (u64, u64) {
            let Some((rx, tx)) = net_totals.get(&pid) else {
                return (0, 0);
            };
            let (last_rx, last_tx) = self.net_totals.get(&pid).copied().unwrap_or((0, 0));
            let rx = rx.saturating_sub(last_rx) as f64 / elapsed;
            let tx = tx.saturating_sub(last_tx) as f64 / elapsed;
            (rx as u64, tx as u64)
        };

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
                mem: extras
                    .get(&pid.as_u32())
                    .map(|e| e.private_ws)
                    .filter(|v| *v > 0)
                    .unwrap_or_else(|| process.memory()),
                virt: process.virtual_memory(),
                disk_read: disk.read_bytes,
                disk_write: disk.written_bytes,
                net_rx: net_rate(pid.as_u32()).0,
                net_tx: net_rate(pid.as_u32()).1,
                start_time: process.start_time(),
                run_secs: process.run_time(),
                threads: threads.get(&pid.as_u32()).copied().unwrap_or(0),
                handles: extras.get(&pid.as_u32()).map(|e| e.handles).unwrap_or(0),
                gpu: pdh.gpu_by_pid.get(&pid.as_u32()).copied().unwrap_or(0.0),
                has_window: windows.contains_key(&pid.as_u32())
                    && !crate::win::is_host_process(&process.name().to_string_lossy()),
                topmost: windows.get(&pid.as_u32()).copied().unwrap_or(false),
                // Read fresh every sample: a cached value would hide the
                // context menu's efficiency-mode toggle for minutes.
                efficiency: crate::win::efficiency_mode(pid.as_u32()),
            });
        }
        self.net_totals = net_totals;
        self.net_at = Some(now);
        procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));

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
        let handles_total = procs.iter().map(|p| p.handles as u64).sum();

        Snapshot {
            procs,
            cpu_total: self.system.global_cpu_usage(),
            cpu_brand,
            cpu_freq_mhz,
            ncpus: ncpus as usize,
            cores: self
                .system
                .cpus()
                .iter()
                .map(|cpu| cpu.usage().clamp(0.0, 100.0))
                .collect(),
            physical_cores: System::physical_core_count().unwrap_or(0),
            mem_used: self.system.used_memory(),
            mem_total: self.system.total_memory(),
            mem_available: self.system.available_memory(),
            disks,
            nets,
            uptime: System::uptime().unwrap_or(0),
            host_name: System::host_name().unwrap_or_default(),
            thread_count,
            gpu_util: pdh.gpu_util,
            gpu_dedicated_used: pdh.gpu_dedicated_used,
            gpu_shared_used: pdh.gpu_shared_used,
            gpu_name: self.gpu.name.clone(),
            gpu_driver: self.gpu.driver.clone(),
            gpu_memory: self.gpu.memory,
            gpu_temperature: crate::win::gpu_temperature().unwrap_or(0.0),
            gpu_3d: pdh.gpu_3d,
            gpu_copy: pdh.gpu_copy,
            gpu_video_encode: pdh.gpu_video_encode,
            gpu_video_decode: pdh.gpu_video_decode,
            disk_active: pdh.disk_active,
            disk_latency_ms: pdh.disk_latency_ms,
            pool_paged: pdh.pool_paged,
            pool_nonpaged: pdh.pool_nonpaged,
            cache_bytes: pdh.cache_bytes,
            commit: pdh.commit,
            commit_limit: pdh.commit_limit,
            handles_total,
        }
    }
}

fn status_label(status: sysinfo::ProcessStatus) -> String {
    use sysinfo::ProcessStatus as S;
    // English source keys; the table and detail view translate them.
    match status {
        S::Run => "Running",
        S::Sleep => "Sleeping",
        S::Idle => "Idle",
        S::Stop => "Paused",
        S::Zombie => "Zombie",
        S::Tracing => "Debugging",
        S::Dead => "Dead",
        S::Wakekill => "Waking",
        S::Waking => "Waking",
        S::Parked => "Parked",
        S::LockBlocked => "Lock blocked",
        _ => "Unknown",
    }
    .to_string()
}
