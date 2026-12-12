//! TCP and UDP endpoints owned by local processes.

#[derive(Clone, Debug, Default)]
pub struct ConnInfo {
    pub protocol: String,
    pub local: String,
    pub remote: String,
    pub state: String,
    pub pid: u32,
    pub process: String,
}

pub fn list_connections() -> Vec<ConnInfo> {
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::Networking::WinSock::AF_INET;

    let mut out = Vec::new();
    let af = AF_INET.0 as u32;
    unsafe {
        // TCP endpoints.
        let mut size = 0u32;
        let _ = GetExtendedTcpTable(
            None,
            &mut size,
            false,
            af,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            if GetExtendedTcpTable(
                Some(buf.as_mut_ptr() as *mut _),
                &mut size,
                false,
                af,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            ) == 0
            {
                let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(
                    table.table.as_ptr(),
                    table.dwNumEntries as usize,
                );
                for row in rows {
                    out.push(ConnInfo {
                        protocol: "TCP".into(),
                        local: format_ip(row.dwLocalAddr, row.dwLocalPort),
                        remote: if row.dwRemoteAddr == 0 {
                            "*".into()
                        } else {
                            format_ip(row.dwRemoteAddr, row.dwRemotePort)
                        },
                        state: tcp_state(row.dwState),
                        pid: row.dwOwningPid,
                        process: String::new(),
                    });
                }
            }
        }

        // UDP listeners.
        let mut size = 0u32;
        let _ = GetExtendedUdpTable(
            None,
            &mut size,
            false,
            af,
            UDP_TABLE_OWNER_PID,
            0,
        );
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            if GetExtendedUdpTable(
                Some(buf.as_mut_ptr() as *mut _),
                &mut size,
                false,
                af,
                UDP_TABLE_OWNER_PID,
                0,
            ) == 0
            {
                let table = &*(buf.as_ptr() as *const MIB_UDPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(
                    table.table.as_ptr(),
                    table.dwNumEntries as usize,
                );
                for row in rows {
                    out.push(ConnInfo {
                        protocol: "UDP".into(),
                        local: format_ip(row.dwLocalAddr, row.dwLocalPort),
                        remote: "*".into(),
                        state: "Listen".into(),
                        pid: row.dwOwningPid,
                        process: String::new(),
                    });
                }
            }
        }
    }
    out
}

fn format_ip(addr: u32, port: u32) -> String {
    let ip = std::net::Ipv4Addr::from(u32::from_be(addr));
    let port = u16::from_be((port & 0xFFFF) as u16);
    format!("{ip}:{port}")
}

fn tcp_state(state: u32) -> String {
    // English source keys; the connections page translates them for display.
    match state {
        1 => "Closed",
        2 => "Listen",
        3 => "SYN sent",
        4 => "SYN received",
        5 => "Established",
        6 => "FIN wait 1",
        7 => "FIN wait 2",
        8 => "Close wait",
        9 => "Closing",
        10 => "Last ack",
        11 => "Time wait",
        12 => "Delete TCB",
        _ => "Unknown",
    }
    .to_string()
}
