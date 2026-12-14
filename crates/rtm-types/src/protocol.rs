//! Wire protocol between the UI process and the monitoring agent.
//!
//! Transport: the UI spawns `rtm-agent.exe`, the agent binds `127.0.0.1:0`,
//! prints `READY <port> <token>` on standard output and waits for exactly one
//! connection. Both directions are newline-delimited JSON frames; every frame
//! is one `Event` (agent → UI) or one `Client` (UI → agent).
//!
//! The agent exits when the connection closes, so a crashed UI never leaves an
//! orphan behind. The token exists because a listening loopback port is
//! reachable by any local process: without it, another program could read the
//! snapshot or issue an `EndTasks` action. Only the parent can read the agent's
//! stdout, so the token never leaves the pair.

use std::io::{BufRead, Write};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::error::Failure;
use crate::model::{
    AppEntry, ConnInfo, HistoryRange, ServiceItem, SessionInfo, Snapshot, StartupItem,
};

/// Bumped when a frame's shape changes; both sides refuse a mismatch instead of
/// mis-parsing each other.
pub const PROTOCOL_VERSION: u32 = 1;

/// File name of the agent binary, expected next to the UI executable.
pub const AGENT_EXE: &str = "rtm-agent.exe";

pub const RELEASES_URL: &str = "https://github.com/sekzerd/RTaskManager/releases";

/// Read-only queries. Answers arrive as list/snapshot events.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// One immediate sample, regardless of the interval.
    Snapshot,
    /// Stop or resume the periodic snapshot stream.
    SetPaused {
        paused: bool,
    },
    /// Sampling period in milliseconds.
    SetInterval {
        ms: u64,
    },
    Startup,
    Services,
    Connections,
    Sessions,
    AppHistory {
        range: HistoryRange,
    },
    /// Shell icons for executables the UI has not seen yet.
    Icons {
        exes: Vec<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceCommand {
    Start,
    Stop,
    Restart,
}

/// State-changing commands. Each one answers with a matching event, so the UI
/// can report the real outcome instead of assuming success.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    EndTasks {
        pids: Vec<u32>,
        label: String,
    },
    EndTaskTree {
        pid: u32,
        label: String,
    },
    SetEfficiency {
        pids: Vec<u32>,
        label: String,
        on: bool,
    },
    SetTopmost {
        pids: Vec<u32>,
        label: String,
        on: bool,
    },
    CreateDump {
        pid: u32,
        label: String,
    },
    OpenPath {
        path: String,
    },
    SearchOnline {
        query: String,
    },
    ShowProperties {
        path: String,
    },
    RunTask {
        command: String,
    },
    Service {
        name: String,
        command: ServiceCommand,
    },
    SetStartup {
        item: StartupItem,
        enabled: bool,
    },
    Session {
        id: u32,
        user: String,
        logoff: bool,
    },
    SetTaskManagerReplaced {
        on: bool,
    },
    OpenNativeTaskManager,
    OpenServicesConsole,
    CheckUpdate,
    InstallUpdate {
        version: String,
    },
    OpenUrl {
        url: String,
    },
}

/// An icon as raw BGRA pixels; the UI wraps it in an `image::RgbaImage`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct IconData {
    pub exe: String,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl IconData {
    pub fn to_bgra(self) -> Option<(u32, u32, Vec<u8>)> {
        if self.width == 0 || self.height == 0 || self.bgra.is_empty() {
            return None;
        }
        Some((self.width, self.height, self.bgra))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// First frame: identity, capabilities and the state the UI cannot sample.
    Hello {
        protocol: u32,
        version: String,
        agent_pid: u32,
        /// WTS session the UI runs in, so the Users page can protect itself.
        session_id: u32,
        task_manager_replaced: bool,
    },
    Snapshot {
        snapshot: Box<Snapshot>,
    },
    StartupList {
        items: Vec<StartupItem>,
    },
    ServiceList {
        items: Vec<ServiceItem>,
    },
    ConnectionList {
        items: Vec<ConnInfo>,
    },
    SessionList {
        items: Vec<SessionInfo>,
    },
    AppHistory {
        range: HistoryRange,
        entries: Vec<AppEntry>,
    },
    Icons {
        icons: Vec<IconData>,
    },
    Ended {
        label: String,
        ended: u32,
        failed: u32,
        /// First error, when only one process was addressed.
        error: Option<Failure>,
    },
    Efficiency {
        label: String,
        on: bool,
        failed: u32,
        error: Option<Failure>,
    },
    Topmost {
        label: String,
        on: bool,
        error: Option<Failure>,
    },
    Dump {
        label: String,
        path: Option<String>,
        error: Option<Failure>,
    },
    Service {
        name: String,
        command: ServiceCommand,
        error: Option<Failure>,
    },
    Startup {
        name: String,
        enabled: bool,
        error: Option<Failure>,
    },
    Session {
        user: String,
        logoff: bool,
        error: Option<Failure>,
    },
    TaskStarted {
        command: String,
        error: Option<Failure>,
    },
    TaskManagerReplaced {
        on: bool,
        error: Option<Failure>,
    },
    UpdateCheck {
        version: Option<String>,
        error: Option<Failure>,
    },
    UpdateInstall {
        error: Option<Failure>,
    },
    /// A query the agent could not answer at all.
    Failure {
        failure: Failure,
    },
}

/// UI → agent: either a query or a command. One enum so the agent's reader has
/// a single decode step.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Client {
    Request(Request),
    Action(Action),
}

impl From<Request> for Client {
    fn from(request: Request) -> Self {
        Client::Request(request)
    }
}

impl From<Action> for Client {
    fn from(action: Action) -> Self {
        Client::Action(action)
    }
}

/// First line the UI sends: proves the connection comes from the parent that
/// read the token off the agent's stdout.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClientHello {
    pub protocol: u32,
    pub token: String,
}

/// What the agent prints once it is listening.
pub fn ready_line(port: u16, token: &str) -> String {
    format!("READY {port} {token}\n")
}

/// Parse `READY <port> <token>`; `None` for anything else on stdout.
pub fn parse_ready(line: &str) -> Option<(u16, String)> {
    let mut parts = line.split_whitespace();
    if parts.next()? != "READY" {
        return None;
    }
    let port = parts.next()?.parse().ok()?;
    let token = parts.next()?.to_string();
    Some((port, token))
}

pub fn write_msg<W: Write, T: Serialize>(writer: &mut W, message: &T) -> std::io::Result<()> {
    let mut bytes = serde_json::to_vec(message).map_err(std::io::Error::other)?;
    bytes.push(b'\n');
    writer.write_all(&bytes)?;
    writer.flush()
}

/// Read one frame; `Ok(None)` means the peer closed the connection.
pub fn read_msg<R: BufRead, T: DeserializeOwned>(reader: &mut R) -> std::io::Result<Option<T>> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            return serde_json::from_str(trimmed)
                .map(Some)
                .map_err(std::io::Error::other);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_line_round_trips() {
        let line = ready_line(50123, "abc123");
        assert_eq!(
            parse_ready(line.trim()),
            Some((50123, "abc123".to_string()))
        );
        assert_eq!(parse_ready("something else"), None);
        assert_eq!(parse_ready("READY not-a-port tok"), None);
    }

    #[test]
    fn frames_survive_json() {
        let mut buffer: Vec<u8> = Vec::new();
        let action = Client::from(Action::EndTasks {
            pids: vec![4, 8],
            label: "notepad.exe".into(),
        });
        write_msg(&mut buffer, &action).unwrap();
        let back: Client = read_msg(&mut buffer.as_slice()).unwrap().unwrap();
        match back {
            Client::Action(Action::EndTasks { pids, label }) => {
                assert_eq!(pids, vec![4, 8]);
                assert_eq!(label, "notepad.exe");
            }
            other => panic!("unexpected frame: {other:?}"),
        }
        assert!(read_msg::<_, Client>(&mut [].as_slice()).unwrap().is_none());
    }

    #[test]
    fn list_events_decode() {
        let mut buffer: Vec<u8> = Vec::new();
        write_msg(&mut buffer, &Event::ServiceList { items: Vec::new() }).unwrap();
        let back: Event = read_msg(&mut buffer.as_slice()).unwrap().unwrap();
        assert!(matches!(back, Event::ServiceList { items } if items.is_empty()));
    }
}
