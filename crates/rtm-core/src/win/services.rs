//! Service enumeration, configuration lookup, start/stop control and the
//! services recycle bin: deleting a service after exporting its configuration
//! key, and putting that key back.

#![allow(unsafe_op_in_unsafe_fn)]
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rtm_types::{DeletedService, Failure, Result, failure};

use super::text::pwstr_to_string;
use rtm_types::ServiceItem;

/// The registry key the SCM reads a service's configuration from.
const SERVICE_KEY_ROOT: &str = r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The standard right `DeleteService` needs. The Services module does not name
/// it, and `SERVICE_ALL_ACCESS` includes it.
const SERVICE_DELETE: u32 = 0x0001_0000;
/// How long a stop is waited for before the service is deleted anyway.
const STOP_TIMEOUT_MS: u32 = 8_000;
const STOP_POLL_MS: u64 = 100;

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

pub fn service_control(name: &str, start: bool) -> Result<()> {
    use windows::Win32::System::Services::*;
    use windows::core::PCWSTR;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
            .map_err(|e| failure!("Failed to open the service manager: %{0}", e))?;
        let access = if start {
            SERVICE_START
        } else {
            SERVICE_STOP | SERVICE_QUERY_STATUS
        };
        let handle = OpenServiceW(scm, PCWSTR(wide.as_ptr()), access)
            .map_err(|e| failure!("Failed to open the service: %{0}", e))?;
        let res = if start {
            StartServiceW(handle, None)
                .map_err(|e| failure!("Failed to start the service: %{0}", e))
        } else {
            let mut status = SERVICE_STATUS::default();
            ControlService(handle, SERVICE_CONTROL_STOP, &mut status)
                .map_err(|e| failure!("Failed to stop the service (access may be denied): %{0}", e))
        };
        let _ = CloseServiceHandle(handle);
        let _ = CloseServiceHandle(scm);
        res
    }
}

/* ------------------------------------------------------- recycle bin */

/// Whether the SCM currently knows a service of `name`.
pub fn service_exists(name: &str) -> bool {
    use windows::Win32::System::Services::*;
    use windows::core::PCWSTR;
    let name_wide = wide(name);
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) else {
            return false;
        };
        let handle = OpenServiceW(scm, PCWSTR(name_wide.as_ptr()), SERVICE_QUERY_CONFIG);
        let exists = match handle {
            Ok(handle) => {
                let _ = CloseServiceHandle(handle);
                true
            }
            Err(_) => false,
        };
        let _ = CloseServiceHandle(scm);
        exists
    }
}

/// Exports the service's configuration key, then removes the service from
/// the system. The export stays on disk until the recycle bin restores the
/// service or deletes the backup for good.
pub fn delete_service(name: &str, display: &str, dir: &Path) -> Result<DeletedService> {
    std::fs::create_dir_all(dir)
        .map_err(|error| failure!("Failed to back up the service configuration: %{0}", error))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let backup = dir.join(format!("{}-{stamp}.reg", file_stem(name)));
    export_service(name, &backup)?;
    if let Err(error) = remove_service(name) {
        let _ = std::fs::remove_file(&backup);
        return Err(error);
    }
    Ok(DeletedService {
        name: name.to_owned(),
        display: display.to_owned(),
        deleted_at: stamp,
        backup: backup.to_string_lossy().into_owned(),
    })
}

/// Puts an exported service configuration back, recreating the service the
/// way it was configured when it was deleted.
pub fn restore_service(name: &str, backup: &Path) -> Result<()> {
    if !backup.is_file() {
        return Err(Failure::key("The backup for this service is missing"));
    }
    if service_exists(name) {
        return Err(Failure::key("A service with this name already exists"));
    }
    let target = backup.display().to_string();
    let arguments = format!("import \"{target}\"");
    let result = if super::elevate::is_elevated() {
        run_hidden("reg.exe", &["import", &target])
            .and_then(check_output)
            .map_err(|error| failure!("Failed to restore the service: %{0}", error))
    } else {
        super::elevate::run_elevated_wait("reg.exe", &arguments)
            .map_err(|error| failure!("Failed to restore the service: %{0}", error))
    };
    result?;
    // The SCM reads the key on demand; it appears a moment after the import.
    if !wait_service_exists(name, 2_000) {
        return Err(Failure::key("The service could not be restored"));
    }
    Ok(())
}

/// Drops a service's exported configuration: the recycle bin's permanent
/// delete.
pub fn purge_service_backup(backup: &Path) -> Result<()> {
    match std::fs::remove_file(backup) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failure!("Failed to delete the backup file: %{0}", error)),
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A file-name-safe form of a service name, which may hold spaces or slashes.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if stem.is_empty() {
        "service".to_owned()
    } else {
        stem
    }
}

fn run_hidden(program: &str, args: &[&str]) -> std::result::Result<std::process::Output, String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| error.to_string())
}

/// Turns a finished helper process into a `Result`, keeping the tool's own
/// message (for example `reg.exe`'s "Access is denied") when it failed.
fn check_output(output: std::process::Output) -> std::result::Result<(), String> {
    if output.status.success() {
        return Ok(());
    }
    let message = String::from_utf8_lossy(&output.stderr);
    let message = message.trim();
    if message.is_empty() {
        Err(format!("the command exited with {}", output.status))
    } else {
        Err(message.to_owned())
    }
}

/// Writes the service's registry key out with `reg.exe`, the same format
/// `reg import` reads back.
fn export_service(name: &str, file: &Path) -> Result<()> {
    let key = format!("{SERVICE_KEY_ROOT}\\{name}");
    let target = file.display().to_string();
    let plain = run_hidden("reg.exe", &["export", &key, &target, "/y"])
        .map(|output| output.status.success())
        .unwrap_or(false);
    if plain && file.is_file() {
        return Ok(());
    }
    // A standard user can read a service key, but one with a restrictive
    // DACL needs the export to run elevated as well.
    super::elevate::run_elevated_wait("reg.exe", &format!("export \"{key}\" \"{target}\" /y"))
        .map_err(|error| failure!("Failed to back up the service configuration: %{0}", error))?;
    if file.is_file() {
        Ok(())
    } else {
        Err(Failure::key(
            "The service configuration could not be exported",
        ))
    }
}

/// Stops and removes the service, through the API when this process is
/// elevated and through an elevated `sc.exe` (one UAC prompt) otherwise.
fn remove_service(name: &str) -> Result<()> {
    if super::elevate::is_elevated() {
        return native_remove_service(name);
    }
    super::elevate::run_elevated_wait(
        "cmd.exe",
        &format!("/C sc.exe stop \"{name}\" & sc.exe delete \"{name}\""),
    )
    .map_err(|error| failure!("Failed to delete the service: %{0}", error))
}

fn native_remove_service(name: &str) -> Result<()> {
    use windows::Win32::System::Services::*;
    use windows::core::PCWSTR;
    let name_wide = wide(name);
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)
            .map_err(|e| failure!("Failed to open the service manager: %{0}", e))?;
        let result = (|| {
            let handle = OpenServiceW(
                scm,
                PCWSTR(name_wide.as_ptr()),
                SERVICE_DELETE | SERVICE_STOP | SERVICE_QUERY_STATUS,
            )
            .map_err(|e| failure!("Failed to open the service: %{0}", e))?;
            let result = (|| {
                // Deleting a running service only marks it: the SCM keeps it
                // until it stops, so stop it first when that is possible.
                let mut status = SERVICE_STATUS::default();
                if QueryServiceStatus(handle, &mut status).is_ok()
                    && status.dwCurrentState != SERVICE_STOPPED
                {
                    let _ = ControlService(handle, SERVICE_CONTROL_STOP, &mut status);
                    wait_service_stopped(handle);
                }
                DeleteService(handle).map_err(|e| failure!("Failed to delete the service: %{0}", e))
            })();
            let _ = CloseServiceHandle(handle);
            result
        })();
        let _ = CloseServiceHandle(scm);
        result
    }
}

unsafe fn wait_service_stopped(handle: windows::Win32::System::Services::SC_HANDLE) {
    use windows::Win32::System::Services::*;
    let mut waited = 0u32;
    while waited < STOP_TIMEOUT_MS {
        std::thread::sleep(std::time::Duration::from_millis(STOP_POLL_MS));
        waited += STOP_POLL_MS as u32;
        let mut status = SERVICE_STATUS::default();
        if QueryServiceStatus(handle, &mut status).is_err()
            || status.dwCurrentState == SERVICE_STOPPED
        {
            break;
        }
    }
}

/// Waits up to `timeout_ms` for the SCM to see a service again after an
/// import; the SCM re-reads the key on the first query.
fn wait_service_exists(name: &str, timeout_ms: u32) -> bool {
    let mut waited = 0u32;
    loop {
        if service_exists(name) {
            return true;
        }
        if waited >= timeout_ms {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(STOP_POLL_MS));
        waited += STOP_POLL_MS as u32;
    }
}
