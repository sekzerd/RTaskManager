//! Making this app `taskmgr.exe`'s replacement through Image File Execution
//! Options.

use rtm_types::{Failure, Result, failure};
const TM_IFEO_KEY: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";

pub fn task_manager_replaced() -> bool {
    use winreg::RegKey;
    use winreg::enums::HKEY_LOCAL_MACHINE;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(TM_IFEO_KEY)
        .and_then(|key| key.get_value::<String, _>("Debugger"))
        .map(|value| !value.is_empty())
        .unwrap_or(false)
}

pub fn set_task_manager_replaced(replace: bool) -> Result<()> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_WRITE};

    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    if replace {
        let exe = std::env::current_exe().map_err(|e| Failure::plain(e.to_string()))?;
        let key = machine.create_subkey(TM_IFEO_KEY).map_err(|error| {
            let _ = error;
            failure!("Task Manager replacement needs administrator rights")
        })?;
        key.0
            .set_value("Debugger", &exe.display().to_string())
            .map_err(|error| {
                failure!("Could not change the Task Manager replacement: %{0}", error)
            })?;
        Ok(())
    } else {
        let key = machine
            .open_subkey_with_flags(TM_IFEO_KEY, KEY_WRITE)
            .map_err(|error| {
                failure!("Could not change the Task Manager replacement: %{0}", error)
            })?;
        key.delete_value("Debugger").map_err(|error| {
            failure!("Could not change the Task Manager replacement: %{0}", error)
        })
    }
}
