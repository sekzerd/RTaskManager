//! Application history, read from SRUM (System Resource Usage Monitor) — the
//! same source Windows Task Manager's "App history" page uses.
//!
//! `srumapi.dll` exposes the query API that Task Manager itself calls; keeping
//! it dynamically loaded means the app still starts on systems where SRUM is
//! unavailable (queries then return an empty list).

#![allow(unsafe_op_in_unsafe_fn)]

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

#[derive(Clone, Debug, Default)]
pub struct AppEntry {
    pub name: String,
    pub cpu_seconds: f64,
    pub network_bytes: u64,
    pub metered_bytes: u64,
    pub tile_updates: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

    fn days(self) -> i64 {
        match self {
            HistoryRange::Day => 1,
            HistoryRange::Week => 7,
            HistoryRange::Month => 30,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SruSystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[repr(C)]
struct SruAppId {
    app_id_type: i32,
    name: PWSTR,
}

#[repr(C)]
struct SruSid {
    size: *mut c_void,
    sid: *mut c_void,
}

#[repr(C)]
union SruColumnData {
    ulong: u32,
    ulong64: u64,
    string: PWSTR,
    binary: SruBinary,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct SruBinary {
    length: u32,
    data: *mut u8,
}

#[repr(C)]
struct SruColumn {
    id: u16,
    column_type: i32,
    data: SruColumnData,
}

#[repr(C)]
struct SruRecord {
    timestamp: SruSystemTime,
    app_id: SruAppId,
    user_id: SruSid,
    column_count: i16,
    columns: *mut SruColumn,
}

#[repr(C)]
struct SruRecordSet {
    record_count: u16,
    records: *mut SruRecord,
}

type QueryStatsEx = unsafe extern "system" fn(
    i32,
    *const SruSystemTime,
    *const SruSystemTime,
    i32,
    *mut c_void,
    *mut *mut SruRecordSet,
) -> u32;
type FreeRecordSet = unsafe extern "system" fn(*mut SruRecordSet);

struct SrumApi {
    query: QueryStatsEx,
    free: FreeRecordSet,
}

static API: OnceLock<Option<SrumApi>> = OnceLock::new();

fn api() -> Option<&'static SrumApi> {
    API.get_or_init(|| unsafe {
        let wide: Vec<u16> = "srumapi.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let module = LoadLibraryW(PCWSTR(wide.as_ptr())).ok()?;
        let query = GetProcAddress(module, windows::core::s!("SruQueryStatsEx"))?;
        let free = GetProcAddress(module, windows::core::s!("SruFreeRecordSet"))?;
        Some(SrumApi {
            query: std::mem::transmute::<unsafe extern "system" fn() -> isize, QueryStatsEx>(
                query,
            ),
            free: std::mem::transmute::<unsafe extern "system" fn() -> isize, FreeRecordSet>(
                free,
            ),
        })
    })
    .as_ref()
}

/// Read application history for the last `range`, aggregated per executable.
pub fn query(range: HistoryRange) -> Vec<AppEntry> {
    let Some(api) = api() else {
        return Vec::new();
    };
    unsafe {
        // SRUM's query API needs an initialized COM apartment on the calling
        // thread; ignore RPC_E_CHANGED_MODE when it is already initialized.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let now = chrono::Local::now();
    let start = now - chrono::Duration::days(range.days());
    let start = to_system_time(start);
    let end = to_system_time(now);

    let mut entries: std::collections::HashMap<String, AppEntry> = std::collections::HashMap::new();
    unsafe {
        let mut cpu_records = std::ptr::null_mut();
        if (api.query)(1, &start, &end, 1, std::ptr::null_mut(), &mut cpu_records) == 0
            && !cpu_records.is_null()
        {
            let set = &*cpu_records;
            for record in std::slice::from_raw_parts(set.records, set.record_count as usize) {
                let name = app_display_name(record);
                if name.is_empty() {
                    continue;
                }
                let seconds = column(record, 0) as f64 / 10_000_000.0
                    + column(record, 1) as f64 / 10_000_000.0;
                let entry = entries.entry(name.clone()).or_insert_with(|| AppEntry {
                    name,
                    ..Default::default()
                });
                entry.cpu_seconds += seconds;
            }
            (api.free)(cpu_records);
        }

        let mut network_records = std::ptr::null_mut();
        if (api.query)(0, &start, &end, 1, std::ptr::null_mut(), &mut network_records) == 0
            && !network_records.is_null()
        {
            let set = &*network_records;
            for record in std::slice::from_raw_parts(set.records, set.record_count as usize) {
                let name = app_display_name(record);
                if name.is_empty() {
                    continue;
                }
                let sent = column(record, 3);
                let received = column(record, 4);
                let flags = column(record, 5) as u32;
                let bytes = sent.saturating_add(received);
                let entry = entries.entry(name.clone()).or_insert_with(|| AppEntry {
                    name,
                    ..Default::default()
                });
                entry.network_bytes = entry.network_bytes.saturating_add(bytes);
                if flags & 1 != 0 {
                    entry.metered_bytes = entry.metered_bytes.saturating_add(bytes);
                }
            }
            (api.free)(network_records);
        }
    }

    let mut out: Vec<AppEntry> = entries.into_values().collect();
    out.retain(|entry| entry.cpu_seconds >= 0.05 || entry.network_bytes > 0);
    out.sort_by(|a, b| b.cpu_seconds.total_cmp(&a.cpu_seconds));
    out
}

fn to_system_time(time: chrono::DateTime<chrono::Local>) -> SruSystemTime {
    use chrono::{Datelike, Timelike};
    SruSystemTime {
        year: time.year() as u16,
        month: time.month() as u16,
        day_of_week: time.weekday().num_days_from_sunday() as u16,
        day: time.day() as u16,
        hour: time.hour() as u16,
        minute: time.minute() as u16,
        second: time.second() as u16,
        milliseconds: 0,
    }
}

/// Column value by `ColId`, coerced to u64 (the only numeric types SRUM uses).
unsafe fn column(record: &SruRecord, id: u16) -> u64 {
    let columns = std::slice::from_raw_parts(record.columns, record.column_count.max(0) as usize);
    for column in columns {
        if column.id != id {
            continue;
        }
        return match column.column_type {
            0 => column.data.ulong as u64,
            1 => column.data.ulong64,
            _ => 0,
        };
    }
    0
}

/// Turn SRUM's app identifier into a name a user recognises: a display name
/// for executables, a package family name for packaged apps.
unsafe fn app_display_name(record: &SruRecord) -> String {
    if record.app_id.name.is_null() {
        return String::new();
    }
    let raw = record.app_id.name.to_string().unwrap_or_default();
    match record.app_id.app_id_type {
        // Executable path, stored as an NT device path.
        0 => {
            let path = crate::win::nt_path_to_win(&raw);
            let stem = std::path::Path::new(&path)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if stem.is_empty() {
                raw
            } else {
                stem
            }
        }
        // Service name.
        1 => raw,
        // Package identifier: keep the name before the version/architecture
        // suffix, which is the part users recognise.
        2 => raw.split('_').next().unwrap_or(&raw).to_string(),
        _ => raw,
    }
}
