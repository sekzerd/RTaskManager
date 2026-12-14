//! String and path helpers shared by the Windows integration modules:
//! NT device paths, `%VAR%` expansion and command-line parsing.

use std::sync::OnceLock;

pub(super) fn pwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        unsafe { ptr.to_string() }.unwrap_or_default()
    }
}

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

pub fn nt_path_to_win(path: &str) -> String {
    use windows::core::PCWSTR;

    if !path.starts_with(r"\Device\") {
        return path.to_string();
    }
    static MAP: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let map = MAP.get_or_init(|| {
        let mut out = Vec::new();
        unsafe {
            for letter in b'A'..=b'Z' {
                let drive = format!("{}:", letter as char);
                let wide: Vec<u16> = drive.encode_utf16().chain(std::iter::once(0)).collect();
                let mut target = [0u16; 1024];
                let len = windows::Win32::Storage::FileSystem::QueryDosDeviceW(
                    PCWSTR(wide.as_ptr()),
                    Some(&mut target),
                );
                if len == 0 {
                    continue;
                }
                let device = String::from_utf16_lossy(&target[..len as usize]);
                out.push((device, drive));
            }
        }
        out
    });
    for (device, drive) in map {
        if let Some(rest) = path.strip_prefix(device.as_str()) {
            return format!("{drive}{rest}");
        }
    }
    path.to_string()
}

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
