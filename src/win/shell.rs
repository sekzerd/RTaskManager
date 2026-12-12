//! Shell actions: reveal a file in Explorer, run a new task, search the
//! web, show Properties and open a URL.

pub fn open_file_location(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err(crate::i18n::tr("This process has no executable path").to_owned());
    }
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{path}"))
        .spawn()
        .map_err(|e| crate::i18n::tr_args("Cannot open File Explorer: {}", &[&e.to_string()]))?;
    Ok(())
}

pub fn run_new_task(command: &str) -> Result<(), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err(crate::i18n::tr("Enter the command to run").to_owned());
    }
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("cmd.exe")
        .arg("/C")
        .arg("start")
        .arg("")
        .arg(command)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| crate::i18n::tr_args("Failed to launch: {}", &[&e.to_string()]))?;
    Ok(())
}

pub fn search_online(name: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR};

    let mut encoded = String::with_capacity(name.len());
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char)
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    let url = HSTRING::from(format!("https://www.bing.com/search?q={encoded}"));
    let verb = HSTRING::from("open");
    unsafe {
        let result = ShellExecuteW(
            None,
            &verb,
            &url,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if result.0 as usize <= 32 {
            return Err(crate::i18n::tr("Cannot open the browser").to_owned());
        }
    }
    Ok(())
}

pub fn show_properties(path: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::{SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR};

    if path.is_empty() {
        return Err(crate::i18n::tr("This process has no executable path").to_owned());
    }
    let file = HSTRING::from(path);
    let verb = HSTRING::from("properties");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info)
            .map_err(|e| crate::i18n::tr_args("Cannot show properties: {}", &[&e.to_string()]))?;
    }
    Ok(())
}

pub fn open_url(target: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR};
    let verb = HSTRING::from("open");
    let url = HSTRING::from(target);
    let result = unsafe {
        ShellExecuteW(
            None,
            &verb,
            &url,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as usize <= 32 {
        return Err(crate::i18n::tr("Cannot open the browser").to_string());
    }
    Ok(())
}
