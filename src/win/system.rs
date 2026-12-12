//! Making this app `taskmgr.exe`'s replacement through Image File Execution
//! Options.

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

pub fn set_task_manager_replaced(replace: bool) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_WRITE};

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
