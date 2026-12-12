//! Service enumeration, configuration lookup and start/stop control.

#![allow(unsafe_op_in_unsafe_fn)]

use super::text::pwstr_to_string;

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

pub fn list_services() -> Vec<ServiceItem> {
    use windows::Win32::System::Services::*;
    use windows::core::PCWSTR;

    let mut out = Vec::new();
    unsafe {
        let scm = match OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE)
        {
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
            let (start_type, description, group) = query_config(scm, &name).unwrap_or_default();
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

fn service_state_label(
    state: windows::Win32::System::Services::SERVICE_STATUS_CURRENT_STATE,
) -> &'static str {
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

unsafe fn query_config(
    scm: windows::Win32::System::Services::SC_HANDLE,
    name: &str,
) -> Option<(String, String, String)> {
    use windows::Win32::System::Services::*;
    use windows::core::PCWSTR;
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

pub fn service_control(name: &str, start: bool) -> Result<(), String> {
    use windows::Win32::System::Services::*;
    use windows::core::PCWSTR;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let scm =
            OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT).map_err(|e| {
                crate::i18n::tr_args("Failed to open the service manager: {}", &[&e.to_string()])
            })?;
        let access = if start {
            SERVICE_START
        } else {
            SERVICE_STOP | SERVICE_QUERY_STATUS
        };
        let handle = OpenServiceW(scm, PCWSTR(wide.as_ptr()), access).map_err(|e| {
            crate::i18n::tr_args("Failed to open the service: {}", &[&e.to_string()])
        })?;
        let res = if start {
            StartServiceW(handle, None).map_err(|e| {
                crate::i18n::tr_args("Failed to start the service: {}", &[&e.to_string()])
            })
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
