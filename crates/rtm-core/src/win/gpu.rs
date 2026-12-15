//! GPU adapters from the display class registry key, and the core
//! temperature through NVIDIA's NVAPI for the NVIDIA adapter.

use std::ffi::c_void;
use std::sync::OnceLock;

use rtm_types::GpuAdapter;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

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

/* ------------------------------------------------- GPU temperature (NVAPI) */

type NvStatus = i32;
type NvInitialize = unsafe extern "system" fn() -> NvStatus;
type NvEnumPhysicalGpus = unsafe extern "system" fn(*mut *mut c_void, *mut u32) -> NvStatus;
type NvGetThermalSettings =
    unsafe extern "system" fn(*mut c_void, u32, *mut NvThermalSettings) -> NvStatus;

type NvQueryInterface = unsafe extern "system" fn(u32) -> *mut c_void;

const NVAPI_OK: NvStatus = 0;
const NVAPI_THERMAL_TARGET_GPU: u32 = 1;
const NV_MAX_THERMAL_SENSORS: usize = 3;

// NVAPI exports only `nvapi_QueryInterface`; every entry point is looked up
// by its stable 32-bit interface id.
const ID_NVAPI_INITIALIZE: u32 = 0x0150_E828;
const ID_NVAPI_ENUM_PHYSICAL_GPUS: u32 = 0xE5AC_921F;
const ID_NVAPI_GPU_GET_THERMAL_SETTINGS: u32 = 0xE364_0A56;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct NvThermalSensor {
    controller: u32,
    default_min_temp: u32,
    default_max_temp: u32,
    current_temp: u32,
    target: u32,
}

#[repr(C)]
struct NvThermalSettings {
    version: u32,
    count: u32,
    sensor: [NvThermalSensor; NV_MAX_THERMAL_SENSORS],
}

/// Version 2 of the struct, as NVAPI's `MAKE_NVAPI_VERSION` packs it.
const NV_THERMAL_SETTINGS_VER_2: u32 =
    (std::mem::size_of::<NvThermalSettings>() as u32) | (2 << 16);

struct NvApi {
    get_thermal: NvGetThermalSettings,
    handle: *mut c_void,
}

// The NVAPI handle is an opaque driver-owned pointer; the sampler thread is
// the only caller, and NVAPI itself is thread-safe after initialization.
unsafe impl Send for NvApi {}
unsafe impl Sync for NvApi {}

static NVAPI: OnceLock<Option<NvApi>> = OnceLock::new();

fn nvapi() -> Option<&'static NvApi> {
    NVAPI
        .get_or_init(|| unsafe {
            let wide: Vec<u16> = "nvapi64.dll"
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let module = LoadLibraryW(windows::core::PCWSTR(wide.as_ptr())).ok()?;
            let query: NvQueryInterface = std::mem::transmute(GetProcAddress(
                module,
                windows::core::s!("nvapi_QueryInterface"),
            )?);
            let lookup = |id: u32| -> Option<*mut c_void> {
                let entry = query(id);
                (!entry.is_null()).then_some(entry)
            };
            let initialize: NvInitialize =
                std::mem::transmute(lookup(ID_NVAPI_INITIALIZE)?);
            let enum_gpus: NvEnumPhysicalGpus =
                std::mem::transmute(lookup(ID_NVAPI_ENUM_PHYSICAL_GPUS)?);
            let get_thermal: NvGetThermalSettings =
                std::mem::transmute(lookup(ID_NVAPI_GPU_GET_THERMAL_SETTINGS)?);
            if initialize() != NVAPI_OK {
                return None;
            }
            let mut handles = [std::ptr::null_mut::<c_void>(); 64];
            let mut count = 0u32;
            if enum_gpus(handles.as_mut_ptr(), &mut count) != NVAPI_OK || count == 0 {
                return None;
            }
            Some(NvApi {
                get_thermal,
                handle: handles[0],
            })
        })
        .as_ref()
}

/// The discrete GPU's core temperature in Celsius, read through NVAPI.
/// `None` when the machine has no NVIDIA adapter or the driver refuses.
pub fn gpu_temperature() -> Option<f32> {
    let api = nvapi()?;
    let mut settings = NvThermalSettings {
        version: NV_THERMAL_SETTINGS_VER_2,
        count: 0,
        sensor: [NvThermalSensor::default(); NV_MAX_THERMAL_SENSORS],
    };
    let status = unsafe { (api.get_thermal)(api.handle, 0, &mut settings) };
    if status != NVAPI_OK {
        return None;
    }
    let count = (settings.count as usize).min(NV_MAX_THERMAL_SENSORS);
    let mut fallback = None;
    for sensor in settings.sensor.iter().take(count) {
        if sensor.target == NVAPI_THERMAL_TARGET_GPU && sensor.current_temp > 0 {
            return Some(sensor.current_temp as f32);
        }
        if fallback.is_none() && sensor.current_temp > 0 {
            fallback = Some(sensor.current_temp as f32);
        }
    }
    fallback
}
