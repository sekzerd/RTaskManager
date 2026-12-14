//! Installed font families for the Settings picker.

use std::sync::{Arc, Mutex};

/// Every font family Windows has installed, deduplicated and sorted by name.
pub fn system_fonts() -> Vec<String> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Gdi::{
        DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW,
    };

    unsafe extern "system" fn collect(
        logfont: *const LOGFONTW,
        _metric: *const TEXTMETRICW,
        _font_type: u32,
        lparam: LPARAM,
    ) -> i32 {
        if logfont.is_null() || lparam.0 == 0 {
            return 1;
        }
        unsafe {
            let names = &*(lparam.0 as *const Mutex<Vec<String>>);
            let face = &(*logfont).lfFaceName;
            let len = face.iter().position(|&c| c == 0).unwrap_or(face.len());
            if len > 0 {
                if let Ok(raw) = String::from_utf16(&face[..len]) {
                    // Vertical CJK faces are listed with a leading '@'; they are
                    // the same family and cannot set horizontal text.
                    let name = raw.trim_start_matches('@').trim().to_string();
                    if !name.is_empty() {
                        if let Ok(mut list) = names.lock() {
                            if !list
                                .iter()
                                .any(|existing| existing.eq_ignore_ascii_case(&name))
                            {
                                list.push(name);
                            }
                        }
                    }
                }
            }
        }
        1
    }

    let names = Arc::new(Mutex::new(Vec::<String>::new()));
    unsafe {
        let hdc = GetDC(None);
        if hdc.is_invalid() {
            return Vec::new();
        }
        let mut logfont = LOGFONTW::default();
        logfont.lfCharSet = DEFAULT_CHARSET;
        let _ = EnumFontFamiliesExW(
            hdc,
            &logfont,
            Some(collect),
            LPARAM(Arc::as_ptr(&names) as isize),
            0,
        );
        ReleaseDC(None, hdc);
    }
    let mut list = names.lock().map(|guard| guard.clone()).unwrap_or_default();
    list.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    list
}
