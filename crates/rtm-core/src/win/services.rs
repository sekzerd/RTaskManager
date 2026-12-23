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
/// `ERROR_SERVICE_EXISTS`: the SCM already knows a service of that name.
const E_SERVICE_EXISTS: u32 = 0x8007_0431;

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

/// Puts an exported service configuration back.
///
/// Importing the registry key alone does *not* bring the service back: the
/// SCM keeps its service table in memory and only refreshes it from the
/// registry at boot, so an imported key stays invisible until a restart.
/// The service therefore has to be recreated through `CreateService` with the
/// values read back from the export; the import then restores what
/// `CreateService` cannot set (failure actions, privileges, the security
/// descriptor and subkeys such as `Parameters`).
///
/// Creating a service needs an elevated token. When this process has none, an
/// elevated copy of the app is started as the helper
/// (`--restore-service`) and its failure is read back from `result`.
pub fn restore_service(name: &str, backup: &Path) -> Result<()> {
    if super::elevate::is_elevated() {
        return restore_service_now(name, backup);
    }
    let exe = std::env::current_exe().map_err(|error| Failure::plain(error.to_string()))?;
    let result = backup.with_extension("result");
    let _ = std::fs::remove_file(&result);
    let arguments = format!(
        "--restore-service \"{name}\" \"{}\" \"{}\"",
        backup.display(),
        result.display()
    );
    let started = super::elevate::run_elevated_wait(&exe.to_string_lossy(), &arguments);
    // The helper is the only one that knows the precise reason it failed; a
    // bare exit code would lose the translated message.
    if let Ok(text) = std::fs::read_to_string(&result) {
        let _ = std::fs::remove_file(&result);
        if let Ok(failure) = serde_json::from_str::<Failure>(&text) {
            return Err(failure);
        }
    }
    started.map_err(|error| from_elevation("Failed to restore the service: %{0}", error))
}

/// The restore itself, which must already have an elevated token: this is what
/// the elevated helper runs.
pub fn restore_service_now(name: &str, backup: &Path) -> Result<()> {
    if !backup.is_file() {
        return Err(Failure::key("The backup for this service is missing"));
    }
    if service_exists(name) {
        return Err(Failure::key("A service with this name already exists"));
    }
    // The exported values are the source: import them, read them back, and
    // drop the key again so the SCM can create the service under that name.
    reg_import(backup)?;
    let config = read_service_config(name)?;
    let _ = delete_service_key(name);
    if let Err(error) = create_service(name, &config) {
        // Leave the configuration where it was found so nothing is lost.
        let _ = reg_import(backup);
        return Err(error);
    }
    // Security descriptors, failure actions, triggers and Parameters live in
    // subkeys and values that `CreateService` does not write.
    let _ = reg_import(backup);
    // It is out of the recycle bin now; its exported key has done its job.
    let _ = std::fs::remove_file(backup);
    Ok(())
}

/// An elevation refusal is kept as it is: prefixing it with the operation's
/// name would read as if the operation itself had been attempted.
fn from_elevation(key: &'static str, error: Failure) -> Failure {
    if error.key == "Elevation was cancelled" {
        error
    } else {
        Failure::with_args(key, [error.english()])
    }
}

/// What `CreateService` needs, read back from the imported key.
struct ServiceConfig {
    display: Option<String>,
    service_type: u32,
    start: u32,
    error_control: u32,
    image_path: String,
    group: Option<String>,
    dependencies: Vec<String>,
    account: Option<String>,
    description: Option<String>,
    delayed_auto_start: bool,
}

fn read_service_config(name: &str) -> Result<ServiceConfig> {
    use windows::Win32::System::Services::{
        SERVICE_DEMAND_START, SERVICE_ERROR_NORMAL, SERVICE_WIN32_OWN_PROCESS,
    };
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};

    let path = format!(r"SYSTEM\CurrentControlSet\Services\{name}");
    let key = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(&path, KEY_READ)
        .map_err(|error| failure!("Failed to read the service configuration: %{0}", error))?;
    let image_path = key
        .get_value::<String, _>("ImagePath")
        .map_err(|error| failure!("Failed to read the service configuration: %{0}", error))?;
    let number = |value: &str, default: u32| key.get_value::<u32, _>(value).unwrap_or(default);
    let text = |value: &str| {
        key.get_value::<String, _>(value)
            .ok()
            .filter(|text| !text.is_empty())
    };
    Ok(ServiceConfig {
        display: text("DisplayName"),
        service_type: number("Type", SERVICE_WIN32_OWN_PROCESS.0),
        start: number("Start", SERVICE_DEMAND_START.0),
        error_control: number("ErrorControl", SERVICE_ERROR_NORMAL.0),
        image_path,
        group: text("Group"),
        dependencies: key
            .get_value::<Vec<String>, _>("DependOnService")
            .unwrap_or_default(),
        // LocalSystem is the default account and needs no name at all.
        account: text("ObjectName").filter(|account| !account.eq_ignore_ascii_case("LocalSystem")),
        description: text("Description"),
        delayed_auto_start: number("DelayedAutoStart", 0) != 0,
    })
}

fn create_service(name: &str, config: &ServiceConfig) -> Result<()> {
    use windows::Win32::System::Services::*;
    use windows::core::{PCWSTR, PWSTR};

    let name_wide = wide(name);
    let display_wide = wide(config.display.as_deref().unwrap_or(name));
    let image_wide = wide(&config.image_path);
    let group_wide = config.group.as_deref().map(wide);
    let account_wide = config.account.as_deref().map(wide);
    let dependencies = if config.dependencies.is_empty() {
        None
    } else {
        Some(multi_sz(&config.dependencies))
    };
    unsafe {
        let scm = OpenSCManagerW(
            PCWSTR::null(),
            PCWSTR::null(),
            SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE,
        )
        .map_err(|e| failure!("Failed to open the service manager: %{0}", e))?;
        let result = (|| {
            let handle = CreateServiceW(
                scm,
                PCWSTR(name_wide.as_ptr()),
                PCWSTR(display_wide.as_ptr()),
                SERVICE_ALL_ACCESS,
                ENUM_SERVICE_TYPE(config.service_type),
                SERVICE_START_TYPE(config.start),
                SERVICE_ERROR(config.error_control),
                PCWSTR(image_wide.as_ptr()),
                optional_ptr(&group_wide),
                None,
                optional_ptr(&dependencies),
                optional_ptr(&account_wide),
                PCWSTR::null(),
            )
            .map_err(|error| {
                if error.code().0 as u32 == E_SERVICE_EXISTS {
                    Failure::key("A service with this name already exists")
                } else {
                    failure!("Failed to create the service: %{0}", error)
                }
            })?;
            // `CreateService` has no argument for these two; the import that
            // follows writes the same values into the registry, but the SCM
            // only takes them through its own API.
            let mut description = config.description.as_deref().map(wide);
            if let Some(buffer) = description.as_mut() {
                let info = SERVICE_DESCRIPTIONW {
                    lpDescription: PWSTR(buffer.as_mut_ptr()),
                };
                let _ = ChangeServiceConfig2W(
                    handle,
                    SERVICE_CONFIG_DESCRIPTION,
                    Some(&info as *const _ as *const core::ffi::c_void),
                );
            }
            if config.delayed_auto_start {
                let info = SERVICE_DELAYED_AUTO_START_INFO {
                    fDelayedAutostart: true.into(),
                };
                let _ = ChangeServiceConfig2W(
                    handle,
                    SERVICE_CONFIG_DELAYED_AUTO_START_INFO,
                    Some(&info as *const _ as *const core::ffi::c_void),
                );
            }
            let _ = CloseServiceHandle(handle);
            Ok(())
        })();
        let _ = CloseServiceHandle(scm);
        result
    }
}

fn reg_import(backup: &Path) -> Result<()> {
    let path = backup.display().to_string();
    run_hidden("reg.exe", &["import", &path])
        .and_then(check_output)
        .map_err(|error| failure!("Failed to restore the service: %{0}", error))
}

/// Drops the configuration key so the SCM can create the service; every value
/// in it was just read out and is in the backup file.
fn delete_service_key(name: &str) -> Result<()> {
    let key = format!("{SERVICE_KEY_ROOT}\\{name}");
    run_hidden("reg.exe", &["delete", &key, "/f"])
        .and_then(check_output)
        .map_err(|error| failure!("Failed to restore the service: %{0}", error))
}

fn optional_ptr(value: &Option<Vec<u16>>) -> windows::core::PCWSTR {
    value
        .as_ref()
        .map_or(windows::core::PCWSTR::null(), |wide| {
            windows::core::PCWSTR(wide.as_ptr())
        })
}

/// A `REG_MULTI_SZ`: each string and the list itself end with a null.
fn multi_sz(values: &[String]) -> Vec<u16> {
    let mut out = Vec::new();
    for value in values {
        out.extend(value.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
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
        .map_err(|error| {
            from_elevation("Failed to back up the service configuration: %{0}", error)
        })?;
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
    .map_err(|error| from_elevation("Failed to delete the service: %{0}", error))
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
