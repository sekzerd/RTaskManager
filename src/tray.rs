//! Notification-area (system tray) icon.
//!
//! GPUI has no tray support, so a dedicated thread owns a hidden message-only
//! style window and drives `Shell_NotifyIconW` itself. Closing the app window
//! while the icon is present hides it instead of quitting; the tray menu can
//! bring it back or exit for real.

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::*;

    const WM_TRAY: u32 = WM_APP + 1;
    /// Posted to bring the main window back (used by the menu and by tests).
    const WM_SHOW: u32 = WM_APP + 2;
    const MENU_SHOW: usize = 1;
    const MENU_EXIT: usize = 2;

    static RUNNING: AtomicBool = AtomicBool::new(false);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

    pub fn is_enabled() -> bool {
        RUNNING.load(Ordering::Relaxed)
    }

    /// Create or remove the icon. Idempotent.
    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        if enabled {
            if RUNNING.swap(true, Ordering::SeqCst) {
                return Ok(());
            }
            let result = std::thread::Builder::new()
                .name("rtm-tray".into())
                .spawn(run_tray);
            if let Err(error) = result {
                RUNNING.store(false, Ordering::SeqCst);
                return Err(crate::i18n::tr_args(
                    "Could not create the tray icon: {}",
                    &[&error.to_string()],
                ));
            }
            Ok(())
        } else {
            RUNNING.store(false, Ordering::SeqCst);
            let hwnd = TRAY_HWND.swap(0, Ordering::SeqCst);
            if hwnd != 0 {
                unsafe {
                    let _ = PostMessageW(Some(HWND(hwnd as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            Ok(())
        }
    }

    /// Our own top-level GPUI window (the OS title is fixed, not translated).
    fn main_window() -> Option<HWND> {
        struct Find {
            pid: u32,
            found: HWND,
        }
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
            unsafe {
                let find = &mut *(lparam.0 as *mut Find);
            let mut pid = 0u32;
            let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == find.pid {
                // The tray helper window carries the same title; it is not the
                // app window we want to show or hide.
                let mut class = [0u16; 64];
                let class_len = GetClassNameW(hwnd, &mut class);
                if class_len > 0
                    && String::from_utf16_lossy(&class[..class_len as usize]) == "RTaskManagerTray"
                {
                    return windows::core::BOOL(1);
                }
                let mut title = [0u16; 128];
                let len = GetWindowTextW(hwnd, &mut title);
                if len > 0 && String::from_utf16_lossy(&title[..len as usize]) == "RTaskManager" {
                    find.found = hwnd;
                    return windows::core::BOOL(0);
                }
            }
                windows::core::BOOL(1)
            }
        }

        let mut find = Find {
            pid: std::process::id(),
            found: HWND(std::ptr::null_mut()),
        };
        unsafe {
            let _ = EnumWindows(Some(callback), LPARAM(&mut find as *mut _ as isize));
        }
        (!find.found.0.is_null()).then_some(find.found)
    }

    pub fn show_main_window() {
        if let Some(hwnd) = main_window() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
            }
        }
    }

    pub fn hide_main_window() {
        if let Some(hwnd) = main_window() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    fn icon_add(hwnd: HWND) -> bool {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            ..Default::default()
        };
        if let Ok(icon) = unsafe { LoadIconW(None, IDI_APPLICATION) } {
            data.hIcon = icon;
        }
        let tip: Vec<u16> = "RTaskManager\0".encode_utf16().collect();
        data.szTip[..tip.len()].copy_from_slice(&tip);
        unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() }
    }

    fn icon_remove(hwnd: HWND) {
        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        }
    }

    fn tray_menu(hwnd: HWND) {
        let show = crate::i18n::tr("Show");
        let exit = crate::i18n::tr("Exit");
        let to_wide = |text: &str| -> Vec<u16> {
            text.encode_utf16().chain(std::iter::once(0)).collect()
        };
        let show: Vec<u16> = to_wide(show);
        let exit: Vec<u16> = to_wide(exit);
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };
            let _ = AppendMenuW(menu, MF_STRING, MENU_SHOW, PCWSTR(show.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, PCWSTR(exit.as_ptr()));
            let mut point = POINT::default();
            let _ = GetCursorPos(&mut point);
            // The classic incantation: the menu only closes when the window is
            // foreground, and a posted no-op message makes it vanish on the
            // next click elsewhere.
            let _ = SetForegroundWindow(hwnd);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                point.x,
                point.y,
                None,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            match command.0 as usize {
                MENU_SHOW => show_main_window(),
                MENU_EXIT => std::process::exit(0),
                _ => {}
            }
        }
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        unsafe {
            match message {
            WM_SHOW => {
                show_main_window();
                LRESULT(0)
            }
            WM_TRAY => {
                let event = (lparam.0 & 0xFFFF) as u32;
                if event == WM_LBUTTONUP || event == WM_RBUTTONUP {
                    tray_menu(hwnd);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                icon_remove(hwnd);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                TRAY_HWND.store(0, Ordering::SeqCst);
                PostQuitMessage(0);
                LRESULT(0)
            }
                _ => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
    }

    fn run_tray() {
        unsafe {
            let instance = GetModuleHandleW(PCWSTR::null()).unwrap_or_default();
            let class_name = w!("RTaskManagerTray");
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: instance.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            let _ = RegisterClassW(&class);
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("RTaskManager"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            ) else {
                RUNNING.store(false, Ordering::SeqCst);
                return;
            };
            TRAY_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
            if !icon_add(hwnd) {
                RUNNING.store(false, Ordering::SeqCst);
                let _ = DestroyWindow(hwnd);
                return;
            }

            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

#[cfg(windows)]
pub use imp::{hide_main_window, is_enabled, set_enabled};

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_enabled(_: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
pub fn show_main_window() {}

#[cfg(not(windows))]
pub fn hide_main_window() {}
