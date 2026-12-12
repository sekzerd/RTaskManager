//! Windows integration: service control, startup entries, TCP/UDP connections
//! and a few process actions. Everything degrades gracefully (returns an error
//! string) so the UI can surface it without panicking.

#![allow(unsafe_op_in_unsafe_fn)]

use std::sync::OnceLock;

#[derive(Clone, Debug, Default)]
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

#[derive(Clone, Debug, Default)]
pub struct SessionInfo {
    pub id: u32,
    pub user: String,
    pub client: String,
    /// English source key for the connection state.
    pub state: String,
}

#[derive(Clone, Debug, Default)]
pub struct GpuAdapter {
    pub name: String,
    pub driver: String,
    pub memory: u64,
}

/// Extra per-process facts that sysinfo does not expose.
#[derive(Clone, Debug, Default)]
pub struct ProcExtra {
    pub private_ws: u64,
    pub handles: u32,
}

#[derive(Clone, Debug, Default)]
pub struct StartupItem {
    pub name: String,
    pub command: String,
    pub publisher: String,
    pub location: String,
    pub enabled: bool,
    /// Where the value lives, so toggling hits the same hive.
    pub hive_user: bool,
    pub approved_key: String,
}

#[derive(Clone, Debug, Default)]
pub struct ConnInfo {
    pub protocol: String,
    pub local: String,
    pub remote: String,
    pub state: String,
    pub pid: u32,
    pub process: String,
}

// ---------------------------------------------------------------------------
// Services
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn list_services() -> Vec<ServiceItem> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::*;

    let mut out = Vec::new();
    unsafe {
        let scm = match OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) {
            Ok(h) => h,
            Err(_) => return out,
        };

        let mut bytes_needed = 0u32;
        let mut returned = 0u32;
        let mut resume: u32 = 0;
        let mut buffer: Vec<u8> = vec![0; 256 * 1024];

        if EnumServicesStatusExW(
            scm,
            SC_ENUM_PROCESS_INFO,
            SERVICE_WIN32,
            SERVICE_STATE_ALL,
            Some(buffer.as_mut_slice()),
            &mut bytes_needed,
            &mut returned,
            Some(&mut resume),
            PCWSTR::null(),
        )
        .is_err()
        {
            let _ = CloseServiceHandle(scm);
            return out;
        }

        let items = std::slice::from_raw_parts(
            buffer.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW,
            returned as usize,
        );

        for item in items {
            let name = item.lpServiceName.to_string().unwrap_or_default();
            let display = item.lpDisplayName.to_string().unwrap_or_default();
            let status = item.ServiceStatusProcess;
            let running = status.dwCurrentState == SERVICE_RUNNING;
            let (start_type, description, group) =
                query_config(scm, &name).unwrap_or_default();
            out.push(ServiceItem {
                name,
                description,
                group,
                display,
                status: service_state_label(status.dwCurrentState).to_string(),
                start_type,
                pid: status.dwProcessId,
                running,
            });
        }
        let _ = CloseServiceHandle(scm);
    }
    out.sort_by(|a, b| a.display.to_lowercase().cmp(&b.display.to_lowercase()));
    out
}

#[cfg(windows)]
fn service_state_label(state: windows::Win32::System::Services::SERVICE_STATUS_CURRENT_STATE) -> &'static str {
    use windows::Win32::System::Services::*;
    // English source keys; the page translates them for display.
    if state == SERVICE_RUNNING {
        "Running"
    } else if state == SERVICE_STOPPED {
        "Stopped"
    } else if state == SERVICE_PAUSED {
        "Paused"
    } else if state == SERVICE_START_PENDING {
        "Starting"
    } else if state == SERVICE_STOP_PENDING {
        "Stopping"
    } else if state == SERVICE_CONTINUE_PENDING {
        "Continuing"
    } else if state == SERVICE_PAUSE_PENDING {
        "Pausing"
    } else {
        "Unknown"
    }
}

#[cfg(windows)]
unsafe fn query_config(
    scm: windows::Win32::System::Services::SC_HANDLE,
    name: &str,
) -> Option<(String, String, String)> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::*;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = OpenServiceW(scm, PCWSTR(wide.as_ptr()), SERVICE_QUERY_CONFIG).ok()?;
    let mut needed = 0u32;
    let mut buf = [0u8; 8192];
    let ok = QueryServiceConfigW(
        handle,
        Some(buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
        buf.len() as u32,
        &mut needed,
    );
    let result = if ok.is_ok() {
        let cfg = &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW);
        let start_type = match cfg.dwStartType {
            SERVICE_AUTO_START => "Automatic",
            SERVICE_DEMAND_START => "Manual",
            SERVICE_DISABLED => "Disabled",
            SERVICE_BOOT_START => "Boot",
            SERVICE_SYSTEM_START => "System",
            _ => "Unknown",
        }
        .to_string();
        let group = pwstr_to_string(cfg.lpLoadOrderGroup);

        // The description only comes from QueryServiceConfig2; the plain
        // QUERY_SERVICE_CONFIGW has no field for it.
        let mut description = String::new();
        let mut desc_buf = [0u8; 4096];
        let mut needed2 = 0u32;
        if QueryServiceConfig2W(
            handle,
            SERVICE_CONFIG_DESCRIPTION,
            Some(&mut desc_buf),
            &mut needed2,
        )
        .is_ok()
        {
            let desc = &*(desc_buf.as_ptr() as *const SERVICE_DESCRIPTIONW);
            description = pwstr_to_string(desc.lpDescription);
        }
        Some((start_type, description, group))
    } else {
        None
    };
    let _ = CloseServiceHandle(handle);
    result
}

#[cfg(windows)]
pub fn service_control(name: &str, start: bool) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::*;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
            .map_err(|e| crate::i18n::tr_args("Failed to open the service manager: {}", &[&e.to_string()]))?;
        let access = if start {
            SERVICE_START
        } else {
            SERVICE_STOP | SERVICE_QUERY_STATUS
        };
        let handle = OpenServiceW(scm, PCWSTR(wide.as_ptr()), access)
            .map_err(|e| crate::i18n::tr_args("Failed to open the service: {}", &[&e.to_string()]))?;
        let res = if start {
            StartServiceW(handle, None)
                .map_err(|e| crate::i18n::tr_args("Failed to start the service: {}", &[&e.to_string()]))
        } else {
            let mut status = SERVICE_STATUS::default();
            ControlService(handle, SERVICE_CONTROL_STOP, &mut status).map_err(|e| {
                crate::i18n::tr_args(
                    "Failed to stop the service (access may be denied): {}",
                    &[&e.to_string()],
                )
            })
        };
        let _ = CloseServiceHandle(handle);
        let _ = CloseServiceHandle(scm);
        res
    }
}

// ---------------------------------------------------------------------------
// Startup entries (Run keys + StartupApproved)
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn list_startup() -> Vec<StartupItem> {
    use winreg::enums::*;
    use winreg::types::FromRegValue;
    use winreg::RegKey;

    let mut out = Vec::new();
    let sources: [(bool, &str, &str); 3] = [
        (
            true,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            r"HKU\S-1-5-21\Software\Microsoft\Windows\CurrentVersion\Run",
        ),
        (
            false,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
        ),
        (
            false,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
        ),
    ];

    for (user, path, label) in sources {
        let root = if user {
            RegKey::predef(HKEY_CURRENT_USER)
        } else {
            RegKey::predef(HKEY_LOCAL_MACHINE)
        };
        let Ok(key) = root.open_subkey_with_flags(path, KEY_READ) else {
            continue;
        };
        let approved_path = if user {
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run".to_string()
        } else {
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run".to_string()
        };
        let approved = root
            .open_subkey_with_flags(&approved_path, KEY_READ)
            .ok();

        for (name, value) in key.enum_values().flatten() {
            let command = String::from_reg_value(&value)
                .unwrap_or_else(|_| String::from_utf8_lossy(&value.bytes).to_string());
            let enabled = approved
                .as_ref()
                .and_then(|k| k.get_raw_value(&name).ok())
                .map(|v| v.bytes.first().map(|b| *b & 1 == 0).unwrap_or(true))
                .unwrap_or(true);
            out.push(StartupItem {
                name,
                publisher: exe_from_command(&command)
                    .map(|e| file_publisher(&e))
                    .unwrap_or_default(),
                command,
                location: label.to_string(),
                enabled,
                hive_user: user,
                approved_key: approved_path.clone(),
            });
        }
    }
    out.sort_by(|a, b| b.enabled.cmp(&a.enabled).then(a.name.cmp(&b.name)));
    out
}

#[cfg(windows)]
pub fn set_startup_enabled(item: &StartupItem, enabled: bool) -> Result<(), String> {
    use winreg::enums::*;
    use winreg::RegKey;
    use winreg::RegValue;

    let root = if item.hive_user {
        RegKey::predef(HKEY_CURRENT_USER)
    } else {
        RegKey::predef(HKEY_LOCAL_MACHINE)
    };
    let key = root
        .create_subkey(&item.approved_key)
        .map_err(|e| {
            crate::i18n::tr_args("Failed to write the startup item state: {}", &[&e.to_string()])
        })?
        .0;

    // 12-byte StartupApproved blob: 4-byte state + 8-byte FILETIME.
    let mut bytes = vec![0u8; 12];
    bytes[0] = if enabled { 0x02 } else { 0x03 };
    if !enabled {
        bytes[4] = 0x01; // arbitrary non-zero timestamp marks the disable event
    }
    key.set_raw_value(&item.name, &RegValue {
        bytes: bytes.into(),
        vtype: REG_BINARY,
    })
    .map_err(|e| crate::i18n::tr_args("Failed to write the registry value: {}", &[&e.to_string()]))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Connections
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn list_connections() -> Vec<ConnInfo> {
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::Networking::WinSock::AF_INET;

    let mut out = Vec::new();
    let af = AF_INET.0 as u32;
    unsafe {
        // TCP endpoints.
        let mut size = 0u32;
        let _ = GetExtendedTcpTable(
            None,
            &mut size,
            false,
            af,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            if GetExtendedTcpTable(
                Some(buf.as_mut_ptr() as *mut _),
                &mut size,
                false,
                af,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            ) == 0
            {
                let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(
                    table.table.as_ptr(),
                    table.dwNumEntries as usize,
                );
                for row in rows {
                    out.push(ConnInfo {
                        protocol: "TCP".into(),
                        local: format_ip(row.dwLocalAddr, row.dwLocalPort),
                        remote: if row.dwRemoteAddr == 0 {
                            "*".into()
                        } else {
                            format_ip(row.dwRemoteAddr, row.dwRemotePort)
                        },
                        state: tcp_state(row.dwState),
                        pid: row.dwOwningPid,
                        process: String::new(),
                    });
                }
            }
        }

        // UDP listeners.
        let mut size = 0u32;
        let _ = GetExtendedUdpTable(
            None,
            &mut size,
            false,
            af,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            if GetExtendedUdpTable(
                Some(buf.as_mut_ptr() as *mut _),
                &mut size,
                false,
                af,
                UDP_TABLE_OWNER_PID,
                0,
            ) == 0
            {
                let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(
                    table.table.as_ptr(),
                    table.dwNumEntries as usize,
                );
                for row in rows {
                    out.push(ConnInfo {
                        protocol: "UDP".into(),
                        local: format_ip(row.dwLocalAddr, row.dwLocalPort),
                        remote: "*".into(),
                        state: "Listen".into(),
                        pid: row.dwOwningPid,
                        process: String::new(),
                    });
                }
            }
        }
    }
    out
}

#[cfg(windows)]
fn format_ip(addr: u32, port: u32) -> String {
    let ip = std::net::Ipv4Addr::from(u32::from_be(addr));
    let port = u16::from_be((port & 0xFFFF) as u16);
    format!("{ip}:{port}")
}

#[cfg(windows)]
fn tcp_state(state: u32) -> String {
    // English source keys; the connections page translates them for display.
    match state {
        1 => "Closed",
        2 => "Listen",
        3 => "SYN sent",
        4 => "SYN received",
        5 => "Established",
        6 => "FIN wait 1",
        7 => "FIN wait 2",
        8 => "Close wait",
        9 => "Closing",
        10 => "Last ack",
        11 => "Time wait",
        12 => "Delete TCB",
        _ => "Unknown",
    }
    .to_string()
}

// ---------------------------------------------------------------------------
// Process actions
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub fn terminate_process(pid: u32) -> Result<(), String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, false, pid).map_err(|e| {
            crate::i18n::tr_args(
                "Cannot open process (PID {}): {}",
                &[&pid.to_string(), &e.to_string()],
            )
        })?;
        let res = TerminateProcess(handle, 1).map_err(|e| {
            crate::i18n::tr_args("Failed to terminate the process: {}", &[&e.to_string()])
        });
        let _ = CloseHandle(handle);
        res
    }
}

#[cfg(windows)]
pub fn open_file_location(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err(crate::i18n::tr("This process has no executable path").to_owned());
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{path}"))
        .spawn()
        .map_err(|e| {
            crate::i18n::tr_args("Cannot open File Explorer: {}", &[&e.to_string()])
        })?;
    Ok(())
}

pub fn run_new_task(command: &str) -> Result<(), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err(crate::i18n::tr("Enter the command to run").to_owned());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("cmd.exe")
            .arg("/C")
            .arg("start")
            .arg("")
            .arg(command)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| crate::i18n::tr_args("Failed to launch: {}", &[&e.to_string()]))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(crate::i18n::tr("Windows is required").to_owned())
    }
}


// ---------------------------------------------------------------------------
// Window ownership, efficiency mode and icon extraction
// ---------------------------------------------------------------------------

/// PIDs that own at least one visible, titled top-level window. These are the
/// "app" rows in the process list; everything else is a background process.
#[cfg(windows)]
pub fn window_owners() -> std::collections::HashSet<u32> {
    use std::collections::HashSet;
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible,
    };

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongW, GWL_EXSTYLE, WS_EX_TOOLWINDOW};

        let set = &mut *(lparam.0 as *mut HashSet<u32>);
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) <= 1 {
            return BOOL(1);
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 {
            set.insert(pid);
        }
        BOOL(1)
    }

    let mut set = HashSet::new();
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut set as *mut _ as isize));
    }
    set
}

/// Whether the process is in Windows' efficiency mode (EcoQoS execution speed).
#[cfg(windows)]
pub fn efficiency_mode(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        GetProcessInformation, OpenProcess, ProcessPowerThrottling,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        let ok = GetProcessInformation(
            handle,
            ProcessPowerThrottling,
            &mut state as *mut _ as *mut _,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        ok && state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0
    }
}

#[cfg(windows)]
const PROCESS_POWER_THROTTLING_CURRENT_VERSION: u32 = 1;

/// Turn Windows' efficiency mode (EcoQoS execution speed) on or off for a
/// process. Only processes owned by the same user can be changed without
/// elevation; anything else comes back as an access-denied error.
#[cfg(windows)]
pub fn set_efficiency(pid: u32, on: bool) -> Result<(), String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, ProcessPowerThrottling, SetProcessInformation,
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(
            PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        )
        .map_err(|e| {
            crate::i18n::tr_args(
                "Cannot open process (PID {}): {}",
                &[&pid.to_string(), &e.to_string()],
            )
        })?;
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: if on {
                PROCESS_POWER_THROTTLING_EXECUTION_SPEED
            } else {
                0
            },
        };
        let res = SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            &state as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .map_err(|e| {
            crate::i18n::tr_args(
                "Efficiency mode is not supported for this process: {}",
                &[&e.to_string()],
            )
        });
        let _ = CloseHandle(handle);
        res
    }
}

/// Open the default browser on a web search for the process name, matching
/// Task Manager's "Search online".
#[cfg(windows)]
pub fn search_online(name: &str) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let mut encoded = String::with_capacity(name.len());
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    let url = HSTRING::from(format!("https://www.bing.com/search?q={encoded}"));
    let verb = HSTRING::from("open");
    unsafe {
        let result = ShellExecuteW(None, &verb, &url, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
        if result.0 as usize <= 32 {
            return Err(crate::i18n::tr("Cannot open the browser").to_owned());
        }
    }
    Ok(())
}

/// Show the Explorer "Properties" sheet for an executable.
#[cfg(windows)]
pub fn show_properties(path: &str) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    if path.is_empty() {
        return Err(crate::i18n::tr("This process has no executable path").to_owned());
    }
    let file = HSTRING::from(path);
    let verb = HSTRING::from("properties");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info)
            .map_err(|e| crate::i18n::tr_args("Cannot show properties: {}", &[&e.to_string()]))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Topmost window and minidumps
// ---------------------------------------------------------------------------

/// The window a process shows in the task bar: its largest visible, titled
/// top-level window, skipping tool windows and cloaked shells with the same
/// filter `window_owners` applies, so both agree on which rows are apps.
#[cfg(windows)]
pub fn main_window(pid: u32) -> Option<windows::Win32::Foundation::HWND> {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId,
        IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    struct Search {
        pid: u32,
        best: Option<(HWND, i64)>,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam.0 as *mut Search);
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) <= 1 {
            return BOOL(1);
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut _ as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return BOOL(1);
        }
        let mut owner = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        if owner != search.pid {
            return BOOL(1);
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return BOOL(1);
        }
        let area = (rect.right - rect.left) as i64 * (rect.bottom - rect.top) as i64;
        if search.best.is_none_or(|(_, best)| area > best) {
            search.best = Some((hwnd, area));
        }
        BOOL(1)
    }

    let mut search = Search { pid, best: None };
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut search as *mut _ as isize));
    }
    search.best.map(|(hwnd, _)| hwnd)
}

/// Whether the process's main window is pinned above other windows.
#[cfg(windows)]
pub fn window_is_topmost(pid: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongW, GWL_EXSTYLE, WS_EX_TOPMOST};

    let Some(hwnd) = main_window(pid) else {
        return false;
    };
    unsafe { (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST.0 != 0 }
}

/// Pin the process's main window above the others, or release it again.
#[cfg(windows)]
pub fn set_window_topmost(pid: u32, on: bool) -> Result<(), String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    };

    let hwnd = main_window(pid)
        .ok_or_else(|| crate::i18n::tr("This process has no window").to_owned())?;
    unsafe {
        SetWindowPos(
            hwnd,
            Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
        .map_err(|e| crate::i18n::tr_args("Cannot change the window: {}", &[&e.to_string()]))
    }
}

/// Write a minidump of the process into the temp directory, the way Task
/// Manager's "Create dump file" does, and return the file path.
#[cfg(windows)]
pub fn create_dump(pid: u32, name: &str) -> Result<std::path::PathBuf, String> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE,
    };
    use windows::Win32::System::Diagnostics::Debug::{MiniDumpNormal, MiniDumpWriteDump};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
    };

    // Task Manager drops `<exe> (PID).DMP` in %TEMP%; invalid path characters
    // in a process name must not break the write.
    let stem: String = crate::sampler::strip_exe_suffix(name)
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let path = std::env::temp_dir().join(format!("{stem} ({pid}).DMP"));
    let wide = HSTRING::from(path.as_os_str());

    unsafe {
        let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid)
            .map_err(|e| {
                crate::i18n::tr_args(
                    "Cannot open process (PID {}): {}",
                    &[&pid.to_string(), &e.to_string()],
                )
            })?;
        let file = CreateFileW(
            &wide,
            GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .map_err(|e| {
            crate::i18n::tr_args("Cannot write the dump file: {}", &[&e.to_string()])
        })?;
        let result = MiniDumpWriteDump(
            process,
            pid,
            file,
            MiniDumpNormal,
            None,
            None,
            None,
        );
        let _ = CloseHandle(file);
        let _ = CloseHandle(process);
        result.map_err(|e| {
            crate::i18n::tr_args("Cannot create a dump file: {}", &[&e.to_string()])
        })?;
    }
    Ok(path)
}

#[cfg(not(windows))]
pub fn main_window(_pid: u32) -> Option<()> {
    None
}

#[cfg(not(windows))]
pub fn window_is_topmost(_pid: u32) -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_window_topmost(_pid: u32, _on: bool) -> Result<(), String> {
    Err(crate::i18n::tr("Windows is required").to_owned())
}

#[cfg(not(windows))]
pub fn create_dump(_pid: u32, _name: &str) -> Result<std::path::PathBuf, String> {
    Err(crate::i18n::tr("Windows is required").to_owned())
}


/// Extract the shell icon of an executable as RGBA pixels.
#[cfg(windows)]
pub fn icon_rgba(exe: &str) -> Option<(u32, u32, Vec<u8>)> {
    use std::mem::size_of;

    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP,
        BITMAPINFOHEADER, DIB_RGB_COLORS,
    };
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    if exe.is_empty() || !std::path::Path::new(exe).exists() {
        return None;
    }
    unsafe {
        let wide: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
        let mut info = SHFILEINFOW::default();
        let result = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            Default::default(),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if result == 0 || info.hIcon.is_invalid() {
            return None;
        }
        let hicon = info.hIcon;

        let mut icon_info = ICONINFO::default();
        let got = GetIconInfo(hicon, &mut icon_info).is_ok();
        let _ = DestroyIcon(hicon);
        if !got {
            return None;
        }

        let mut bmp = BITMAP::default();
        if GetObjectW(
            icon_info.hbmColor.into(),
            size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut _),
        ) == 0
        {
            let _ = DeleteObject(icon_info.hbmColor.into());
            let _ = DeleteObject(icon_info.hbmMask.into());
            return None;
        }
        let (w, h) = (bmp.bmWidth as u32, bmp.bmHeight as u32);
        if w == 0 || h == 0 || w > 256 || h > 256 {
            let _ = DeleteObject(icon_info.hbmColor.into());
            let _ = DeleteObject(icon_info.hbmMask.into());
            return None;
        }

        let hdc = CreateCompatibleDC(None);
        let mut bi = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let lines = GetDIBits(
            hdc,
            icon_info.hbmColor,
            0,
            h,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bi as *mut _ as *mut _,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        let _ = DeleteObject(icon_info.hbmColor.into());
        let _ = DeleteObject(icon_info.hbmMask.into());
        if lines == 0 {
            return None;
        }

        // gpui's RenderImage expects BGRA, which is exactly what GetDIBits
        // returns for a 32bpp top-down bitmap: do not swap channels here.
        let mut has_alpha = false;
        for px in buf.chunks_exact_mut(4) {
            if px[3] != 0 {
                has_alpha = true;
            }
        }
        if !has_alpha {
            for px in buf.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        if std::env::var_os("RTM_ICON_DUMP").is_some() {
            let _ = image::save_buffer(
                std::env::temp_dir().join("rtm_icon_dump.png"),
                &buf,
                w,
                h,
                image::ColorType::Rgba8,
            );
        }
        Some((w, h, buf))
    }
}

/// Host processes whose windows never represent a user-facing application.
pub fn is_host_process(name: &str) -> bool {
    const HOSTS: &[&str] = &[
        "conhost.exe",
        "openconsole.exe",
        "csrss.exe",
        "dwm.exe",
        "wininit.exe",
        "winlogon.exe",
        "services.exe",
        "smss.exe",
        "lsass.exe",
        "fontdrvhost.exe",
        "runtimebroker.exe",
        "searchprotocolhost.exe",
        "searchexperiencehost.exe",
        "dllhost.exe",
        "sihost.exe",
        "taskhostw.exe",
        "ctfmon.exe",
        "textinputhost.exe",
        "applicationframehost.exe",
        "wmiprvse.exe",
    ];
    HOSTS.contains(&name.to_lowercase().as_str())
}

/// Number of threads per process, from a ToolHelp thread snapshot.
#[cfg(windows)]
pub fn thread_counts() -> std::collections::HashMap<u32, usize> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    let mut map = std::collections::HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) else {
            return map;
        };
        let mut entry = THREADENTRY32 {
            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        if Thread32First(snapshot, &mut entry).is_ok() {
            loop {
                *map.entry(entry.th32OwnerProcessID).or_insert(0usize) += 1;
                entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
                if Thread32Next(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = windows::Win32::Foundation::CloseHandle(snapshot);
    }
    map
}

/// Private working-set bytes, handle count and session id per pid. The private
/// working set is the metric Task Manager shows in its memory column; it lives
/// in SYSTEM_PROCESS_INFORMATION.WorkingSetPrivateSize, which the windows
/// bindings fold into `Reserved1` (offset 8 of each entry).
#[cfg(windows)]
pub fn process_extras() -> std::collections::HashMap<u32, ProcExtra> {
    use windows::Wdk::System::SystemInformation::{
        NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS,
    };
    use windows::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

    let mut map = std::collections::HashMap::new();
    let mut size: u32 = 1 << 20;
    unsafe {
        loop {
            let mut buf = vec![0u8; size as usize];
            let mut needed: u32 = 0;
            let status = NtQuerySystemInformation(
                SYSTEM_INFORMATION_CLASS(5), // SystemProcessInformation
                buf.as_mut_ptr() as *mut _,
                size,
                &mut needed,
            );
            if status.0 < 0 {
                if needed > size && needed < (64 << 20) {
                    size = needed + 64 * 1024;
                    continue;
                }
                return map;
            }

            let mut offset = 0usize;
            loop {
                let entry = buf.as_ptr().add(offset) as *const SYSTEM_PROCESS_INFORMATION;
                let info = &*entry;
                let pid = info.UniqueProcessId.0 as u32;
                let private_ws = *(buf.as_ptr().add(offset + 8) as *const u64);
                map.insert(
                    pid,
                    ProcExtra {
                        private_ws,
                        handles: info.HandleCount,
                    },
                );
                if info.NextEntryOffset == 0 {
                    break;
                }
                offset += info.NextEntryOffset as usize;
                if offset >= buf.len() {
                    break;
                }
            }
            return map;
        }
    }
}

/// Logged-on Windows sessions (Users page).
#[cfg(windows)]
pub fn list_sessions() -> Vec<SessionInfo> {
    use windows::Win32::System::RemoteDesktop::{
        WTSEnumerateSessionsW, WTSFreeMemory, WTSQuerySessionInformationW, WTS_CURRENT_SERVER_HANDLE,
        WTSClientName, WTSConnectState, WTSUserName, WTS_SESSION_INFOW,
    };

    let mut out = Vec::new();
    let mut sessions: *mut WTS_SESSION_INFOW = std::ptr::null_mut();
    let mut count = 0u32;
    unsafe {
        if WTSEnumerateSessionsW(Some(WTS_CURRENT_SERVER_HANDLE), 0, 1, &mut sessions, &mut count).is_err() {
            return out;
        }
        let items = std::slice::from_raw_parts(sessions, count as usize);
        for item in items {
            let mut state = 0u32;
            let mut bytes = 0u32;
            let mut buffer = windows::core::PWSTR::null();
            let query_string = |class| -> String {
                let mut ptr = windows::core::PWSTR::null();
                let mut len = 0u32;
                if WTSQuerySessionInformationW(
                    Some(WTS_CURRENT_SERVER_HANDLE),
                    item.SessionId,
                    class,
                    &mut ptr,
                    &mut len,
                )
                .is_ok()
                    && !ptr.is_null()
                {
                    let value = ptr.to_string().unwrap_or_default();
                    WTSFreeMemory(ptr.0 as *mut _);
                    value
                } else {
                    String::new()
                }
            };
            let user = query_string(WTSUserName);
            let client = query_string(WTSClientName);
            if WTSQuerySessionInformationW(
                Some(WTS_CURRENT_SERVER_HANDLE),
                item.SessionId,
                WTSConnectState,
                &mut buffer,
                &mut bytes,
            )
            .is_ok()
                && !buffer.is_null()
            {
                state = *(buffer.0 as *const u32);
                WTSFreeMemory(buffer.0 as *mut _);
            }
            out.push(SessionInfo {
                id: item.SessionId,
                user,
                client,
                state: session_state_label(state).to_string(),
            });
        }
        WTSFreeMemory(sessions as *mut _);
    }
    out.sort_by_key(|s| s.id);
    out
}

#[cfg(windows)]
fn session_state_label(state: u32) -> &'static str {
    // English source keys; the Users page translates them.
    match state {
        0 => "Active",
        1 => "Connected",
        2 => "Connect query",
        3 => "Shadowing",
        4 => "Disconnected",
        5 => "Idle",
        6 => "Listening",
        7 => "Reset",
        8 => "Down",
        9 => "Initializing",
        _ => "Unknown",
    }
}

/// GPU adapters (name, driver version, dedicated memory) from the display
/// class registry key, ordered by dedicated memory so the discrete adapter
/// comes first.
#[cfg(windows)]
/// The WTS session this process itself runs in (used to guard logoff).
pub fn current_session_id() -> u32 {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    let mut id = 0u32;
    unsafe {
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut id);
    }
    id
}

/// Disconnect a remote-desktop session without ending its processes.
pub fn disconnect_session(session_id: u32) -> Result<(), String> {
    use windows::Win32::System::RemoteDesktop::{
        WTSDisconnectSession, WTS_CURRENT_SERVER_HANDLE,
    };
    unsafe { WTSDisconnectSession(Some(WTS_CURRENT_SERVER_HANDLE), session_id, false) }
        .map_err(|e| e.to_string())
}

/// Sign a session off (ends every process in it).
pub fn logoff_session(session_id: u32) -> Result<(), String> {
    use windows::Win32::System::RemoteDesktop::{WTSLogoffSession, WTS_CURRENT_SERVER_HANDLE};
    unsafe { WTSLogoffSession(Some(WTS_CURRENT_SERVER_HANDLE), session_id, false) }
        .map_err(|e| e.to_string())
}

pub fn gpu_adapters() -> Vec<GpuAdapter> {
    use winreg::enums::*;
    use winreg::RegKey;

    let mut out = Vec::new();
    let Ok(class) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
        KEY_READ,
    ) else {
        return out;
    };
    for index in class.enum_keys().flatten() {
        if index.len() != 4 || !index.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(key) = class.open_subkey_with_flags(&index, KEY_READ) else {
            continue;
        };
        let name: String = key.get_value("DriverDesc").unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        out.push(GpuAdapter {
            name,
            driver: key.get_value("DriverVersion").unwrap_or_default(),
            memory: key.get_value("HardwareInformation.qwMemorySize").unwrap_or(0),
        });
    }
    out.sort_by(|a, b| b.memory.cmp(&a.memory));
    out
}

/// `PWSTR::to_string` dereferences the pointer; service config pointers can be
/// null (no load-order group, no description), so guard before reading.
fn pwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        unsafe { ptr.to_string() }.unwrap_or_default()
    }
}

/// First executable path in a Run-key command line.
pub fn exe_from_command(command: &str) -> Option<String> {
    let expanded = expand_env(command);
    let trimmed = expanded.trim();
    let path = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next().unwrap_or("")
    } else {
        trimmed.split_whitespace().next().unwrap_or("")
    };
    if path.is_empty() {
        None
    } else {
        Some(path.to_string())
    }
}

/// CompanyName from the executable's version resource, empty when absent.
#[cfg(windows)]
pub fn file_publisher(exe: &str) -> String {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };

    if exe.is_empty() || !std::path::Path::new(exe).exists() {
        return String::new();
    }
    let wide: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None::<*mut u32>);
        if size == 0 {
            return String::new();
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(PCWSTR(wide.as_ptr()), Some(0), size, data.as_mut_ptr() as *mut _).is_err() {
            return String::new();
        }

        let mut lang: u16 = 0x0409;
        let mut codepage: u16 = 0x04b0;
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        let translation: Vec<u16> = "\\VarFileInfo\\Translation"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        if VerQueryValueW(
            data.as_ptr() as *const _,
            PCWSTR(translation.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            && !ptr.is_null()
            && len >= 4
        {
            let values = std::slice::from_raw_parts(ptr as *const u16, 2);
            lang = values[0];
            codepage = values[1];
        }

        let key = format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\CompanyName");
        let key: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
        let mut value_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut value_len: u32 = 0;
        if VerQueryValueW(
            data.as_ptr() as *const _,
            PCWSTR(key.as_ptr()),
            &mut value_ptr,
            &mut value_len,
        )
        .as_bool()
            && !value_ptr.is_null()
            && value_len > 1
        {
            let slice = std::slice::from_raw_parts(value_ptr as *const u16, value_len as usize);
            let end = slice.iter().position(|c| *c == 0).unwrap_or(slice.len());
            return String::from_utf16_lossy(&slice[..end]).trim().to_string();
        }
    }
    String::new()
}

#[cfg(not(windows))]
pub fn file_publisher(_exe: &str) -> String {
    String::new()
}

/// Convert an NT device path (`\Device\HarddiskVolume3\...`) to a drive path.
#[cfg(windows)]
pub fn nt_path_to_win(path: &str) -> String {
    use windows::core::PCWSTR;

    if !path.starts_with(r"\Device\") {
        return path.to_string();
    }
    static MAP: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut out = Vec::new();
        unsafe {
            for letter in b'A'..=b'Z' {
                let drive = format!("{}:", letter as char);
                let wide: Vec<u16> = drive.encode_utf16().chain(std::iter::once(0)).collect();
                let mut target = [0u16; 1024];
                let len = windows::Win32::Storage::FileSystem::QueryDosDeviceW(
                    PCWSTR(wide.as_ptr()),
                    Some(&mut target),
                );
                if len == 0 {
                    continue;
                }
                let device = String::from_utf16_lossy(&target[..len as usize]);
                out.push((device, drive));
            }
        }
        out
    });
    for (device, drive) in map {
        if let Some(rest) = path.strip_prefix(device.as_str()) {
            return format!("{drive}{rest}");
        }
    }
    path.to_string()
}

#[cfg(not(windows))]
pub fn nt_path_to_win(path: &str) -> String {
    path.to_string()
}

pub fn expand_env(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(value) => out.push_str(&value),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------
// Update check, Task Manager replacement and shell helpers
// ---------------------------------------------------------------------------

/// GitHub release feed the updater reads (`latest.yml` is generated by the
/// release workflow next to the executable).
pub const LATEST_YML_URL: &str =
    "https://github.com/sekzerd/RTaskManager/releases/latest/download/latest.yml";
pub const RELEASES_URL: &str = "https://github.com/sekzerd/RTaskManager/releases";
/// Fallback when the release predates the generated manifest.
pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/sekzerd/RTaskManager/releases/latest";

/// Open something with the shell (URL, folder, executable).
pub fn open_url(target: &str) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let verb = HSTRING::from("open");
    let url = HSTRING::from(target);
    let result = unsafe {
        ShellExecuteW(
            None,
            &verb,
            &url,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        return Err(crate::i18n::tr("Cannot open the browser").to_string());
    }
    Ok(())
}

/// The per-user WinINET proxy (`ProxyEnable` / `ProxyServer`), normalised to a
/// URL curl accepts. Many machines need it to reach github.com at all.
fn system_proxy() -> Option<String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled == 0 {
        return None;
    }
    let server: String = key.get_value("ProxyServer").ok()?;
    let server = server.trim();
    if server.is_empty() {
        return None;
    }
    let entry = server
        .split(';')
        .find_map(|part| part.trim().strip_prefix("https="))
        .or_else(|| server.split(';').find_map(|part| part.trim().strip_prefix("http=")))
        .unwrap_or(server);
    Some(if entry.contains("://") {
        entry.to_string()
    } else {
        format!("http://{entry}")
    })
}

/// Download a small text file (the release manifest). `curl.exe` ships with
/// Windows 11 and keeps us free of a TLS stack just for one GET.
pub fn fetch_text(url: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let proxy = system_proxy();
        let mut command = std::process::Command::new("curl.exe");
        command.args(["-fsSL", "--max-time", "20"]);
        if let Some(proxy) = proxy {
            // curl ignores the WinINET proxy by itself; without this the check
            // fails on machines that only reach GitHub through a local proxy.
            command.args(["--proxy", &proxy]);
        }
        let output = command
            .arg(url)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| {
                crate::i18n::tr_args("Update check failed: {}", &[&e.to_string()])
            })?;
        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let error = if error.is_empty() {
                format!("HTTP {}", output.status)
            } else {
                error
            };
            return Err(crate::i18n::tr_args("Update check failed: {}", &[&error]));
        }
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("unsupported".to_string())
    }
}

/// Pull `version:` out of the electron-updater style `latest.yml`.
pub fn parse_latest_version(text: &str) -> Result<String, String> {
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if let Some(value) = line.strip_prefix("version:") {
            let value = value.trim().trim_matches(|c| c == '\'' || c == '"');
            if !value.is_empty() {
                return Ok(value.to_string());
            }
        }
    }
    Err(crate::i18n::tr_args(
        "Update check failed: {}",
        &["latest.yml: missing version"],
    ))
}

/// Read `"tag_name": "v0.1.0"` out of the GitHub release JSON.
pub fn parse_tag_name(json: &str) -> Result<String, String> {
    let Some(start) = json.find("\"tag_name\"") else {
        return Err(crate::i18n::tr_args(
            "Update check failed: {}",
            &["release response has no tag_name"],
        ));
    };
    let rest = &json[start + "\"tag_name\"".len()..];
    let Some(colon) = rest.find(':') else {
        return Err("missing ':'".to_string());
    };
    let rest = rest[colon + 1..].trim_start();
    let rest = rest.strip_prefix('"').ok_or("tag_name is not a string")?;
    let end = rest.find('"').ok_or("unterminated tag_name")?;
    let tag = rest[..end].trim();
    if tag.is_empty() {
        return Err("empty tag_name".to_string());
    }
    Ok(tag.trim_start_matches(['v', 'V']).to_string())
}

/// Version advertised by the latest release: `latest.yml` first, the release
/// API as a fallback for releases published before the manifest existed.
pub fn fetch_latest_version() -> Result<String, String> {
    match fetch_text(LATEST_YML_URL).and_then(|text| parse_latest_version(&text)) {
        Ok(version) => Ok(version),
        Err(manifest_error) => fetch_text(LATEST_RELEASE_API_URL)
            .and_then(|json| parse_tag_name(&json))
            .map_err(|_| manifest_error),
    }
}

/// Whether `remote` is a newer dotted version than `current`.
/// Download the release executable for `version`, swap it in for the running
/// binary and start it. Windows allows renaming a running exe, so the running
/// file is moved aside before the new one takes its place.
pub fn install_update(version: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let url = format!(
        "https://github.com/sekzerd/RTaskManager/releases/latest/download/RTaskManager-v{version}.exe"
    );
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "LOCALAPPDATA is not set".to_string())?
        .join("RTaskManager")
        .join("update");
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let download = base.join("rtaskmanager-new.exe");
    let _ = std::fs::remove_file(&download);

    let mut command = std::process::Command::new("curl.exe");
    command.args(["-fL", "--max-time", "300", "--silent", "--show-error", "-o"]);
    command.arg(&download).arg(&url);
    if let Some(proxy) = system_proxy() {
        command.args(["--proxy", &proxy]);
    }
    let output = command
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if error.is_empty() {
            format!("HTTP {}", output.status)
        } else {
            error
        });
    }
    let size = std::fs::metadata(&download).map(|m| m.len()).unwrap_or(0);
    if size < 1_000_000 {
        return Err(format!("downloaded file is too small ({size} bytes)"));
    }

    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let backup = current.with_extension("old.exe");
    let _ = std::fs::remove_file(&backup);
    std::fs::rename(&current, &backup).map_err(|e| format!("rename current exe: {e}"))?;
    if let Err(error) = std::fs::copy(&download, &current) {
        let _ = std::fs::rename(&backup, &current);
        return Err(format!("replace exe: {error}"));
    }
    std::process::Command::new(&current)
        .spawn()
        .map_err(|e| format!("start updated exe: {e}"))?;
    Ok(())
}

pub fn version_is_newer(remote: &str, current: &str) -> bool {
    fn parts(version: &str) -> Vec<u64> {
        version
            .trim_start_matches(['v', 'V'])
            .split('.')
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0)
            })
            .collect()
    }
    let remote = parts(remote);
    let current = parts(current);
    for index in 0..remote.len().max(current.len()) {
        let left = remote.get(index).copied().unwrap_or(0);
        let right = current.get(index).copied().unwrap_or(0);
        if left != right {
            return left > right;
        }
    }
    false
}

const TM_IFEO_KEY: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";

/// True when Task Manager is redirected to this executable.
pub fn task_manager_replaced() -> bool {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(TM_IFEO_KEY)
        .and_then(|key| key.get_value::<String, _>("Debugger"))
        .map(|value| !value.is_empty())
        .unwrap_or(false)
}

/// Redirect `taskmgr.exe` to this app (or remove the redirect).
///
/// Uses the Image File Execution Options debugger value, the usual way to
/// substitute a launcher; writing under HKLM needs an elevated process.
pub fn set_task_manager_replaced(replace: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_WRITE};
    use winreg::RegKey;

    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    if replace {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let key = machine.create_subkey(TM_IFEO_KEY).map_err(|error| {
            let _ = error;
            crate::i18n::tr("Task Manager replacement needs administrator rights").to_string()
        })?;
        key.0
            .set_value("Debugger", &exe.display().to_string())
            .map_err(|error| {
                crate::i18n::tr_args(
                    "Could not change the Task Manager replacement: {}",
                    &[&error.to_string()],
                )
            })?;
        Ok(())
    } else {
        let key = machine
            .open_subkey_with_flags(TM_IFEO_KEY, KEY_WRITE)
            .map_err(|error| {
                crate::i18n::tr_args(
                    "Could not change the Task Manager replacement: {}",
                    &[&error.to_string()],
                )
            })?;
        key.delete_value("Debugger").map_err(|error| {
            crate::i18n::tr_args(
                "Could not change the Task Manager replacement: {}",
                &[&error.to_string()],
            )
        })
    }
}

#[cfg(test)]
mod update_tests {
    use super::{parse_latest_version, version_is_newer};

    const MANIFEST: &str = "version: 0.2.0\nfiles:\n  - url: RTaskManager-v0.2.0.exe\n    sha512: abc\n    size: 12\npath: RTaskManager-v0.2.0.exe\n";

    #[test]
    fn manifest_version_is_read() {
        assert_eq!(parse_latest_version(MANIFEST).unwrap(), "0.2.0");
        assert_eq!(
            parse_latest_version("path: x\nversion: '1.4.2' \n").unwrap(),
            "1.4.2"
        );
        assert!(parse_latest_version("no version here").is_err());
    }

    #[test]
    fn release_tag_is_read() {
        let json = r#"{"url":"x","tag_name": "v0.3.1","name":"v0.3.1"}"#;
        assert_eq!(super::parse_tag_name(json).unwrap(), "0.3.1");
        assert!(super::parse_tag_name(r#"{"tag_name": 3}"#).is_err());
        assert!(super::parse_tag_name("{}").is_err());
    }

    #[test]
    fn proxy_is_normalised() {
        if let Some(proxy) = super::system_proxy() {
            assert!(
                proxy.starts_with("http://") || proxy.starts_with("https://"),
                "{proxy}"
            );
            assert!(!proxy.contains(';'), "{proxy}");
        }
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(version_is_newer("0.2.0", "0.1.0"));
        assert!(version_is_newer("v0.1.1", "0.1.0"));
        assert!(version_is_newer("1.0", "0.9.9"));
        assert!(!version_is_newer("0.1.0", "0.1.0"));
        assert!(!version_is_newer("0.0.9", "0.1.0"));
        assert!(!version_is_newer("0.1.0", "0.1.0-beta"));
    }
}
