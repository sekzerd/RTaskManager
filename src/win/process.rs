//! Process actions and per-process facts sysinfo does not expose:
//! terminate, efficiency mode, minidumps, thread counts, private working set
//! and handle counts.

/// Extra per-process facts that sysinfo does not expose.
#[derive(Clone, Debug, Default)]
pub struct ProcExtra {
    pub private_ws: u64,
    pub handles: u32,
}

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

const PROCESS_POWER_THROTTLING_CURRENT_VERSION: u32 = 1;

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
