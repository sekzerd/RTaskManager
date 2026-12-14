//! Installed font families for the Settings picker.
//!
//! DirectWrite is the source rather than GDI's `EnumFontFamiliesExW`: GDI
//! reports the family names localized to the system language (宋体, 微软雅黑,
//! …) on a Chinese Windows, names the text engine does not match, so a font
//! picked under such a name silently fell back to the system font. The
//! English family names DirectWrite gives are the ones nsh resolves.

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory, IDWriteLocalizedStrings,
};
use windows::core::{BOOL, PCWSTR};

/// Icon, symbol and emoji fonts: installed, but not for interface text.
const SKIP: &[&str] = &[
    "holomdl2 assets",
    "marlett",
    "sans serif collection",
    "segmdl2",
    "segoe fluent icons",
    "segoe mdl2 assets",
    "segoe ui emoji",
    "segoe ui historic",
    "segoe ui symbol",
    "symbol",
    "webdings",
    "wingdings",
];

fn english_name(names: &IDWriteLocalizedStrings) -> Option<String> {
    unsafe {
        let locale: Vec<u16> = "en-us".encode_utf16().chain(std::iter::once(0)).collect();
        let mut index = 0u32;
        let mut exists = BOOL(0);
        let _ = names.FindLocaleName(PCWSTR(locale.as_ptr()), &mut index, &mut exists);
        if !exists.as_bool() {
            index = 0;
        }
        let len = names.GetStringLength(index).ok()? as usize;
        if len == 0 {
            return None;
        }
        let mut buffer = vec![0u16; len + 1];
        names.GetString(index, &mut buffer).ok()?;
        Some(String::from_utf16_lossy(&buffer[..len]))
    }
}

/// Every font family Windows has installed, by its English family name,
/// deduplicated and sorted.
pub fn system_fonts() -> Vec<String> {
    let mut list = Vec::new();
    unsafe {
        let Ok(factory) = DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) else {
            return list;
        };
        let mut collection = None;
        if factory
            .GetSystemFontCollection(&mut collection, false)
            .is_err()
        {
            return list;
        }
        let Some(collection) = collection else {
            return list;
        };
        let count = collection.GetFontFamilyCount();
        for index in 0..count {
            let Ok(family) = collection.GetFontFamily(index) else {
                continue;
            };
            let Ok(names) = family.GetFamilyNames() else {
                continue;
            };
            let Some(name) = english_name(&names) else {
                continue;
            };
            let name = name.trim().trim_start_matches('@').trim().to_string();
            if name.is_empty() {
                continue;
            }
            let lower = name.to_lowercase();
            if SKIP.contains(&lower.as_str()) {
                continue;
            }
            if !list
                .iter()
                .any(|existing: &String| existing.eq_ignore_ascii_case(&name))
            {
                list.push(name);
            }
        }
    }
    list.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    list
}
