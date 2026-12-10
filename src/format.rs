//! Small formatting helpers shared by the pages.

pub fn bytes(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = value as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", value, UNITS[0])
    } else {
        format!("{:.1} {}", v, UNITS[i])
    }
}

/// Compact form for narrow grid cells: "512MB", "3.1GB".
pub fn bytes_compact(value: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut v = value as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} B", value)
    } else if v >= 100.0 {
        format!("{:.0} {}", v, UNITS[i])
    } else {
        format!("{:.1} {}", v, UNITS[i])
    }
}

pub fn rate(bytes_per_sec: u64) -> String {
    format!("{}/s", bytes(bytes_per_sec))
}

/// Disk throughput the way Task Manager prints it, e.g. "0 MB/s", "3.6 MB/s".
pub fn rate_or_zero(bytes_per_sec: u64) -> String {
    if bytes_per_sec == 0 {
        return "0 MB/s".to_string();
    }
    let mb = bytes_per_sec as f64 / 1_048_576.0;
    if mb >= 0.1 {
        format!("{mb:.1} MB/s")
    } else {
        format!("{:.0} KB/s", bytes_per_sec as f64 / 1024.0)
    }
}

pub fn percent(value: f32) -> String {
    if value < 0.05 {
        "0%".to_string()
    } else if value < 10.0 {
        format!("{:.1}%", value)
    } else {
        format!("{:.0}%", value)
    }
}

/// Cumulative CPU time: hours are not folded into days, because Task Manager's
/// App history shows e.g. "61:12:03" rather than "2 days 13:12:03".
pub fn cpu_time(seconds: u64) -> String {
    let h = seconds / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    format!("{h}:{m:02}:{s:02}")
}

pub fn duration(seconds: u64) -> String {
    let d = seconds / 86_400;
    let h = (seconds % 86_400) / 3600;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    if d > 0 {
        let clock = format!("{:02}:{:02}:{:02}", h, m, s);
        let key = if d == 1 { "{} day {}" } else { "{} days {}" };
        crate::i18n::tr_args(key, &[&d.to_string(), &clock])
    } else {
        format!("{:02}:{:02}:{:02}", h, m, s)
    }
}

pub fn uptime(seconds: u64) -> String {
    let d = seconds / 86_400;
    let h = (seconds % 86_400) / 3600;
    let m = (seconds % 3600) / 60;
    if d > 0 {
        let clock = format!("{}:{:02}", h, m);
        let key = if d == 1 { "{} day {}" } else { "{} days {}" };
        crate::i18n::tr_args(key, &[&d.to_string(), &clock])
    } else {
        format!("{}:{:02}", h, m)
    }
}

pub fn start_time(epoch: u64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(epoch as i64, 0) {
        chrono::LocalResult::Single(t) => t.format("%Y/%m/%d %H:%M:%S").to_string(),
        _ => "-".to_string(),
    }
}

pub fn host_label(host: &str) -> String {
    if host.is_empty() { "localhost".into() } else { host.to_string() }
}
