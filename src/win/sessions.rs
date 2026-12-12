//! Logged-on Windows sessions (the Users page) and their controls.

#[derive(Clone, Debug, Default)]
pub struct SessionInfo {
    pub id: u32,
    pub user: String,
    pub client: String,
    /// English source key for the connection state.
    pub state: String,
}

pub fn list_sessions() -> Vec<SessionInfo> {
    use windows::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_SESSION_INFOW, WTSClientName, WTSConnectState,
        WTSEnumerateSessionsW, WTSFreeMemory, WTSQuerySessionInformationW, WTSUserName,
    };

    let mut out = Vec::new();
    let mut sessions: *mut WTS_SESSION_INFOW = std::ptr::null_mut();
    let mut count = 0u32;
    unsafe {
        if WTSEnumerateSessionsW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            0,
            1,
            &mut sessions,
            &mut count,
        )
        .is_err()
        {
            return out;
        }
        let items = std::slice::from_raw_parts(sessions, count as usize);
        for item in items {
            let mut state = 0u32;
            let mut bytes = 0u32;
            let mut buffer = windows::core::PWSTR::null();
            let query_string = |class| -> String {
                let mut ptr = windows::core::PWSTR::null();
                let mut len = 0u32;
                if WTSQuerySessionInformationW(
                    Some(WTS_CURRENT_SERVER_HANDLE),
                    item.SessionId,
                    class,
                    &mut ptr,
                    &mut len,
                )
                .is_ok()
                    && !ptr.is_null()
                {
                    let value = ptr.to_string().unwrap_or_default();
                    WTSFreeMemory(ptr.0 as *mut _);
                    value
                } else {
                    String::new()
                }
            };
            let user = query_string(WTSUserName);
            let client = query_string(WTSClientName);
            if WTSQuerySessionInformationW(
                Some(WTS_CURRENT_SERVER_HANDLE),
                item.SessionId,
                WTSConnectState,
                &mut buffer,
                &mut bytes,
            )
            .is_ok()
                && !buffer.is_null()
            {
                state = *(buffer.0 as *const u32);
                WTSFreeMemory(buffer.0 as *mut _);
            }
            out.push(SessionInfo {
                id: item.SessionId,
                user,
                client,
                state: session_state_label(state).to_string(),
            });
        }
        WTSFreeMemory(sessions as *mut _);
    }
    out.sort_by_key(|s| s.id);
    out
}

fn session_state_label(state: u32) -> &'static str {
    // English source keys; the Users page translates them.
    match state {
        0 => "Active",
        1 => "Connected",
        2 => "Connect query",
        3 => "Shadowing",
        4 => "Disconnected",
        5 => "Idle",
        6 => "Listening",
        7 => "Reset",
        8 => "Down",
        9 => "Initializing",
        _ => "Unknown",
    }
}

/// The WTS session this process itself runs in (used to guard logoff).
pub fn current_session_id() -> u32 {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    let mut id = 0u32;
    unsafe {
        let _ = ProcessIdToSessionId(GetCurrentProcessId(), &mut id);
    }
    id
}

pub fn disconnect_session(session_id: u32) -> Result<(), String> {
    use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTSDisconnectSession};
    unsafe { WTSDisconnectSession(Some(WTS_CURRENT_SERVER_HANDLE), session_id, false) }
        .map_err(|e| e.to_string())
}

pub fn logoff_session(session_id: u32) -> Result<(), String> {
    use windows::Win32::System::RemoteDesktop::{WTS_CURRENT_SERVER_HANDLE, WTSLogoffSession};
    unsafe { WTSLogoffSession(Some(WTS_CURRENT_SERVER_HANDLE), session_id, false) }
        .map_err(|e| e.to_string())
}
