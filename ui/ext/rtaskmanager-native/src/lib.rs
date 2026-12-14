//! The Rust half of RTaskManager's nsh UI.
//!
//! TSX draws; this nshm owns everything that touches the system: one sampler
//! thread produces a `Snapshot` every second, slow lists (services, startup,
//! sessions, connections, SRUM history) refresh on their own thread, and every
//! context-menu action runs here because only a native process can end one.
//!
//! Values cross the boundary as JSON strings, so the TSX side owns no types
//! generated from Rust: `Monitor.snapshot` is `JSON.parse`-able and the action
//! results are `{ ok: true }` or `{ ok: false, key, args }`, where `key` is an
//! English source string the UI translates.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use nsh_core::prelude::*;
use rtm_types::{Failure, HistoryRange, Result as RtmResult};

#[cfg(windows)]
use rtm_core as sys;

/// Everything the sampler threads write and the UI reads.
struct Shared {
    snapshot: Mutex<String>,
    services: Mutex<String>,
    startup: Mutex<String>,
    connections: Mutex<String>,
    sessions: Mutex<String>,
    hardware: Mutex<String>,
    history: Mutex<String>,
    history_range: Mutex<String>,
    history_request: AtomicBool,
    update: Mutex<String>,
    interval_ms: AtomicU64,
}

impl Shared {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            snapshot: Mutex::new(String::from("{}")),
            services: Mutex::new(String::from("[]")),
            startup: Mutex::new(String::from("[]")),
            connections: Mutex::new(String::from("[]")),
            sessions: Mutex::new(String::from("[]")),
            hardware: Mutex::new(String::from("{}")),
            history: Mutex::new(String::from("[]")),
            history_range: Mutex::new(String::from("day")),
            history_request: AtomicBool::new(true),
            update: Mutex::new(String::from("{\"state\":\"idle\"}")),
            interval_ms: AtomicU64::new(1000),
        })
    }

    fn read(slot: &Mutex<String>) -> String {
        slot.lock().map(|s| s.clone()).unwrap_or_default()
    }

    fn write(slot: &Mutex<String>, text: String) {
        if let Ok(mut guard) = slot.lock() {
            *guard = text;
        }
    }
}

fn to_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| String::from("null"))
}

/// `{ ok: true }` or the translatable failure.
fn outcome(result: RtmResult<()>) -> String {
    match result {
        Ok(()) => String::from("{\"ok\":true}"),
        Err(error) => failure_json(&error),
    }
}

fn failure_json(error: &Failure) -> String {
    serde_json::json!({ "ok": false, "key": error.key, "args": error.args }).to_string()
}

#[cfg(windows)]
fn range_from(tag: &str) -> HistoryRange {
    match tag {
        "week" => HistoryRange::Week,
        "month" => HistoryRange::Month,
        _ => HistoryRange::Day,
    }
}

/// The system sampler: one instance for the app's lifetime.
#[class]
pub struct Monitor {
    shared: Arc<Shared>,
}

#[class]
impl Monitor {
    /// Starts the sampler threads; call it once, at the top of the app.
    pub fn new() -> Self {
        let shared = Shared::new();
        #[cfg(windows)]
        start_sampler(shared.clone());
        Monitor { shared }
    }

    /// The latest sample, as JSON.
    #[getter]
    pub fn snapshot(&self) -> String {
        Shared::read(&self.shared.snapshot)
    }

    /// Installed services, as a JSON array.
    #[getter]
    pub fn services(&self) -> String {
        Shared::read(&self.shared.services)
    }

    /// Registry Run entries, as a JSON array.
    #[getter]
    pub fn startup(&self) -> String {
        Shared::read(&self.shared.startup)
    }

    /// TCP/UDP endpoints, as a JSON array.
    #[getter]
    pub fn connections(&self) -> String {
        Shared::read(&self.shared.connections)
    }

    /// WTS sessions, as a JSON array.
    #[getter]
    pub fn sessions(&self) -> String {
        Shared::read(&self.shared.sessions)
    }

    /// The hardware inventory: memory modules and slots, drive models,
    /// volumes and adapters.
    #[getter]
    pub fn hardware(&self) -> String {
        Shared::read(&self.shared.hardware)
    }

    /// SRUM app history for the requested range, as a JSON array.
    #[getter]
    pub fn history(&self) -> String {
        Shared::read(&self.shared.history)
    }

    /// Download state of the updater: `{ state, progress }`.
    #[getter]
    pub fn update(&self) -> String {
        Shared::read(&self.shared.update)
    }

    /// Sets the sampler interval, in milliseconds (clamped to 250..=10000).
    pub fn set_interval(&self, ms: u64) {
        self.shared
            .interval_ms
            .store(ms.clamp(250, 10_000), Ordering::Relaxed);
    }

    /// Asks for SRUM history of `range` (`day`, `week`, `month`) on its thread.
    pub fn request_history(&self, range: String) {
        *self.shared.history_range.lock().unwrap_or_else(|e| e.into_inner()) = range;
        self.shared.history_request.store(true, Ordering::Relaxed);
    }
}

#[cfg(windows)]
fn start_sampler(shared: Arc<Shared>) {
    use std::time::Duration;

    // The kernel's per-process network provider needs an elevated process; off
    // the session the network columns stay 0 and the Settings page says why.
    if sys::win::is_elevated() {
        if let Err(error) = sys::etw::start() {
            eprintln!("[rtm] ETW session not started: {error}");
        }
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
                Shared::write(&shared.snapshot, to_json(&snapshot));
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
                Shared::write(&shared.services, to_json(&sys::win::list_services()));
                Shared::write(&shared.startup, to_json(&sys::win::list_startup()));
                Shared::write(&shared.sessions, to_json(&sys::win::list_sessions()));
                let mut connections = sys::win::list_connections();
                connections.retain(|c| c.pid != 0);
                Shared::write(&shared.connections, to_json(&connections));
                Shared::write(&shared.hardware, to_json(&sys::info::hardware()));
                std::thread::sleep(Duration::from_secs(5));
            }
        });
    }

    // SRUM: a cold query takes a second or two, so it runs only when the
    // page asks for a range that is not loaded yet.
    {
        let shared = shared.clone();
        std::thread::spawn(move || {
            let mut last = (String::new(), std::time::Instant::now());
            loop {
                let wanted = shared
                    .history_range
                    .lock()
                    .map(|r| r.clone())
                    .unwrap_or_else(|_| String::from("day"));
                let stale = last.0 != wanted
                    || last.1.elapsed() > std::time::Duration::from_secs(300);
                let requested = shared.history_request.swap(false, Ordering::Relaxed);
                if requested || stale {
                    let entries = sys::srum::query(range_from(&wanted));
                    Shared::write(&shared.history, to_json(&entries));
                    last = (wanted, std::time::Instant::now());
                    shared.history_request.store(false, Ordering::Relaxed);
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        });
    }
}

/// Every action the context menus and the toolbar can run.
#[module]
pub struct Actions;

#[module]
impl Actions {
    /// Ends one process.
    pub fn terminate(pid: u32) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::terminate_process(pid));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Ends a process and its descendants; returns how many were ended.
    pub fn terminate_tree(pid: u32) -> String {
        #[cfg(windows)]
        {
            return match sys::win::terminate_process_tree(pid) {
                Ok(count) => serde_json::json!({ "ok": true, "count": count }).to_string(),
                Err(error) => failure_json(&error),
            };
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Turns efficiency mode on or off for a process.
    pub fn set_efficiency(pid: u32, on: bool) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::set_efficiency(pid, on));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Writes a minidump; the path is in `{ ok, path }`.
    pub fn create_dump(pid: u32, name: String) -> String {
        #[cfg(windows)]
        {
            return match sys::win::create_dump(pid, &name) {
                Ok(path) => serde_json::json!({
                    "ok": true,
                    "path": path.display().to_string()
                })
                .to_string(),
                Err(error) => failure_json(&error),
            };
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Pins or unpins the top-level window a process owns.
    pub fn set_topmost(pid: u32, on: bool) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::set_window_topmost(pid, on));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Reveals an executable in File Explorer.
    pub fn open_location(path: String) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::open_file_location(&path));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Opens the system Properties sheet of a file.
    pub fn properties(path: String) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::show_properties(&path));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Searches the web for a name.
    pub fn search_online(name: String) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::search_online(&name));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Opens a URL in the default browser.
    pub fn open_url(target: String) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::open_url(&target));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Runs a command as a new task.
    pub fn run_task(command: String) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::run_new_task(&command));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Starts or stops a service.
    pub fn service_control(name: String, start: bool) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::service_control(&name, start));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Enables or disables a startup entry.
    pub fn set_startup(enabled: bool, item_json: String) -> String {
        #[cfg(windows)]
        {
            let parsed: std::result::Result<rtm_types::StartupItem, _> =
                serde_json::from_str(&item_json);
            return match parsed {
                Ok(item) => outcome(sys::win::set_startup_enabled(&item, enabled)),
                Err(error) => failure_json(&Failure::plain(format!("startup item: {error}"))),
            };
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Disconnects a session (never the caller's own).
    pub fn disconnect_session(session_id: u32) -> String {
        #[cfg(windows)]
        {
            if session_id == sys::win::current_session_id() {
                return String::from(
                    "{\"ok\":false,\"key\":\"That is the session this window belongs to\",\"args\":[]}",
                );
            }
            return outcome(sys::win::disconnect_session(session_id));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Signs a session out (never the caller's own).
    pub fn logoff_session(session_id: u32) -> String {
        #[cfg(windows)]
        {
            if session_id == sys::win::current_session_id() {
                return String::from(
                    "{\"ok\":false,\"key\":\"That is the session this window belongs to\",\"args\":[]}",
                );
            }
            return outcome(sys::win::logoff_session(session_id));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Whether this process already runs elevated.
    pub fn is_elevated() -> bool {
        #[cfg(windows)]
        {
            return sys::win::is_elevated();
        }
        #[cfg(not(windows))]
        false
    }

    /// Restarts the app elevated (one UAC prompt); this instance quits once
    /// the new one starts, so only one window is left.
    pub fn restart_elevated() -> String {
        #[cfg(windows)]
        {
            let answer = outcome(sys::win::restart_elevated());
            if answer.contains("\"ok\":true") {
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(400));
                    std::process::exit(0);
                });
            }
            return answer;
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// Whether a logon task starts the app elevated.
    pub fn starts_elevated() -> bool {
        #[cfg(windows)]
        {
            return sys::win::starts_elevated();
        }
        #[cfg(not(windows))]
        false
    }

    /// Creates or removes that logon task (through one UAC prompt).
    pub fn set_starts_elevated(on: bool) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::set_starts_elevated(on));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// The CPU's cores, their P/E classes and its caches, as JSON.
    pub fn cpu_topology() -> String {
        #[cfg(windows)]
        {
            return to_json(&sys::win::cpu_topology());
        }
        #[cfg(not(windows))]
        String::from("{}")
    }

    /// Whether per-process network and boot impact can be read here.
    pub fn elevated_readings() -> bool {
        #[cfg(windows)]
        {
            return sys::win::is_elevated();
        }
        #[cfg(not(windows))]
        false
    }

    /// The current session id, so the UI can grey out its own session's actions.
    pub fn current_session_id() -> u32 {
        #[cfg(windows)]
        {
            return sys::win::current_session_id();
        }
        #[cfg(not(windows))]
        0
    }

    /// Whether this build replaced taskmgr.exe through IFEO.
    pub fn task_manager_replaced() -> bool {
        #[cfg(windows)]
        {
            return sys::win::task_manager_replaced();
        }
        #[cfg(not(windows))]
        false
    }

    /// Writes or removes the IFEO debugger entry (needs an elevated process).
    pub fn set_task_manager_replaced(replace: bool) -> String {
        #[cfg(windows)]
        {
            return outcome(sys::win::set_task_manager_replaced(replace));
        }
        #[cfg(not(windows))]
        String::from("{\"ok\":true}")
    }

    /// The executable of a command line, for "open file location".
    pub fn exe_from_command(command: String) -> String {
        #[cfg(windows)]
        {
            return sys::win::exe_from_command(&command).unwrap_or_default();
        }
        #[cfg(not(windows))]
        String::from("")
    }

    /// The publisher of an executable, read from its version resource.
    pub fn publisher(exe: String) -> String {
        #[cfg(windows)]
        {
            return sys::win::file_publisher(&exe);
        }
        #[cfg(not(windows))]
        String::from("")
    }

    /// A process icon as a PNG data URL (empty when there is none).
    pub fn icon(exe: String) -> String {
        #[cfg(windows)]
        {
            return icon_data_url(&exe);
        }
        #[cfg(not(windows))]
        String::from("")
    }

    /// Installed font families, as a JSON array (for the Settings picker).
    pub fn system_fonts() -> String {
        #[cfg(windows)]
        {
            static CACHE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
            return CACHE
                .get_or_init(|| to_json(&sys::win::system_fonts()))
                .clone();
        }
        #[cfg(not(windows))]
        String::from("[]")
    }

}

#[cfg(windows)]
fn icon_data_url(exe: &str) -> String {
    use base64::Engine as _;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    static CACHE: std::sync::OnceLock<StdMutex<HashMap<String, String>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| StdMutex::new(HashMap::new()));
    let key = exe.to_lowercase();
    if let Some(hit) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return hit;
    }
    let url = match sys::win::icon_rgba(exe) {
        Some((width, height, bgra)) => {
            let rgba: Vec<u8> = bgra
                .chunks_exact(4)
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

#[cfg(windows)]
#[native_module("rtaskmanager-native")]
fn native(registry: &mut Registry) {
    registry.class::<Monitor>().module::<Actions>();
}
