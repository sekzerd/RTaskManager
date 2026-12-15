//! The UI's view of the sampler's caches: typed signals every page reads,
//! polled from the sampler threads, plus toasts, actions and icon caching.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;
use rtm_types::{
    AppEntry, ConnInfo, Hardware, HistoryRange, Result as RtmResult, ServiceItem, SessionInfo,
    Snapshot, StartupItem,
};

use crate::i18n::tr_args;
use crate::settings::settings;
use crate::sys;

/* ------------------------------------------------------------------ data */

/// The latest sample, shared as an `Rc` so reading a single field never
/// clones the whole process table.
pub fn snapshot() -> Signal<Rc<Snapshot>> {
    global::<Rc<Snapshot>>()
}

pub fn services() -> Signal<Vec<ServiceItem>> {
    global::<Vec<ServiceItem>>()
}

pub fn startup() -> Signal<Vec<StartupItem>> {
    global::<Vec<StartupItem>>()
}

pub fn connections() -> Signal<Vec<ConnInfo>> {
    global::<Vec<ConnInfo>>()
}

pub fn sessions() -> Signal<Vec<SessionInfo>> {
    global::<Vec<SessionInfo>>()
}

pub fn history() -> Signal<Vec<AppEntry>> {
    global::<Vec<AppEntry>>()
}

pub fn hardware() -> Signal<Hardware> {
    global::<Hardware>()
}

macro_rules! series {
    ($name:ident, $getter:ident, $setter:ident) => {
        #[derive(Clone, Default)]
        struct $name(Vec<f32>);

        pub fn $getter() -> Vec<f32> {
            global::<$name>().get().0
        }

        fn $setter(value: Vec<f32>) {
            global::<$name>().set($name(value));
        }
    };
}

series!(CpuSeries, cpu_series, set_cpu_series);
series!(MemSeries, mem_series, set_mem_series);
series!(DiskSeries, disk_series, set_disk_series);
series!(NetSeries, net_series, set_net_series);
series!(GpuSeries, gpu_series, set_gpu_series);
series!(Gpu3dSeries, gpu_3d_series, set_gpu_3d_series);
series!(GpuCopySeries, gpu_copy_series, set_gpu_copy_series);
series!(
    GpuVideoEncodeSeries,
    gpu_video_encode_series,
    set_gpu_video_encode_series
);
series!(
    GpuVideoDecodeSeries,
    gpu_video_decode_series,
    set_gpu_video_decode_series
);
series!(
    GpuDedicatedSeries,
    gpu_dedicated_series,
    set_gpu_dedicated_series
);
series!(GpuSharedSeries, gpu_shared_series, set_gpu_shared_series);

fn grow(mut series: Vec<f32>, value: f32) -> Vec<f32> {
    series.push(value);
    if series.len() > 60 {
        let start = series.len() - 60;
        series.drain(0..start);
    }
    series
}

#[derive(Clone, Default)]
struct CoreSeries(Vec<Vec<f32>>);

/// One rolling series per logical processor, for the CPU page's per-core view.
pub fn core_series() -> Vec<Vec<f32>> {
    global::<CoreSeries>().get().0
}

#[derive(Clone, PartialEq, Default)]
struct HistoryRangeTag(String);

impl HistoryRangeTag {
    fn current() -> String {
        let tag = global::<HistoryRangeTag>().get().0;
        if tag.is_empty() {
            "day".to_owned()
        } else {
            tag
        }
    }
}

/// `day` | `week` | `month`: the SRUM range the App history page shows.
pub fn history_range() -> String {
    HistoryRangeTag::current()
}

/// Asks Rust for another SRUM range; the next poll picks it up.
pub fn set_history_range(range: &str) {
    global::<HistoryRangeTag>().set(HistoryRangeTag(range.to_owned()));
    sys::request_history(match range {
        "week" => HistoryRange::Week,
        "month" => HistoryRange::Month,
        _ => HistoryRange::Day,
    });
}

/// What the title bar's search box filters the current table by.
pub fn search_query() -> String {
    global::<SearchQuery>().get().0
}

pub fn set_search_query(value: &str) {
    global::<SearchQuery>().set(SearchQuery(value.to_owned()));
}

#[derive(Clone, PartialEq, Default)]
struct SearchQuery(String);

/* ----------------------------------------------------------------- toast */

#[derive(Clone, PartialEq, Default)]
struct ToastMessage {
    text: String,
    error: bool,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct ToastSeq(u64);

/// The toast currently shown, empty when none.
pub fn toast_text() -> String {
    global::<ToastMessage>().get().text
}

pub fn toast_error() -> bool {
    global::<ToastMessage>().get().error
}

pub fn toast(message: impl Into<String>, error: bool) {
    let seq = global::<ToastSeq>();
    let my = seq.get().0 + 1;
    seq.set(ToastSeq(my));
    global::<ToastMessage>().set(ToastMessage {
        text: message.into(),
        error,
    });
    set_timeout(Duration::from_millis(3200), move || {
        if seq.get().0 == my {
            global::<ToastMessage>().set(ToastMessage::default());
        }
    });
}

/// Runs an action and reports a failure as a toast; `true` when it worked.
pub fn act(result: RtmResult<()>, ok_message: Option<String>) -> bool {
    match result {
        Ok(()) => {
            if let Some(message) = ok_message {
                toast(message, false);
            }
            true
        }
        Err(failure) => {
            toast(tr_args(&failure.key, &failure.args), true);
            false
        }
    }
}

/* ------------------------------------------------------------------ poll */

#[derive(Clone, Copy, PartialEq, Default)]
struct SeenGens {
    snapshot: u64,
    services: u64,
    startup: u64,
    connections: u64,
    sessions: u64,
    hardware: u64,
    history: u64,
}

fn seen_gens() -> Signal<SeenGens> {
    global::<SeenGens>()
}

fn poll_once() {
    let shared = sys::shared();
    // Read the generations before cloning so a sample that lands mid-poll is
    // picked up on the next tick instead of being marked as already seen.
    let (
        gen_snapshot,
        gen_services,
        gen_startup,
        gen_connections,
        gen_sessions,
        gen_hardware,
        gen_history,
    ) = shared.gens();
    let old_seen = seen_gens().get();
    let mut seen = old_seen;

    if gen_snapshot != seen.snapshot {
        let next = shared.snapshot();
        if !next.procs.is_empty() || next.ncpus > 0 {
            set_cpu_series(grow(cpu_series(), next.cpu_total));
            let mem = if next.mem_total > 0 {
                (next.mem_used as f32 / next.mem_total as f32) * 100.0
            } else {
                0.0
            };
            set_mem_series(grow(mem_series(), mem));
            set_disk_series(grow(disk_series(), next.disk_active));
            let net: u64 = next.nets.iter().map(|n| n.rx_rate + n.tx_rate).sum::<u64>();
            let net_mbps = (net as f64 * 8.0 / 1_000_000.0) as f32;
            set_net_series(grow(net_series(), net_mbps));
            set_gpu_series(grow(gpu_series(), next.gpu_util));
            set_gpu_3d_series(grow(gpu_3d_series(), next.gpu_3d));
            set_gpu_copy_series(grow(gpu_copy_series(), next.gpu_copy));
            set_gpu_video_encode_series(grow(gpu_video_encode_series(), next.gpu_video_encode));
            set_gpu_video_decode_series(grow(gpu_video_decode_series(), next.gpu_video_decode));
            set_gpu_dedicated_series(grow(gpu_dedicated_series(), next.gpu_dedicated_used as f32));
            set_gpu_shared_series(grow(gpu_shared_series(), next.gpu_shared_used as f32));
            let previous = core_series();
            let cores: Vec<Vec<f32>> = next
                .cores
                .iter()
                .enumerate()
                .map(|(index, &usage)| {
                    let series = previous.get(index).cloned().unwrap_or_default();
                    grow(series, usage)
                })
                .collect();
            global::<CoreSeries>().set(CoreSeries(cores));
            snapshot().set(Rc::new(next));
        }
        seen.snapshot = gen_snapshot;
    }
    if gen_services != seen.services {
        services().set(shared.services());
        seen.services = gen_services;
    }
    if gen_startup != seen.startup {
        startup().set(shared.startup());
        seen.startup = gen_startup;
    }
    if gen_connections != seen.connections {
        connections().set(shared.connections());
        seen.connections = gen_connections;
    }
    if gen_sessions != seen.sessions {
        sessions().set(shared.sessions());
        seen.sessions = gen_sessions;
    }
    if gen_history != seen.history {
        history().set(shared.history());
        seen.history = gen_history;
    }
    if gen_hardware != seen.hardware {
        hardware().set(shared.hardware());
        seen.hardware = gen_hardware;
    }
    if seen != old_seen {
        seen_gens().set(seen);
    }
}

/// Starts the poll loop: once at once, often until the sampler's first
/// snapshot arrives, then every sampling interval. Called from the root
/// component's body, so the tasks belong to the app.
pub fn start_polling() {
    poll_once();
    spawn(async move {
        loop {
            timer(Duration::from_millis(100)).await;
            poll_once();
            if !snapshot().get().procs.is_empty() {
                break;
            }
        }
    });
    effect(move || {
        let interval = settings().get().interval.max(250);
        let task = spawn(async move {
            loop {
                timer(Duration::from_millis(interval)).await;
                poll_once();
            }
        });
        cleanup(move || task.cancel());
    });
}

/* ----------------------------------------------------------------- icons */

thread_local! {
    static ICONS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
}

/// Icons are decoded once per executable, in Rust, as PNG data URLs.
pub fn exe_icon(exe: &str) -> String {
    if exe.is_empty() {
        return String::new();
    }
    let key = exe.to_lowercase();
    if let Some(hit) = ICONS.with(|cache| cache.borrow().get(&key).cloned()) {
        return hit;
    }
    let url = sys::icon(exe);
    ICONS.with(|cache| cache.borrow_mut().insert(key, url.clone()));
    url
}
