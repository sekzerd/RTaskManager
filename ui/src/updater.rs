//! Self-update against GitHub releases.
//!
//! A check reads the newest release's `latest.json` index
//! (`releases/latest/download/latest.json`), which names the exe, its SHA-256
//! and size; releases published before the index existed fall back to the
//! GitHub API. The network work runs on worker threads with `ureq` (blocking HTTP, no JS
//! fetch) so a slow proxy never blocks a frame; events come back to the UI
//! thread over a channel polled by the app's timer loop. Manual checks show
//! the new version in Settings, while automatic updates download the new
//! `RTaskManager-v<version>.exe`, swap it in place of the running executable
//! and restart. An explicit proxy can be set in Settings; an empty proxy
//! follows the system (WinINET) proxy.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use nsh_core::element::desktop::restart;
use nsh_core::prelude::*;
use serde_json::Value;

use crate::settings::{Settings, settings};
use crate::sys;

const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/sekzerd/RTaskManager/releases/latest";
/// The update index published with every release; GitHub redirects this to the
/// newest release's asset.
const LATEST_MANIFEST: &str =
    "https://github.com/sekzerd/RTaskManager/releases/latest/download/latest.json";
const LATEST_DOWNLOAD: &str = "https://github.com/sekzerd/RTaskManager/releases/latest/download";
const USER_AGENT: &str = concat!("RTaskManager/", env!("CARGO_PKG_VERSION"));
/// How often the background updater checks once automatic updates are on.
const AUTO_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const AUTO_DELAY: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Installing,
    Error,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct State {
    pub phase: Phase,
    pub version: String,
    pub progress: u32,
    pub error: String,
    pub url: String,
    pub digest: String,
    pub size: u64,
}

impl State {
    /// A manual update is only offered for a real release asset.
    pub fn installable(&self) -> bool {
        !self.url.is_empty() && matches!(self.phase, Phase::Available)
    }
}

pub fn state() -> State {
    global::<State>().get()
}

fn set_state(f: impl FnOnce(&mut State)) {
    global::<State>().update(f);
}

#[derive(Clone, Debug)]
struct Available {
    version: String,
    url: String,
    digest: String,
    size: u64,
}

enum Event {
    Checked {
        result: Result<Option<Available>, String>,
        auto: bool,
    },
    Progress(u32),
    Installing,
    Installed,
    Failed {
        error: String,
        auto: bool,
    },
}

type Channel = (Sender<Event>, Mutex<Receiver<Event>>);

fn channel_pair() -> &'static Channel {
    static CHANNEL: OnceLock<Channel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (tx, rx) = channel();
        (tx, Mutex::new(rx))
    })
}

fn send(event: Event) {
    let _ = channel_pair().0.send(event);
}

fn drain() -> Vec<Event> {
    let (_, rx) = channel_pair();
    let Ok(rx) = rx.lock() else {
        return Vec::new();
    };
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

/// The version this build runs, from the app metadata with `nsh.json` as the
/// development-run fallback.
pub fn current_version() -> String {
    if let Some(version) = app_info().and_then(|info| info.version) {
        return version;
    }
    serde_json::from_str::<Value>(include_str!("../nsh.json"))
        .ok()
        .and_then(|json| {
            json.get("version")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "0.0.0".to_owned())
}

fn is_development() -> bool {
    app_info().is_some_and(|info| info.development)
}

fn busy() -> bool {
    matches!(
        state().phase,
        Phase::Checking | Phase::Downloading | Phase::Installing
    )
}

/// Starts the event pump and the automatic-update schedule. Called once from
/// the root component's body.
pub fn start() {
    let _ = channel_pair();
    cleanup_old_exe();
    spawn(async move {
        let mut next_auto = Instant::now() + AUTO_DELAY;
        loop {
            timer(Duration::from_millis(120)).await;
            for event in drain() {
                handle(event);
            }
            let settings = settings().get();
            if settings.auto_update && !is_development() && !busy() && Instant::now() >= next_auto {
                next_auto = Instant::now() + AUTO_INTERVAL;
                start_check(settings, true);
            }
        }
    });
}

fn handle(event: Event) {
    match event {
        Event::Checked { result, auto } => match result {
            Ok(None) => set_state(|s| {
                s.phase = Phase::Current;
                s.error.clear();
                s.progress = 0;
            }),
            Ok(Some(available)) => {
                set_state(|s| {
                    s.phase = Phase::Available;
                    s.version = available.version.clone();
                    s.url = available.url.clone();
                    s.digest = available.digest.clone();
                    s.size = available.size;
                    s.error.clear();
                    s.progress = 0;
                });
                if auto {
                    let settings = settings().get();
                    begin_install(settings, available, true);
                }
            }
            Err(error) => {
                if auto {
                    set_state(|s| s.phase = Phase::Idle);
                } else {
                    set_state(|s| {
                        s.error = error;
                        s.phase = Phase::Error;
                    });
                }
            }
        },
        Event::Progress(percent) => set_state(|s| {
            s.phase = Phase::Downloading;
            s.progress = percent;
        }),
        Event::Installing => set_state(|s| {
            s.phase = Phase::Installing;
            s.progress = 100;
        }),
        Event::Installed => {
            set_state(|s| s.phase = Phase::Installing);
            restart();
        }
        Event::Failed { error, auto } => {
            if auto {
                set_state(|s| s.phase = Phase::Idle);
            } else {
                set_state(|s| {
                    s.error = error;
                    s.phase = Phase::Error;
                });
            }
        }
    }
}

/// Check GitHub now, from the button in Settings.
pub fn check_now() {
    start_check(settings().get(), false);
}

/// Download and install the version the last check found, from the button in
/// Settings.
pub fn install_now() {
    let current = state();
    if current.phase != Phase::Available || current.url.is_empty() {
        return;
    }
    let available = Available {
        version: current.version.clone(),
        url: current.url.clone(),
        digest: current.digest.clone(),
        size: current.size,
    };
    begin_install(settings().get(), available, false);
}

fn start_check(settings: Settings, auto: bool) {
    if busy() {
        return;
    }
    set_state(|s| {
        s.phase = Phase::Checking;
        s.error.clear();
    });
    let current = current_version();
    std::thread::spawn(move || {
        let result = check_latest(&settings, &current);
        send(Event::Checked { result, auto });
    });
}

fn begin_install(settings: Settings, available: Available, auto: bool) {
    let dir = data_dir().unwrap_or_else(|| std::env::temp_dir().join("RTaskManager"));
    set_state(|s| {
        s.phase = Phase::Downloading;
        s.progress = 0;
        s.error.clear();
        s.version = available.version.clone();
        s.url = available.url.clone();
        s.digest = available.digest.clone();
        s.size = available.size;
    });
    std::thread::spawn(move || {
        if let Err(error) = download_and_install(&settings, &available, &dir) {
            send(Event::Failed { error, auto });
        }
    });
}

/* ------------------------------------------------------------- networking */

fn proxy_url(settings: &Settings) -> Option<String> {
    let custom = settings.proxy.trim();
    if !custom.is_empty() {
        return Some(normalize_proxy(custom));
    }
    sys::system_proxy().map(|proxy| normalize_proxy(&proxy))
}

fn normalize_proxy(proxy: &str) -> String {
    let proxy = proxy.trim();
    if proxy.contains("://") {
        proxy.to_owned()
    } else {
        format!("http://{proxy}")
    }
}

fn download_url(settings: &Settings, url: &str) -> String {
    let mirror = settings.github_mirror.trim().trim_end_matches('/');
    if mirror.is_empty() || !url.starts_with("https://github.com/") {
        url.to_owned()
    } else {
        format!("{mirror}/{url}")
    }
}

fn http_agent(settings: &Settings, timeout: Duration) -> Result<ureq::Agent, String> {
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .user_agent(USER_AGENT);
    // ureq defaults to Rustls whatever features are enabled; on Windows the
    // build carries native-tls (SChannel) only, so pick it explicitly and
    // verify against the system certificate store.
    #[cfg(target_os = "windows")]
    {
        config = config.tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        );
    }
    if let Some(proxy) = proxy_url(settings) {
        let parsed = ureq::Proxy::new(&proxy).map_err(|error| format!("proxy {proxy}: {error}"))?;
        config = config.proxy(Some(parsed));
    }
    Ok(config.build().into())
}

fn get_text(agent: &ureq::Agent, url: &str) -> Result<String, String> {
    let mut response = agent
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .map_err(|error| error.to_string())
}

fn check_latest(settings: &Settings, current: &str) -> Result<Option<Available>, String> {
    let agent = http_agent(settings, Duration::from_secs(20))?;
    // Preferred: the release index `latest.json`, which names the exe and its
    // SHA-256 and costs no GitHub API quota.
    if let Ok(body) = fetch_text(&agent, settings, LATEST_MANIFEST)
        && let Ok(json) = serde_json::from_str::<Value>(&body)
        && let Ok(available) = available_from_manifest(&json, current)
    {
        return Ok(available);
    }
    // Releases before the index existed only have the API.
    let body = fetch_text(&agent, settings, LATEST_RELEASE_API)?;
    let json: Value = serde_json::from_str(&body).map_err(|error| error.to_string())?;
    available_from_release(&json, current)
}

fn fetch_text(agent: &ureq::Agent, settings: &Settings, url: &str) -> Result<String, String> {
    match get_text(agent, url) {
        Ok(body) => Ok(body),
        Err(direct_error) => {
            let mirror = settings.github_mirror.trim().trim_end_matches('/');
            if mirror.is_empty() {
                return Err(direct_error);
            }
            get_text(agent, &format!("{mirror}/{url}")).map_err(|_| direct_error)
        }
    }
}

fn available_from_manifest(json: &Value, current: &str) -> Result<Option<Available>, String> {
    let version = json
        .get("version")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Update index has no version".to_owned())?
        .trim_start_matches(['v', 'V'])
        .to_owned();
    if !version_is_newer(&version, current) {
        return Ok(None);
    }
    let file = json.get("file").and_then(|v| v.as_str()).unwrap_or("");
    let url = json
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::to_owned)
        .or_else(|| (!file.is_empty()).then(|| format!("{LATEST_DOWNLOAD}/{file}")))
        .ok_or_else(|| "Update index names no file".to_owned())?;
    let digest = json
        .get("sha256")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches("sha256:")
        .to_owned();
    let size = json.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    Ok(Some(Available {
        version,
        url,
        digest,
        size,
    }))
}

fn available_from_release(json: &Value, current: &str) -> Result<Option<Available>, String> {
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Release response has no tag_name".to_owned())?;
    let version = tag.trim_start_matches(['v', 'V']).to_owned();
    if !version_is_newer(&version, current) {
        return Ok(None);
    }
    let assets = json
        .get("assets")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Release response has no assets".to_owned())?;
    let wanted = [
        format!("RTaskManager-v{version}.exe"),
        format!("RTaskManager-{version}.exe"),
    ];
    let asset = assets
        .iter()
        .find(|asset| {
            asset
                .get("name")
                .and_then(|v| v.as_str())
                .is_some_and(|name| wanted.iter().any(|want| want == name))
        })
        .or_else(|| {
            assets.iter().find(|asset| {
                asset
                    .get("name")
                    .and_then(|v| v.as_str())
                    .is_some_and(|name| {
                        name.starts_with("RTaskManager-") && name.ends_with("-single.exe")
                    })
            })
        })
        .ok_or_else(|| format!("Release {version} has no standalone exe"))?;
    let url = asset
        .get("browser_download_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("Release {version} has no download URL"))?
        .to_owned();
    let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
    let digest = asset
        .get("digest")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim_start_matches("sha256:")
        .to_owned();
    Ok(Some(Available {
        version,
        url,
        digest,
        size,
    }))
}

fn download_and_install(
    settings: &Settings,
    available: &Available,
    data_dir: &Path,
) -> Result<(), String> {
    let agent = http_agent(settings, Duration::from_secs(600))?;
    let url = download_url(settings, &available.url);
    let mut response = agent
        .get(&url)
        .header("Accept", "application/octet-stream")
        .call()
        .map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("HTTP {status}"));
    }
    let dir = data_dir.join("updates");
    std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    let temp = dir.join("rtaskmanager-update.exe");
    let _ = std::fs::remove_file(&temp);
    let mut file = std::fs::File::create(&temp).map_err(|error| error.to_string())?;
    let total = available.size;
    let mut reader = response
        .body_mut()
        .with_config()
        .limit(300 * 1024 * 1024)
        .reader();
    let mut buffer = [0u8; 64 * 1024];
    let mut done: u64 = 0;
    let mut last_percent = 0u32;
    let mut last_emit = Instant::now();
    loop {
        let read =
            std::io::Read::read(&mut reader, &mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        std::io::Write::write_all(&mut file, &buffer[..read]).map_err(|error| error.to_string())?;
        done += read as u64;
        if let Some(percent) = (done * 100).checked_div(total) {
            let percent = percent.min(100) as u32;
            if percent != last_percent
                && (percent == 100 || last_emit.elapsed() >= Duration::from_millis(150))
            {
                last_percent = percent;
                last_emit = Instant::now();
                send(Event::Progress(percent));
            }
        }
    }
    drop(file);
    if total > 0 && done != total {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("Download incomplete: {done} of {total} bytes"));
    }
    if done < 1_000_000 {
        let _ = std::fs::remove_file(&temp);
        return Err(format!("Downloaded file is too small ({done} bytes)"));
    }
    if !available.digest.is_empty() {
        let bytes = std::fs::read(&temp).map_err(|error| error.to_string())?;
        let actual = sha256_hex(&bytes);
        if !actual.eq_ignore_ascii_case(&available.digest) {
            let _ = std::fs::remove_file(&temp);
            return Err("Downloaded file failed its SHA-256 check".to_owned());
        }
    }
    send(Event::Progress(100));
    send(Event::Installing);
    replace_running_exe(&temp)?;
    send(Event::Installed);
    Ok(())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};

    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn backup_path(current: &Path) -> PathBuf {
    let stem = current
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("RTaskManager");
    current.with_file_name(format!("{stem}.old.exe"))
}

fn replace_running_exe(new_exe: &Path) -> Result<(), String> {
    let current = std::env::current_exe().map_err(|error| error.to_string())?;
    let backup = backup_path(&current);
    let _ = std::fs::remove_file(&backup);
    std::fs::rename(&current, &backup)
        .map_err(|error| format!("Cannot replace the running app: {error}"))?;
    if let Err(error) = std::fs::copy(new_exe, &current) {
        let _ = std::fs::rename(&backup, &current);
        return Err(format!("Cannot write the updated app: {error}"));
    }
    let _ = std::fs::remove_file(new_exe);
    Ok(())
}

fn cleanup_old_exe() {
    let Ok(current) = std::env::current_exe() else {
        return;
    };
    let _ = std::fs::remove_file(backup_path(&current));
}

/// Dotted numeric comparison; `0.2.10` is newer than `0.2.9`.
pub fn version_is_newer(remote: &str, current: &str) -> bool {
    fn parts(version: &str) -> VecDeque<u32> {
        version
            .trim_start_matches(['v', 'V'])
            .split(['.', '-'])
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse()
                    .unwrap_or(0)
            })
            .collect()
    }
    let mut remote = parts(remote);
    let mut current = parts(current);
    loop {
        let left = remote.pop_front().unwrap_or(0);
        let right = current.pop_front().unwrap_or(0);
        if left != right {
            return left > right;
        }
        if remote.is_empty() && current.is_empty() {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_versions_compare_numerically() {
        assert!(version_is_newer("0.2.10", "0.2.9"));
        assert!(version_is_newer("v0.3.0", "0.2.9"));
        assert!(!version_is_newer("0.2.8", "0.2.9"));
        assert!(!version_is_newer("0.2.9", "0.2.9"));
    }

    #[test]
    fn proxies_get_a_scheme() {
        assert_eq!(normalize_proxy("127.0.0.1:7890"), "http://127.0.0.1:7890");
        assert_eq!(
            normalize_proxy("socks5://127.0.0.1:1080"),
            "socks5://127.0.0.1:1080"
        );
        assert_eq!(
            normalize_proxy(" http://127.0.0.1:10808 "),
            "http://127.0.0.1:10808"
        );
    }

    #[test]
    fn mirror_prefixes_github_downloads_only() {
        let mut settings = Settings::default();
        assert_eq!(
            download_url(
                &settings,
                "https://github.com/a/b/releases/download/v1/x.exe"
            ),
            "https://github.com/a/b/releases/download/v1/x.exe"
        );
        settings.github_mirror = "https://ghfast.top/".to_owned();
        assert_eq!(
            download_url(
                &settings,
                "https://github.com/a/b/releases/download/v1/x.exe"
            ),
            "https://ghfast.top/https://github.com/a/b/releases/download/v1/x.exe"
        );
        assert_eq!(
            download_url(&settings, "https://api.github.com/repos/a/b"),
            "https://api.github.com/repos/a/b"
        );
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn update_agent_uses_schannel() {
        // The Windows build has only ureq's native-tls feature, while ureq's
        // default provider is Rustls (which panics on the first https call).
        let agent = http_agent(&Settings::default(), Duration::from_secs(5)).unwrap();
        assert_eq!(
            agent.config().tls_config().provider(),
            ureq::tls::TlsProvider::NativeTls
        );
    }

    #[test]
    fn reads_the_update_index() {
        let json: Value = serde_json::from_str(
            r#"{
              "version": "0.3.4",
              "file": "RTaskManager-v0.3.4.exe",
              "sha256": "sha256:abc123",
              "size": 42
            }"#,
        )
        .unwrap();
        let available = available_from_manifest(&json, "0.3.3").unwrap().unwrap();
        assert_eq!(available.version, "0.3.4");
        assert_eq!(
            available.url,
            "https://github.com/sekzerd/RTaskManager/releases/latest/download/RTaskManager-v0.3.4.exe"
        );
        assert_eq!(available.digest, "abc123");
        assert_eq!(available.size, 42);
        assert!(available_from_manifest(&json, "0.3.4").unwrap().is_none());
    }

    #[test]
    fn manifest_url_wins_over_the_file_name() {
        let json: Value = serde_json::from_str(
            r#"{
              "version": "0.3.4",
              "file": "ignored.exe",
              "url": "https://mirror.example/RTaskManager-v0.3.4.exe"
            }"#,
        )
        .unwrap();
        let available = available_from_manifest(&json, "0.3.3").unwrap().unwrap();
        assert_eq!(
            available.url,
            "https://mirror.example/RTaskManager-v0.3.4.exe"
        );
    }

    #[test]
    fn reads_the_v_prefixed_asset() {
        let json: Value = serde_json::from_str(
            r#"{
              "tag_name": "v0.3.4",
              "assets": [
                {"name": "RTaskManager-v0.3.4.exe", "browser_download_url": "https://example/v", "size": 9, "digest": "sha256:def"}
              ]
            }"#,
        )
        .unwrap();
        let available = available_from_release(&json, "0.3.3").unwrap().unwrap();
        assert_eq!(available.version, "0.3.4");
        assert_eq!(available.url, "https://example/v");
        assert_eq!(available.digest, "def");
        assert_eq!(available.size, 9);
    }

    #[test]
    fn reads_the_standalone_asset_from_a_release() {
        let json: Value = serde_json::from_str(
            r#"{
              "tag_name": "v0.2.9",
              "assets": [
                {"name": "RTaskManager-0.2.9-windows-x86_64.zip", "browser_download_url": "https://example/zip", "size": 1},
                {"name": "RTaskManager-0.2.9.exe", "browser_download_url": "https://example/exe", "size": 123, "digest": "sha256:abc"}
              ]
            }"#,
        )
        .unwrap();
        let available = available_from_release(&json, "0.2.8").unwrap().unwrap();
        assert_eq!(available.version, "0.2.9");
        assert_eq!(available.url, "https://example/exe");
        assert_eq!(available.digest, "abc");
        assert_eq!(available.size, 123);
        assert!(available_from_release(&json, "0.2.9").unwrap().is_none());
    }
}
