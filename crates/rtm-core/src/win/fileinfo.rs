//! Version-resource metadata of an executable (its publisher).

pub fn file_publisher(exe: &str) -> String {
    use windows::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
    };
    use windows::core::PCWSTR;

    if exe.is_empty() || !std::path::Path::new(exe).exists() {
        return String::new();
    }
    let wide: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None::<*mut u32>);
        if size == 0 {
            return String::new();
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(
            PCWSTR(wide.as_ptr()),
            Some(0),
            size,
            data.as_mut_ptr() as *mut _,
        )
        .is_err()
        {
            return String::new();
        }

        let mut lang: u16 = 0x0409;
        let mut codepage: u16 = 0x04b0;
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len: u32 = 0;
        let translation: Vec<u16> = "\\VarFileInfo\\Translation"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        if VerQueryValueW(
            data.as_ptr() as *const _,
            PCWSTR(translation.as_ptr()),
            &mut ptr,
            &mut len,
        )
        .as_bool()
            && !ptr.is_null()
            && len >= 4
        {
            let values = std::slice::from_raw_parts(ptr as *const u16, 2);
            lang = values[0];
            codepage = values[1];
        }

        let key = format!("\\StringFileInfo\\{lang:04x}{codepage:04x}\\CompanyName");
        let key: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
        let mut value_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut value_len: u32 = 0;
        if VerQueryValueW(
            data.as_ptr() as *const _,
            PCWSTR(key.as_ptr()),
            &mut value_ptr,
            &mut value_len,
        )
        .as_bool()
            && !value_ptr.is_null()
            && value_len > 1
        {
            let slice = std::slice::from_raw_parts(value_ptr as *const u16, value_len as usize);
            let end = slice.iter().position(|c| *c == 0).unwrap_or(slice.len());
            return String::from_utf16_lossy(&slice[..end]).trim().to_string();
        }
    }
    String::new()
}
