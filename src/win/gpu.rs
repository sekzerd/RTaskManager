//! GPU adapters from the display class registry key.

#[derive(Clone, Debug, Default)]
pub struct GpuAdapter {
    pub name: String,
    pub driver: String,
    pub memory: u64,
}

/// GPU adapters (name, driver version, dedicated memory) from the display
/// class registry key, ordered by dedicated memory so the discrete adapter
/// comes first.

pub fn gpu_adapters() -> Vec<GpuAdapter> {
    use winreg::RegKey;
    use winreg::enums::*;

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
            memory: key
                .get_value("HardwareInformation.qwMemorySize")
                .unwrap_or(0),
        });
    }
    out.sort_by(|a, b| b.memory.cmp(&a.memory));
    out
}
