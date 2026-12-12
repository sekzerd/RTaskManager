//! Startup entries from the Run keys, plus their StartupApproved state.

use super::fileinfo::file_publisher;
use super::text::exe_from_command;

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

pub fn list_startup() -> Vec<StartupItem> {
    use winreg::RegKey;
    use winreg::enums::*;
    use winreg::types::FromRegValue;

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
        let approved = root.open_subkey_with_flags(&approved_path, KEY_READ).ok();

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

pub fn set_startup_enabled(item: &StartupItem, enabled: bool) -> Result<(), String> {
    use winreg::RegKey;
    use winreg::RegValue;
    use winreg::enums::*;

    let root = if item.hive_user {
        RegKey::predef(HKEY_CURRENT_USER)
    } else {
        RegKey::predef(HKEY_LOCAL_MACHINE)
    };
    let key = root
        .create_subkey(&item.approved_key)
        .map_err(|e| {
            crate::i18n::tr_args(
                "Failed to write the startup item state: {}",
                &[&e.to_string()],
            )
        })?
        .0;

    // 12-byte StartupApproved blob: 4-byte state + 8-byte FILETIME.
    let mut bytes = vec![0u8; 12];
    bytes[0] = if enabled { 0x02 } else { 0x03 };
    if !enabled {
        bytes[4] = 0x01; // arbitrary non-zero timestamp marks the disable event
    }
    key.set_raw_value(
        &item.name,
        &RegValue {
            bytes: bytes.into(),
            vtype: REG_BINARY,
        },
    )
    .map_err(|e| {
        crate::i18n::tr_args("Failed to write the registry value: {}", &[&e.to_string()])
    })?;
    Ok(())
}
