//! Startup impact: how long each startup app took during the last boots.
//!
//! Windows records it in the `Diagnostics-Performance` log — event 101 for an
//! application that slowed a boot down — and that log is readable only by an
//! administrator. `wevtutil` reads it without a Win32 event API call of our
//! own; the query takes a second, so it runs on the list thread every few
//! minutes, not in a sample.

use std::collections::HashMap;
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const LOG: &str = "Microsoft-Windows-Diagnostics-Performance/Operational";

/// Milliseconds above which a startup app is "Medium", "High" or "Very high":
/// Task Manager's own bands, near enough.
const MEDIUM_MS: u64 = 1_000;
const HIGH_MS: u64 = 3_000;
const VERY_HIGH_MS: u64 = 10_000;

/// The boot impact of each startup executable, by lowercased file name.
///
/// Empty when the log cannot be read (no elevation), which the UI shows as an
/// empty column rather than an error: the page is useful without it.
pub fn startup_impact() -> HashMap<String, String> {
    let mut out = HashMap::new();
    let output = std::process::Command::new("wevtutil.exe")
        .args([
            "qe",
            LOG,
            "/q:*[System[(EventID=101)]]",
            "/c:40",
            "/rd:true",
            "/f:xml",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output();
    let Ok(output) = output else { return out };
    if !output.status.success() {
        return out;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut slowest: HashMap<String, u64> = HashMap::new();
    for event in text.split("<Event ").skip(1) {
        let name = field(event, "Name").or_else(|| field(event, "FriendlyName"));
        let time = field(event, "TotalTime")
            .or_else(|| field(event, "DegradationTime"))
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let Some(name) = name else { continue };
        let entry = slowest.entry(name.to_lowercase()).or_insert(0);
        if time > *entry {
            *entry = time;
        }
    }
    for (name, ms) in slowest {
        out.insert(name, label(ms).to_string());
    }
    out
}

/// The band a duration falls in, as the English key the UI translates.
fn label(ms: u64) -> &'static str {
    if ms >= VERY_HIGH_MS {
        "Very high"
    } else if ms >= HIGH_MS {
        "High"
    } else if ms >= MEDIUM_MS {
        "Medium"
    } else {
        "Low"
    }
}

/// The text of the `<Data Name="name">…</Data>` field of an event.
fn field(event: &str, name: &str) -> Option<String> {
    let open = format!("<Data Name=\"{name}\">");
    let start = event.find(&open)? + open.len();
    let rest = &event[start..];
    let end = rest.find("</Data>")?;
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}
