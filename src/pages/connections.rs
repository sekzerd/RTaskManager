//! Connections page — process / PID / protocol / local and remote endpoints,
//! zebra-striped rows and the Windows 11 context menu.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _,
    menu::{ContextMenuExt as _, PopupMenu},
};
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;
use crate::pages::list::{
    ListColumn, copy_item, list_header, list_page, list_row, menu_item, muted_cell, name_cell,
    order_cells,
};
use crate::ui::page_heading;
use crate::z::zp;

pub(crate) const TABLE: &str = "connections";

pub(crate) const COLUMNS: &[ListColumn] = &[
    ListColumn::new("process", "Process", 130., false),
    ListColumn::new("pid", "PID", 50., false),
    ListColumn::new("protocol", "Protocol", 50., false),
    ListColumn::new("local", "Local address", 95., false),
    ListColumn::new("lport", "Local port", 56., false),
    ListColumn::new("remote", "Remote address", 100., false),
    ListColumn::new("rport", "Remote port", 56., false),
    ListColumn::new("state", "Status", 0., false),
];

fn conn_key(conn: &crate::win::ConnInfo) -> String {
    format!(
        "{}|{}|{}|{}",
        conn.pid, conn.protocol, conn.local, conn.remote
    )
}

impl TaskManager {
    pub(crate) fn reload_connections(&mut self, cx: &mut Context<Self>) {
        self.connections = crate::win::list_connections();
        let procs = self.snap.procs.clone();
        let mut names: std::collections::HashMap<u32, String> = std::collections::HashMap::new();
        for p in &procs {
            names.insert(p.pid, p.name.clone());
        }
        for c in &mut self.connections {
            if let Some(name) = names.get(&c.pid) {
                c.process = name.clone();
            }
        }
        self.connections
            .sort_by(|a, b| a.pid.cmp(&b.pid).then(a.local.cmp(&b.local)));
        cx.notify();
    }

    pub(crate) fn terminate_pid(&mut self, pid: u32, cx: &mut Context<Self>) {
        if pid <= 4 {
            self.toast(i18n::tr("This process cannot be ended"), true, cx);
            return;
        }
        match crate::win::terminate_process(pid) {
            Ok(()) => self.toast(i18n::tr_args("Ended {}", &[&pid.to_string()]), false, cx),
            Err(error) => self.toast(error, true, cx),
        }
        self.refresh_now(cx);
    }

    pub(crate) fn open_pid_location(&mut self, pid: u32, cx: &mut Context<Self>) {
        let exe = self
            .snap
            .procs
            .iter()
            .find(|p| p.pid == pid)
            .map(|p| p.exe.clone())
            .unwrap_or_default();
        if exe.is_empty() {
            self.toast(i18n::tr("Cannot locate the process executable"), true, cx);
            return;
        }
        if let Err(error) = crate::win::open_file_location(&exe) {
            self.toast(error, true, cx);
        }
    }

    pub(crate) fn show_pid_properties(&mut self, pid: u32, cx: &mut Context<Self>) {
        let exe = self
            .snap
            .procs
            .iter()
            .find(|p| p.pid == pid)
            .map(|p| p.exe.clone())
            .unwrap_or_default();
        if let Err(error) = crate::win::show_properties(&exe) {
            self.toast(error, true, cx);
        }
    }

    pub(crate) fn render_connections(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let order = self.column_order(TABLE);
        let sort = self.column_sort(TABLE);
        let mut conns = self.connections.clone();
        let selected_key = self.selected_connection.clone();
        let weak = cx.entity().downgrade();
        let app = Some(weak.clone());
        let header = list_header(&theme, TABLE, COLUMNS, &order, sort.clone(), &app);

        if let Some((key, descending)) = &sort {
            conns.sort_by(|a, b| {
                let ord = match key.as_str() {
                    "pid" => a.pid.cmp(&b.pid),
                    "protocol" => a.protocol.cmp(&b.protocol),
                    "local" | "lport" => a.local.cmp(&b.local),
                    "remote" | "rport" => a.remote.cmp(&b.remote),
                    "state" => a.state.cmp(&b.state),
                    _ => a.process.to_lowercase().cmp(&b.process.to_lowercase()),
                };
                if *descending { ord.reverse() } else { ord }
            });
        }

        let rows: Vec<AnyElement> = conns
            .iter()
            .enumerate()
            .map(|(ix, conn)| {
                let (local_addr, local_port) = split_addr(&conn.local);
                let (remote_addr, remote_port) = split_addr(&conn.remote);
                let row_key = conn_key(conn);
                let selected = selected_key.as_deref() == Some(row_key.as_str());
                let menu_conn = conn.clone();
                let menu_app = weak.clone();
                // `state` holds the English key, so compare against the key and
                // not against the translated label.
                let established = conn.state == "Established";

                list_row(
                    &theme,
                    SharedString::from(format!("conn-row-{ix}")),
                    30.,
                    ix,
                    selected,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_connection = Some(row_key.clone());
                        cx.notify();
                    }),
                )
                .context_menu(move |menu, _, _| {
                    connection_menu(menu, menu_conn.clone(), Some(menu_app.clone()))
                })
                .children(order_cells(
                    &order,
                    vec![
                        (
                            "process",
                            name_cell(
                                IconName::Globe,
                                theme.blue,
                                14.,
                                130.,
                                12.,
                                conn.process.clone(),
                            )
                            .into_any_element(),
                        ),
                        (
                            "pid",
                            muted_cell(&theme, conn.pid.to_string(), 50.).into_any_element(),
                        ),
                        (
                            "protocol",
                            muted_cell(&theme, i18n::tr_owned(&conn.protocol), 50.)
                                .into_any_element(),
                        ),
                        (
                            "local",
                            muted_cell(&theme, local_addr, 95.).into_any_element(),
                        ),
                        (
                            "lport",
                            muted_cell(&theme, local_port, 56.).into_any_element(),
                        ),
                        (
                            "remote",
                            muted_cell(&theme, remote_addr, 100.).into_any_element(),
                        ),
                        (
                            "rport",
                            muted_cell(&theme, remote_port, 56.).into_any_element(),
                        ),
                        (
                            "state",
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(zp(11.))
                                .text_color(if established {
                                    theme.green
                                } else {
                                    theme.muted_foreground
                                })
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(i18n::tr_owned(&conn.state))
                                .into_any_element(),
                        ),
                    ],
                ))
                .into_any_element()
            })
            .collect();

        list_page(
            &theme,
            page_heading(i18n::tr("Connections")),
            header,
            "connections-list",
            conns.is_empty().then_some(
                "No connections to display (reading them may require administrator rights)",
            ),
            rows,
        )
    }
}

fn split_addr(addr: &str) -> (String, String) {
    match addr.rsplit_once(':') {
        Some((a, p)) => (a.to_string(), p.to_string()),
        None => (addr.to_string(), "-".to_string()),
    }
}

/// Windows 11's connection context menu.
fn connection_menu(
    menu: PopupMenu,
    conn: crate::win::ConnInfo,
    app: Option<WeakEntity<TaskManager>>,
) -> PopupMenu {
    let (end_pid, detail_pid, locate_pid, props_pid) = (conn.pid, conn.pid, conn.pid, conn.pid);
    let name = conn.process.clone();
    let remote = conn.remote.clone();
    menu.item(
        menu_item("End task", &app, move |this, cx| {
            this.terminate_pid(end_pid, cx)
        })
        .danger(),
    )
    .separator()
    .item(menu_item("Go to details", &app, move |this, cx| {
        this.go_to_pid(detail_pid, cx)
    }))
    .item(menu_item("Open file location", &app, move |this, cx| {
        this.open_pid_location(locate_pid, cx)
    }))
    .separator()
    .item(copy_item("Copy remote address", remote))
    .item(menu_item("Search online", &app, move |_, _| {
        let _ = crate::win::search_online(&name);
    }))
    .item(menu_item("Properties", &app, move |this, cx| {
        this.show_pid_properties(props_pid, cx)
    }))
}
