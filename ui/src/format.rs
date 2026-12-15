//! Number and time formatting, in the units Task Manager's columns use.

use chrono::{Local, TimeZone};

pub fn bytes(value: u64) -> String {
    if value == 0 {
        return "0 MB".to_owned();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut index = 0usize;
    let mut rest = value as f64;
    while rest >= 1024.0 && index < units.len() - 1 {
        rest /= 1024.0;
        index += 1;
    }
    let digits = if rest >= 100.0 { 0 } else { 1 };
    if index == 0 {
        format!("{:.0} {}", rest, units[index])
    } else {
        format!("{:.*} {}", digits, rest, units[index])
    }
}

/// A byte rate, as the Network columns show it.
pub fn rate(value: u64) -> String {
    if value == 0 {
        return "0 Mbps".to_owned();
    }
    let mbps = (value as f64 * 8.0) / 1_000_000.0;
    if mbps < 1.0 {
        format!("{:.0} Kbps", value as f64 / 1024.0)
    } else {
        format!("{mbps:.1} Mbps")
    }
}

pub fn percent(value: f32, digits: usize) -> String {
    if !value.is_finite() {
        return format!("{:.*}%", digits, 0.0);
    }
    format!("{:.*}%", digits, value)
}

pub fn mhz(value: u64) -> String {
    if value >= 1000 {
        format!("{:.2} GHz", value as f64 / 1000.0)
    } else {
        format!("{value} MHz")
    }
}

pub fn duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0:00:00".to_owned();
    }
    let total = seconds.floor() as u64;
    let days = total / 86_400;
    let hours = (total % 86_400) / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    let clock = format!("{hours}:{minutes:02}:{secs:02}");
    if days > 0 {
        format!("{days}d {clock}")
    } else {
        clock
    }
}

/// Seconds of CPU time, as App history's column shows it.
pub fn cpu_time(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    if hours > 0 {
        format!("{hours} h {minutes} min")
    } else if minutes > 0 {
        format!("{minutes} min {} s", total % 60)
    } else {
        format!("{total} s")
    }
}

pub fn start_moment(unix: u64) -> String {
    if unix == 0 {
        return String::new();
    }
    match Local.timestamp_opt(unix as i64, 0).single() {
        Some(date) => {
            use chrono::{Datelike, Timelike};
            format!(
                "{}/{} {:02}:{:02}",
                date.month(),
                date.day(),
                date.hour(),
                date.minute()
            )
        }
        None => String::new(),
    }
}

/// A stable color for a letter tile, so a group keeps its color.
pub fn tile_color(seed: &str) -> u32 {
    const PALETTE: [u32; 8] = [
        0x0F6CBD, 0x8764B8, 0x038387, 0xC239B3, 0xCA5010, 0x498205, 0x986F0B, 0x986F0B,
    ];
    let mut hash: i64 = 0;
    for code in seed.encode_utf16() {
        hash = (hash * 31 + code as i64) % 100_000;
    }
    PALETTE[(hash.unsigned_abs() as usize) % PALETTE.len()]
}

/// A cache level as CPUs describe it: `48 KB`, or `8 × 48 KB` for 8 caches.
pub fn cache_size(total: u64, count: usize) -> String {
    if total == 0 {
        return "—".to_owned();
    }
    let each = if count > 0 {
        total / count as u64
    } else {
        total
    };
    if count > 1 {
        format!("{count} × {}", bytes(each))
    } else {
        bytes(each)
    }
}
