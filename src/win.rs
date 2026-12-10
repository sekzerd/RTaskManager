//! Windows integration: service control, startup entries, TCP/UDP connections
//! and a few process actions. Everything degrades gracefully (returns an error
//! string) so the UI can surface it without panicking.

#![allow(unsafe_op_in_unsafe_fn)]

#[derive(Clone, Debug, Default)]
pub struct ServiceItem {
    pub name: String,
    pub display: String,
    pub status: String,
    pub start_type: String,
    pub pid: u32,
    pub running: bool,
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
            out.push(ServiceItem {
                name: name.clone(),
                display,
                status: service_state_label(status.dwCurrentState).to_string(),
                start_type: query_start_type(scm, &name).unwrap_or_default(),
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
    if state == SERVICE_RUNNING {
        "正在运行"
    } else if state == SERVICE_STOPPED {
        "已停止"
    } else if state == SERVICE_PAUSED {
        "已暂停"
    } else if state == SERVICE_START_PENDING {
        "正在启动"
    } else if state == SERVICE_STOP_PENDING {
        "正在停止"
    } else if state == SERVICE_CONTINUE_PENDING {
        "正在恢复"
    } else if state == SERVICE_PAUSE_PENDING {
        "正在暂停"
    } else {
        "未知"
    }
}

#[cfg(windows)]
unsafe fn query_start_type(
    scm: windows::Win32::System::Services::SC_HANDLE,
    name: &str,
) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::*;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = OpenServiceW(scm, PCWSTR(wide.as_ptr()), SERVICE_QUERY_CONFIG).ok()?;
    let mut needed = 0u32;
    let mut buf = [0u8; 4096];
    let ok = QueryServiceConfigW(
        handle,
        Some(buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW),
        buf.len() as u32,
        &mut needed,
    );
    let result = if ok.is_ok() {
        let cfg = &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW);
        Some(
            match cfg.dwStartType {
                SERVICE_AUTO_START => "自动",
                SERVICE_DEMAND_START => "手动",
                SERVICE_DISABLED => "已禁用",
                SERVICE_BOOT_START => "引导",
                SERVICE_SYSTEM_START => "系统",
                _ => "未知",
            }
            .to_string(),
        )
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
            .map_err(|e| format!("打开服务管理器失败: {e}"))?;
        let access = if start {
            SERVICE_START
        } else {
            SERVICE_STOP | SERVICE_QUERY_STATUS
        };
        let handle = OpenServiceW(scm, PCWSTR(wide.as_ptr()), access)
            .map_err(|e| format!("打开服务失败: {e}"))?;
        let res = if start {
            StartServiceW(handle, None).map_err(|e| format!("启动服务失败: {e}"))
        } else {
            let mut status = SERVICE_STATUS::default();
            ControlService(handle, SERVICE_CONTROL_STOP, &mut status)
                .map_err(|e| format!("停止服务失败（可能权限不足）: {e}"))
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
        .map_err(|e| format!("无法写入启动项状态: {e}"))?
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
    .map_err(|e| format!("写入注册表失败: {e}"))?;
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
                        state: "监听".into(),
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
    match state {
        1 => "已关闭",
        2 => "监听",
        3 => "SYN 已发送",
        4 => "SYN 已接收",
        5 => "已建立",
        6 => "FIN 等待 1",
        7 => "FIN 等待 2",
        8 => "关闭等待",
        9 => "正在关闭",
        10 => "最后确认",
        11 => "时间等待",
        12 => "已删除",
        _ => "未知",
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
        let handle = OpenProcess(PROCESS_TERMINATE, false, pid)
            .map_err(|e| format!("无法打开进程 (PID {pid}): {e}"))?;
        let res = TerminateProcess(handle, 1).map_err(|e| format!("终止进程失败: {e}"));
        let _ = CloseHandle(handle);
        res
    }
}

#[cfg(windows)]
pub fn open_file_location(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("该进程没有可用的可执行文件路径".into());
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{path}"))
        .spawn()
        .map_err(|e| format!("无法打开资源管理器: {e}"))?;
    Ok(())
}

pub fn run_new_task(command: &str) -> Result<(), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("请输入要运行的命令".into());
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
            .map_err(|e| format!("启动失败: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("仅支持 Windows".into())
    }
}


// ---------------------------------------------------------------------------
// Window ownership, efficiency mode and icon extraction
// ---------------------------------------------------------------------------

/// PIDs that own at least one visible, titled top-level window. These are the
/// "应用" rows in the process list; everything else is a background process.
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

/// Private working-set bytes per pid, the metric Task Manager shows in its
/// memory column. Read from SYSTEM_PROCESS_INFORMATION.WorkingSetPrivateSize,
/// which the windows bindings fold into `Reserved1` (offset 8 of each entry).
#[cfg(windows)]
pub fn private_working_sets() -> std::collections::HashMap<u32, u64> {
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
                map.insert(pid, private_ws);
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

/// Expand %VAR% placeholders the way the shell would before launching.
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
