//! Running elevated: checking for it, asking Windows for it once, and keeping
//! it across logons with a scheduled task. Some readings (per-process network,
//! boot impact) and some actions (replacing taskmgr.exe) need it.

use std::os::windows::process::CommandExt;

use rtm_types::{Failure, Result, failure};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcessToken, WaitForSingleObject,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};
use windows::core::PCWSTR;

/// The logon task that starts this app elevated.
const TASK: &str = "RTaskManagerElevated";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// What `ShellExecuteW` returns for anything it did not start (its docs say
/// "success" is above 32).
const SHELL_SUCCESS: isize = 32;
/// `ERROR_CANCELLED`: the user said no to the UAC prompt.
const ERROR_CANCELLED: isize = 1223;
/// The same refusal as an `HRESULT`, which is what `ShellExecuteExW` reports.
const E_ACCESS_CANCELLED: u32 = 0x8007_04C7;
/// How long a waited-for elevated command may take before it is abandoned.
const ELEVATED_TIMEOUT_MS: u32 = 120_000;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether this process already holds an elevated token.
pub fn is_elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut written = 0u32;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut written,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    }
}

/// Runs a program with the `runas` verb, i.e. through the UAC prompt.
fn run_elevated(program: &str, arguments: &str) -> Result<()> {
    let verb = wide("runas");
    let file = wide(program);
    let args = wide(arguments);
    let directory = std::env::current_dir()
        .map(|d| wide(&d.to_string_lossy()))
        .unwrap_or_else(|_| wide(""));
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR(args.as_ptr()),
            PCWSTR(directory.as_ptr()),
            SW_SHOWNORMAL,
        )
    };
    let code = result.0 as isize;
    if code > SHELL_SUCCESS {
        return Ok(());
    }
    if code == ERROR_CANCELLED {
        return Err(Failure::key("Elevation was cancelled"));
    }
    Err(failure!("Elevation failed: %{0}", code))
}

/// Restarts this app elevated. Returns once the new process is starting; the
/// caller must quit so the two do not run side by side.
pub fn restart_elevated() -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| Failure::plain(e.to_string()))?;
    run_elevated(&exe.to_string_lossy(), "")
}

/// Runs a program through the UAC prompt and waits for it to finish, so the
/// caller can tell whether an operation that only works elevated (a service
/// removal, a registry import) actually happened. This blocks the calling
/// thread, which is why callers run it on a worker thread; `ShellExecuteW`
/// alone cannot report the command's exit code.
pub fn run_elevated_wait(program: &str, arguments: &str) -> Result<()> {
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };

    let verb = wide("runas");
    let file = wide(program);
    let args = wide(arguments);
    // The shell may load extensions that expect COM on the calling thread.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut info = SHELLEXECUTEINFOW::default();
    info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI;
    info.lpVerb = PCWSTR(verb.as_ptr());
    info.lpFile = PCWSTR(file.as_ptr());
    info.lpParameters = PCWSTR(args.as_ptr());
    info.nShow = SW_HIDE.0;
    let result = unsafe {
        let started = ShellExecuteExW(&mut info).map_err(|error| {
            if error.code().0 as u32 == E_ACCESS_CANCELLED {
                Failure::key("Elevation was cancelled")
            } else {
                failure!("Elevation failed: %{0}", error)
            }
        });
        match started {
            Ok(()) if !info.hProcess.is_invalid() => {
                let waited = WaitForSingleObject(info.hProcess, ELEVATED_TIMEOUT_MS);
                let mut code = 1u32;
                let read = GetExitCodeProcess(info.hProcess, &mut code);
                let _ = CloseHandle(info.hProcess);
                if waited == windows::Win32::Foundation::WAIT_TIMEOUT {
                    Err(Failure::key("The elevated command timed out"))
                } else if let Err(error) = read {
                    Err(failure!("Elevation failed: %{0}", error))
                } else if code == 0 {
                    Ok(())
                } else {
                    Err(failure!("The elevated command failed with code %{0}", code))
                }
            }
            // The shell closes the process handle when it cannot hand it over.
            Ok(()) => Err(Failure::key("Elevation was cancelled")),
            Err(error) => Err(error),
        }
    };
    if com.is_ok() {
        unsafe { CoUninitialize() };
    }
    result
}

/// Whether the "always start elevated" task exists.
pub fn starts_elevated() -> bool {
    let status = std::process::Command::new("schtasks.exe")
        .args(["/Query", "/TN", TASK])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    status.map(|s| s.success()).unwrap_or(false)
}

/// Creates or removes the logon task. Creating it needs an elevated token, so
/// the work goes through `runas`: the user sees one UAC prompt, and a refusal
/// comes back as `ERROR_CANCELLED`.
pub fn set_starts_elevated(on: bool) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| Failure::plain(e.to_string()))?;
    let exe = exe.to_string_lossy();
    let arguments = if on {
        format!("/Create /TN {TASK} /TR \"{exe}\" /SC ONLOGON /RL HIGHEST /F")
    } else {
        format!("/Delete /TN {TASK} /F")
    };
    run_elevated("schtasks.exe", &arguments)
}
