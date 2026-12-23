//! Everything that touches the system: one sampler thread produces a
//! `Snapshot` every sampling interval, slow lists (services, startup,
//! sessions, connections, SRUM history) refresh on their own thread, and
//! every context-menu action runs here because only a native process can
//! end one.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use rtm_types::{
    ConnInfo, CpuTopology, DeletedService, Failure, Hardware, HistoryRange, Result as RtmResult,
    ServiceItem, SessionInfo, Snapshot, StartupItem,
};

#[cfg(windows)]
use rtm_core as sys;

/// Everything the sampler threads write and the UI reads.
pub struct Shared {
    snapshot: Mutex<Snapshot>,
    services: Mutex<Vec<ServiceItem>>,
    startup: Mutex<Vec<StartupItem>>,
    connections: Mutex<Vec<ConnInfo>>,
    sessions: Mutex<Vec<SessionInfo>>,
    hardware: Mutex<Hardware>,
    history: Mutex<Vec<rtm_types::AppEntry>>,
    history_range: Mutex<HistoryRange>,
    history_request: AtomicBool,
    /// Set when an action changed a list (a service was deleted or restored),
    /// so the lists thread refreshes now instead of at its next tick.
    lists_request: AtomicBool,
    interval_ms: AtomicU64,
    snapshot_gen: AtomicU64,
    services_gen: AtomicU64,
    startup_gen: AtomicU64,
    connections_gen: AtomicU64,
    sessions_gen: AtomicU64,
    hardware_gen: AtomicU64,
    history_gen: AtomicU64,
}

impl Shared {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            snapshot: Mutex::new(Snapshot::default()),
            services: Mutex::new(Vec::new()),
            startup: Mutex::new(Vec::new()),
            connections: Mutex::new(Vec::new()),
            sessions: Mutex::new(Vec::new()),
            hardware: Mutex::new(Hardware::default()),
            history: Mutex::new(Vec::new()),
            history_range: Mutex::new(HistoryRange::Day),
            history_request: AtomicBool::new(true),
            lists_request: AtomicBool::new(false),
            interval_ms: AtomicU64::new(1000),
            snapshot_gen: AtomicU64::new(0),
            services_gen: AtomicU64::new(0),
            startup_gen: AtomicU64::new(0),
            connections_gen: AtomicU64::new(0),
            sessions_gen: AtomicU64::new(0),
            hardware_gen: AtomicU64::new(0),
            history_gen: AtomicU64::new(0),
        })
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn services(&self) -> Vec<ServiceItem> {
        self.services.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn startup(&self) -> Vec<StartupItem> {
        self.startup.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn connections(&self) -> Vec<ConnInfo> {
        self.connections
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn sessions(&self) -> Vec<SessionInfo> {
        self.sessions.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn hardware(&self) -> Hardware {
        self.hardware.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn history(&self) -> Vec<rtm_types::AppEntry> {
        self.history.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn gens(&self) -> (u64, u64, u64, u64, u64, u64, u64) {
        (
            self.snapshot_gen.load(Ordering::Relaxed),
            self.services_gen.load(Ordering::Relaxed),
            self.startup_gen.load(Ordering::Relaxed),
            self.connections_gen.load(Ordering::Relaxed),
            self.sessions_gen.load(Ordering::Relaxed),
            self.hardware_gen.load(Ordering::Relaxed),
            self.history_gen.load(Ordering::Relaxed),
        )
    }

    fn set_snapshot(&self, value: Snapshot) {
        if let Ok(mut guard) = self.snapshot.lock() {
            *guard = value;
            self.snapshot_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn set_services(&self, value: Vec<ServiceItem>) {
        if let Ok(mut guard) = self.services.lock()
            && *guard != value
        {
            *guard = value;
            self.services_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn set_startup(&self, value: Vec<StartupItem>) {
        if let Ok(mut guard) = self.startup.lock()
            && *guard != value
        {
            *guard = value;
            self.startup_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn set_connections(&self, value: Vec<ConnInfo>) {
        if let Ok(mut guard) = self.connections.lock()
            && *guard != value
        {
            *guard = value;
            self.connections_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn set_sessions(&self, value: Vec<SessionInfo>) {
        if let Ok(mut guard) = self.sessions.lock()
            && *guard != value
        {
            *guard = value;
            self.sessions_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn set_hardware(&self, value: Hardware) {
        if let Ok(mut guard) = self.hardware.lock()
            && *guard != value
        {
            *guard = value;
            self.hardware_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn set_history(&self, value: Vec<rtm_types::AppEntry>) {
        if let Ok(mut guard) = self.history.lock()
            && *guard != value
        {
            *guard = value;
            self.history_gen.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Asks the lists thread to refresh on its next wake-up.
    fn request_lists(&self) {
        self.lists_request.store(true, Ordering::Relaxed);
    }
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// The process-wide sampler and its caches; the threads start the first time
/// the app asks for it.
pub fn shared() -> &'static Arc<Shared> {
    SHARED.get_or_init(|| {
        let shared = Shared::new();
        #[cfg(windows)]
        start_sampler(shared.clone());
        shared
    })
}

/// Sets the sampler interval, in milliseconds (clamped to 250..=10000).
pub fn set_interval(ms: u64) {
    shared()
        .interval_ms
        .store(ms.clamp(250, 10_000), Ordering::Relaxed);
}

/// The proxy Windows is configured to use (the WinINET setting under Internet
/// Options), or the proxy environment variables elsewhere. `None` means a
/// direct connection.
pub fn system_proxy() -> Option<String> {
    #[cfg(windows)]
    {
        sys::win::system_proxy()
    }
    #[cfg(not(windows))]
    {
        [
            "ALL_PROXY",
            "all_proxy",
            "HTTPS_PROXY",
            "https_proxy",
            "HTTP_PROXY",
            "http_proxy",
        ]
        .into_iter()
        .filter_map(|key| std::env::var(key).ok())
        .map(|value| value.trim().to_owned())
        .find(|value| !value.is_empty())
    }
}

/// Asks for SRUM history of `range` on its thread.
pub fn request_history(range: HistoryRange) {
    let shared = shared();
    if let Ok(mut guard) = shared.history_range.lock() {
        *guard = range;
    }
    shared.history_request.store(true, Ordering::Relaxed);
}

#[cfg(windows)]
fn start_sampler(shared: Arc<Shared>) {
    use std::time::Duration;

    // The kernel's per-process network provider needs an elevated process; off
    // the session the network columns stay 0 and the Settings page says why.
    if sys::win::is_elevated()
        && let Err(error) = sys::etw::start()
    {
        eprintln!("[rtm] ETW session not started: {error}");
    }

    // The snapshot thread: CPU percentages are deltas, so one long-lived
    // sampler, sampled on its own cadence. `Sampler` is not `Send`, so it is
    // built inside the thread; the first sample lands within milliseconds and
    // the UI polls faster until it arrives.
    {
        let shared = shared.clone();
        std::thread::spawn(move || {
            let mut sampler = sys::Sampler::new();
            let _ = sampler.sample();
            let mut first = true;
            loop {
                let snapshot = sampler.sample();
                if first {
                    first = false;
                    eprintln!(
                        "[rtm] first sample: {} processes, cpu {:.0}%",
                        snapshot.procs.len(),
                        snapshot.cpu_total
                    );
                }
                shared.set_snapshot(snapshot);
                let ms = shared.interval_ms.load(Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(ms));
            }
        });
    }

    // The lists thread: services, startup entries, endpoints and sessions
    // change far less often than the process table.
    {
        let shared = shared.clone();
        std::thread::spawn(move || {
            loop {
                shared.set_services(sys::win::list_services());
                shared.set_startup(sys::win::list_startup());
                shared.set_sessions(sys::win::list_sessions());
                let mut connections = sys::win::list_connections();
                connections.retain(|c| c.pid != 0);
                shared.set_connections(connections);
                shared.set_hardware(sys::info::hardware());
                // These lists change slowly; refreshing them every 10 s keeps
                // the WMI queries from adding a periodic CPU spike. An action
                // that changed one (`refresh_lists`) wakes the wait early.
                let mut waited = 0u64;
                while waited < 10_000 {
                    std::thread::sleep(Duration::from_millis(200));
                    waited += 200;
                    if shared.lists_request.swap(false, Ordering::Relaxed) {
                        break;
                    }
                }
            }
        });
    }

    // SRUM: a cold query takes a second or two, so it runs only when the
    // page asks for a range that is not loaded yet.
    {
        let shared = shared.clone();
        std::thread::spawn(move || {
            let mut last: (Option<HistoryRange>, std::time::Instant) =
                (None, std::time::Instant::now());
            loop {
                let wanted = shared
                    .history_range
                    .lock()
                    .map(|r| *r)
                    .unwrap_or(HistoryRange::Day);
                let stale = last.0 != Some(wanted)
                    || last.1.elapsed() > std::time::Duration::from_secs(300);
                let requested = shared.history_request.swap(false, Ordering::Relaxed);
                if requested || stale {
                    let entries = sys::srum::query(wanted);
                    shared.set_history(entries);
                    last = (Some(wanted), std::time::Instant::now());
                    shared.history_request.store(false, Ordering::Relaxed);
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });
    }
}

/* ---------------------------------------------------------------- actions */

pub fn terminate(pid: u32) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::terminate_process(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Ok(())
    }
}

/// Ends a process and its descendants; returns how many were ended.
pub fn terminate_tree(pid: u32) -> RtmResult<usize> {
    #[cfg(windows)]
    {
        sys::win::terminate_process_tree(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Ok(0)
    }
}

pub fn set_efficiency(pid: u32, on: bool) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::set_efficiency(pid, on)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, on);
        Ok(())
    }
}

/// Writes a minidump and returns its path.
pub fn create_dump(pid: u32, name: &str) -> RtmResult<String> {
    #[cfg(windows)]
    {
        sys::win::create_dump(pid, name).map(|path| path.display().to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, name);
        Ok(String::new())
    }
}

pub fn set_topmost(pid: u32, on: bool) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::set_window_topmost(pid, on)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, on);
        Ok(())
    }
}

pub fn open_location(path: &str) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::open_file_location(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(())
    }
}

pub fn properties(path: &str) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::show_properties(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(())
    }
}

pub fn search_online(name: &str) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::search_online(name)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        Ok(())
    }
}

pub fn open_url(target: &str) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::open_url(target)
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        Ok(())
    }
}

pub fn run_task(command: &str) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::run_new_task(command)
    }
    #[cfg(not(windows))]
    {
        let _ = command;
        Ok(())
    }
}

pub fn service_control(name: &str, start: bool) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::service_control(name, start)
    }
    #[cfg(not(windows))]
    {
        let _ = (name, start);
        Ok(())
    }
}

/// The machine changed a list behind the sampler's back (a service was
/// deleted or restored): refresh it now instead of within 10 s.
pub fn refresh_lists() {
    shared().request_lists();
}

/// Exports a service's configuration and removes it; the returned entry is
/// what the recycle bin keeps.
pub fn delete_service(name: &str, display: &str, backup_dir: &Path) -> RtmResult<DeletedService> {
    #[cfg(windows)]
    {
        sys::win::delete_service(name, display, backup_dir)
    }
    #[cfg(not(windows))]
    {
        let _ = (name, display, backup_dir);
        Err(Failure::key("Windows is required"))
    }
}

/// Puts a deleted service back from its exported configuration. Starts an
/// elevated copy of the app when this one has no elevated token.
pub fn restore_service(name: &str, backup: &Path) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::restore_service(name, backup)
    }
    #[cfg(not(windows))]
    {
        let _ = (name, backup);
        Err(Failure::key("Windows is required"))
    }
}

/// The restore the elevated helper process runs; the caller must already hold
/// an elevated token.
pub fn restore_service_now(name: &str, backup: &Path) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::restore_service_now(name, backup)
    }
    #[cfg(not(windows))]
    {
        let _ = (name, backup);
        Err(Failure::key("Windows is required"))
    }
}

/// Drops a deleted service's exported configuration for good.
pub fn purge_service_backup(backup: &Path) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::purge_service_backup(backup)
    }
    #[cfg(not(windows))]
    {
        let _ = backup;
        Err(Failure::key("Windows is required"))
    }
}

pub fn set_startup(enabled: bool, item: &StartupItem) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::set_startup_enabled(item, enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = (enabled, item);
        Ok(())
    }
}

/// Disconnects a session (never the caller's own).
pub fn disconnect_session(session_id: u32) -> RtmResult<()> {
    #[cfg(windows)]
    {
        if session_id == sys::win::current_session_id() {
            return Err(Failure::key("That is the session this window belongs to"));
        }
        sys::win::disconnect_session(session_id)
    }
    #[cfg(not(windows))]
    {
        let _ = session_id;
        Ok(())
    }
}

/// Signs a session out (never the caller's own).
pub fn logoff_session(session_id: u32) -> RtmResult<()> {
    #[cfg(windows)]
    {
        if session_id == sys::win::current_session_id() {
            return Err(Failure::key("That is the session this window belongs to"));
        }
        sys::win::logoff_session(session_id)
    }
    #[cfg(not(windows))]
    {
        let _ = session_id;
        Ok(())
    }
}

/// Whether this process already runs elevated.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    {
        sys::win::is_elevated()
    }
    #[cfg(not(windows))]
    false
}

/// Restarts the app elevated (one UAC prompt); this instance quits once the
/// new one starts, so only one window is left.
pub fn restart_elevated() -> RtmResult<()> {
    #[cfg(windows)]
    {
        let answer = sys::win::restart_elevated();
        if answer.is_ok() {
            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(400));
                std::process::exit(0);
            });
        }
        answer
    }
    #[cfg(not(windows))]
    Ok(())
}

/// Whether a logon task starts the app elevated.
pub fn starts_elevated() -> bool {
    #[cfg(windows)]
    {
        sys::win::starts_elevated()
    }
    #[cfg(not(windows))]
    false
}

/// Creates or removes that logon task (through one UAC prompt).
pub fn set_starts_elevated(on: bool) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::set_starts_elevated(on)
    }
    #[cfg(not(windows))]
    {
        let _ = on;
        Ok(())
    }
}

pub fn cpu_topology() -> CpuTopology {
    #[cfg(windows)]
    {
        sys::win::cpu_topology()
    }
    #[cfg(not(windows))]
    CpuTopology::default()
}

/// The current session id, so the UI can grey out its own session's actions.
pub fn current_session_id() -> u32 {
    #[cfg(windows)]
    {
        sys::win::current_session_id()
    }
    #[cfg(not(windows))]
    0
}

/// Writes or removes the IFEO debugger entry (needs an elevated process).
pub fn set_task_manager_replaced(replace: bool) -> RtmResult<()> {
    #[cfg(windows)]
    {
        sys::win::set_task_manager_replaced(replace)
    }
    #[cfg(not(windows))]
    {
        let _ = replace;
        Ok(())
    }
}

/// The executable of a command line, for "open file location".
pub fn exe_from_command(command: &str) -> String {
    #[cfg(windows)]
    {
        sys::win::exe_from_command(command).unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        let _ = command;
        String::new()
    }
}

/// A process icon as a PNG data URL (empty when there is none).
pub fn icon(exe: &str) -> String {
    #[cfg(windows)]
    {
        icon_data_url(exe)
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        String::new()
    }
}

/// Installed font families (for the Settings picker), read once.
pub fn system_fonts() -> Vec<String> {
    #[cfg(windows)]
    {
        static CACHE: OnceLock<Vec<String>> = OnceLock::new();
        CACHE.get_or_init(sys::win::system_fonts).clone()
    }
    #[cfg(not(windows))]
    Vec::new()
}

#[cfg(windows)]
fn icon_data_url(exe: &str) -> String {
    use base64::Engine as _;
    use std::collections::HashMap;

    static CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = exe.to_lowercase();
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return hit;
    }
    let url = match sys::win::icon_rgba(exe) {
        Some((width, height, bgra)) => {
            let rgba: Vec<u8> = bgra
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|px| [px[2], px[1], px[0], px[3]])
                .collect();
            let buffer = image::RgbaImage::from_raw(width, height, rgba);
            match buffer {
                Some(buffer) => {
                    let mut png = std::io::Cursor::new(Vec::new());
                    match image::DynamicImage::ImageRgba8(buffer)
                        .write_to(&mut png, image::ImageFormat::Png)
                    {
                        Ok(()) => format!(
                            "data:image/png;base64,{}",
                            base64::engine::general_purpose::STANDARD.encode(png.into_inner())
                        ),
                        Err(_) => String::new(),
                    }
                }
                None => String::new(),
            }
        }
        None => String::new(),
    };
    if let Ok(mut cache) = cache.lock() {
        cache.insert(key, url.clone());
    }
    url
}

#[cfg(test)]
mod tests {
    /// DirectWrite's English family names, not GDI's localized ones.
    #[test]
    #[cfg(windows)]
    fn system_fonts_use_canonical_names() {
        let fonts = super::system_fonts();
        assert!(fonts.iter().any(|name| name == "SimSun"));
        assert!(fonts.iter().any(|name| name == "Microsoft YaHei"));
        assert!(!fonts.iter().any(|name| name == "宋体"));
        assert!(!fonts.iter().any(|name| name == "微软雅黑"));
        assert!(!fonts.iter().any(|name| name == "Segoe Fluent Icons"));
        assert!(!fonts.iter().any(|name| name == "Segoe MDL2 Assets"));
    }
}
