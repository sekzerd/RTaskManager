//! Per-process network throughput, from the kernel's own ETW provider.
//!
//! Windows exposes per-process byte counts nowhere but ETW: a real-time
//! session on `Microsoft-Windows-Kernel-Network` delivers one event per send
//! and receive, carrying the PID and the size. Starting such a session needs
//! an elevated process, so this module reports "unavailable" rather than
//! failing when the token is not elevated.

use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
    EVENT_RECORD, EVENT_TRACE_LOGFILEW, EVENT_TRACE_LOGFILEW_0, EVENT_TRACE_LOGFILEW_1,
    EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, EnableTraceEx2, OpenTraceW,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE,
    ProcessTrace, StartTraceW, TRACE_LEVEL_INFORMATION, WNODE_FLAG_TRACED_GUID,
};
use windows::core::{GUID, PCWSTR};

/// `Microsoft-Windows-Kernel-Network`: TCP/UDP send and receive sizes by PID.
const KERNEL_NETWORK: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
/// Its IPv4 and IPv6 data keywords; without them the session sees no payloads.
const KEYWORDS: u64 = 0x10 | 0x20;

const SESSION_NAME: &str = "RTaskManager-Network";

/// Cumulative bytes per process since the session started.
static TOTALS: OnceLock<Mutex<std::collections::HashMap<u32, (u64, u64)>>> = OnceLock::new();
/// The running session, so `start` is idempotent and `stop` can end it.
static SESSION: OnceLock<Mutex<Option<CONTROLTRACE_HANDLE>>> = OnceLock::new();

fn totals() -> &'static Mutex<std::collections::HashMap<u32, (u64, u64)>> {
    TOTALS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Bytes received and sent by a process so far, since the session began.
pub fn totals_snapshot() -> std::collections::HashMap<u32, (u64, u64)> {
    totals().lock().map(|t| t.clone()).unwrap_or_default()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The backing buffer of an `EVENT_TRACE_PROPERTIES` and its logger name.
fn properties_buffer(name: &str) -> Vec<u8> {
    let name = wide(name);
    let header = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let bytes = header + name.len() * 2;
    let mut buffer = vec![0u8; bytes];
    let properties = buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    unsafe {
        (*properties).Wnode.BufferSize = bytes as u32;
        (*properties).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*properties).Wnode.ClientContext = 1; // QPC timestamps
        (*properties).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*properties).LoggerNameOffset = header as u32;
    }
    let target = unsafe { buffer.as_mut_ptr().add(header) as *mut u16 };
    unsafe {
        std::ptr::copy_nonoverlapping(name.as_ptr(), target, name.len());
    }
    buffer
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    if record.is_null() {
        return;
    }
    let record = unsafe { &*record };
    let id = record.EventHeader.EventDescriptor.Id;
    // 10..19 are the data events: odd ids are receives, even are sends.
    if !(10..20).contains(&id) {
        return;
    }
    if record.UserData.is_null() || record.UserDataLength < 8 {
        return;
    }
    let data = record.UserData as *const u32;
    let pid = unsafe { *data } as u32;
    let size = unsafe { *data.add(1) } as u64;
    if pid == 0 || size == 0 {
        return;
    }
    if let Ok(mut totals) = totals().lock() {
        let entry = totals.entry(pid).or_insert((0, 0));
        if id % 2 == 1 {
            entry.0 += size;
        } else {
            entry.1 += size;
        }
    }
}

/// Starts the session once; a second call is a no-op. Fails when the process
/// is not elevated (the trace needs SeSystemProfilePrivilege).
pub fn start() -> Result<(), String> {
    let session = SESSION.get_or_init(|| Mutex::new(None));
    let mut guard = session.lock().unwrap();
    if guard.is_some() {
        return Ok(());
    }

    let mut buffer = properties_buffer(SESSION_NAME);
    let properties = buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    let mut handle = CONTROLTRACE_HANDLE::default();
    let name = wide(SESSION_NAME);
    let status = unsafe { StartTraceW(&mut handle, PCWSTR(name.as_ptr()), properties) };
    if status != ERROR_SUCCESS {
        // A session left behind by a killed run: stop it and take the name.
        unsafe {
            let mut stop_buffer = properties_buffer(SESSION_NAME);
            let _ = ControlTraceW(
                CONTROLTRACE_HANDLE::default(),
                PCWSTR(name.as_ptr()),
                stop_buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
                windows::Win32::System::Diagnostics::Etw::EVENT_TRACE_CONTROL_STOP,
            );
        }
        let retry = unsafe { StartTraceW(&mut handle, PCWSTR(name.as_ptr()), properties) };
        if retry != ERROR_SUCCESS && retry != ERROR_ALREADY_EXISTS {
            return Err(format!("StartTraceW failed ({})", retry.0));
        }
    }

    let enabled = unsafe {
        EnableTraceEx2(
            handle,
            &KERNEL_NETWORK,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER.0,
            TRACE_LEVEL_INFORMATION as u8,
            KEYWORDS,
            0,
            0,
            None,
        )
    };
    if enabled != ERROR_SUCCESS {
        return Err(format!("EnableTraceEx2 failed ({})", enabled.0));
    }

    // The consumer runs on its own thread; `ProcessTrace` blocks until the
    // session stops, which is the app quitting.
    let mut logger = wide(SESSION_NAME);
    let mut logfile = EVENT_TRACE_LOGFILEW {
        LoggerName: windows::core::PWSTR(logger.as_mut_ptr()),
        Anonymous1: EVENT_TRACE_LOGFILEW_0 {
            ProcessTraceMode: PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD,
        },
        Anonymous2: EVENT_TRACE_LOGFILEW_1 {
            EventRecordCallback: Some(on_event),
        },
        ..Default::default()
    };
    unsafe {
        let trace = OpenTraceW(&mut logfile);
        if trace == PROCESSTRACE_HANDLE::default() || trace.Value == u64::MAX {
            return Err(format!(
                "OpenTraceW failed ({})",
                std::io::Error::last_os_error()
            ));
        }
        let _ = logfile.Context;
        std::thread::spawn(move || {
            let handles = [trace];
            let _ = ProcessTrace(&handles, None, None);
            let _ = CloseTrace(trace);
        });
    }

    *guard = Some(handle);
    Ok(())
}

/// Ends the session (the app quitting; Windows also ends it with the process).
pub fn stop() {
    let Some(session) = SESSION.get() else { return };
    let Ok(mut guard) = session.lock() else {
        return;
    };
    let Some(handle) = guard.take() else { return };
    let name = wide(SESSION_NAME);
    let mut buffer = properties_buffer(SESSION_NAME);
    unsafe {
        let _ = ControlTraceW(
            handle,
            PCWSTR(name.as_ptr()),
            buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES,
            windows::Win32::System::Diagnostics::Etw::EVENT_TRACE_CONTROL_STOP,
        );
    }
}
