//! The hardware inventory the Performance page shows beside the live counters:
//! memory modules and their type and slots, drive models, volumes with their
//! file systems, and network adapters with their addresses.
//!
//! Windows already keeps this in its own inventory, so the query is a single
//! `Get-CimInstance` run — on a background thread, cached for minutes. Parsing
//! SMBIOS or driving IOCTLs would be more code for the same few strings.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use rtm_types::{Adapter, Hardware, MemoryModule, Volume};
use serde_json::Value;

const CACHE_FOR: Duration = Duration::from_secs(300);

static CACHE: OnceLock<Mutex<(Option<Instant>, Hardware)>> = OnceLock::new();

fn cache() -> &'static Mutex<(Option<Instant>, Hardware)> {
    CACHE.get_or_init(|| Mutex::new((None, Hardware::default())))
}

/// The inventory, queried at most every five minutes.
pub fn hardware() -> Hardware {
    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    let stale = guard
        .0
        .map(|at| at.elapsed() > CACHE_FOR)
        .unwrap_or(true);
    if stale {
        guard.1 = query().unwrap_or_else(|| std::mem::take(&mut guard.1));
        guard.0 = Some(Instant::now());
    }
    guard.1.clone()
}

/// Asks Windows for the inventory once; `None` when PowerShell or the classes
/// fail (the page then shows what it had).
fn query() -> Option<Hardware> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let script = r#"$ErrorActionPreference='SilentlyContinue';
$mem=@(Get-CimInstance Win32_PhysicalMemory | Select-Object SMBIOSMemoryType,Speed,Capacity,Manufacturer);
$arr=@(Get-CimInstance Win32_PhysicalMemoryArray | Select-Object MemoryDevices);
$vol=@(Get-CimInstance Win32_LogicalDisk | Where-Object {$_.DriveType -eq 3} | Select-Object DeviceID,FileSystem,Size,FreeSpace,VolumeName);
$net=@(Get-CimInstance Win32_NetworkAdapterConfiguration -Filter 'IPEnabled=TRUE' | Select-Object Description,MACAddress,IPAddress,DHCPEnabled,DefaultIPGateway);
$dsk=@(Get-CimInstance Win32_DiskDrive | Select-Object Model);
@{memory=$mem;arrays=$arr;volumes=$vol;network=$net;disks=$dsk} | ConvertTo-Json -Depth 5 -Compress"#;

    let output = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let value: Value = serde_json::from_str(text.trim()).ok()?;
    Some(parse(&value))
}

/// Objects or a single object as a list: `ConvertTo-Json` writes both.
fn list(value: Option<&Value>) -> Vec<&Value> {
    match value {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(_)) => vec![value.unwrap()],
        _ => Vec::new(),
    }
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string()
}

fn number(value: &Value, key: &str) -> u64 {
    match value.get(key) {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

/// SMBIOS' memory type codes, as Windows reports them.
fn memory_type_name(code: u64) -> &'static str {
    match code {
        0x12 => "DDR",
        0x13 => "DDR2",
        0x14 => "DDR2 FB-DIMM",
        0x18 => "DDR3",
        0x19 => "FBD2",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x1F => "Logical non-volatile",
        0x20 => "HBM",
        0x21 => "HBM2",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        0x24 => "HBM3",
        _ => "",
    }
}

fn parse(value: &Value) -> Hardware {
    let mut hardware = Hardware::default();

    for module in list(value.get("memory")) {
        let code = number(module, "SMBIOSMemoryType");
        if hardware.memory_type.is_empty() {
            hardware.memory_type = memory_type_name(code).to_string();
        }
        let speed = number(module, "Speed") as u32;
        hardware.memory_speed = hardware.memory_speed.max(speed);
        hardware.memory.push(MemoryModule {
            locator: text(module, "DeviceLocator"),
            manufacturer: text(module, "Manufacturer"),
            capacity: number(module, "Capacity"),
            speed,
        });
    }
    for array in list(value.get("arrays")) {
        hardware.memory_slots = hardware
            .memory_slots
            .max(number(array, "MemoryDevices") as usize);
    }

    for disk in list(value.get("disks")) {
        let model = text(disk, "Model");
        if !model.is_empty() {
            hardware.physical_disks.push(model);
        }
    }

    for volume in list(value.get("volumes")) {
        hardware.volumes.push(Volume {
            mount: text(volume, "DeviceID"),
            label: text(volume, "VolumeName"),
            file_system: text(volume, "FileSystem"),
            total: number(volume, "Size"),
            free: number(volume, "FreeSpace"),
        });
    }

    for adapter in list(value.get("network")) {
        let ips = match adapter.get("IPAddress") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            Some(Value::String(s)) => vec![s.clone()],
            _ => Vec::new(),
        };
        let gateway = match adapter.get("DefaultIPGateway") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect::<Vec<_>>()
                .join(", "),
            Some(Value::String(s)) => s.clone(),
            _ => String::new(),
        };
        hardware.adapters.push(Adapter {
            name: text(adapter, "Description"),
            mac: text(adapter, "MACAddress"),
            ips,
            dhcp: adapter
                .get("DHCPEnabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            gateway,
        });
    }
    hardware
}
