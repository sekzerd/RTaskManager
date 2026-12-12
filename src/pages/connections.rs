//! Connections page — process / PID / protocol / local and remote endpoints,
//! zebra-striped rows and a detail card for the selected connection.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::ui::{list_header, page_heading, row_bg, row_hover};
use crate::i18n;
use crate::z::zp;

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
        self.connections.sort_by(|a, b| a.pid.cmp(&b.pid).then(a.local.cmp(&b.local)));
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
        let conns = self.connections.clone();
        let selected_key = self.selected_connection.clone();
        let weak = cx.entity().downgrade();
        let header = list_header(
            &theme,
            [
                (i18n::tr("Process"), 130.),
                (i18n::tr("PID"), 50.),
                (i18n::tr("Protocol"), 50.),
                (i18n::tr("Local address"), 95.),
                (i18n::tr("Local port"), 56.),
                (i18n::tr("Remote address"), 100.),
                (i18n::tr("Remote port"), 56.),
                (i18n::tr("Status"), 0.),
            ],
        );

        let rows: Vec<AnyElement> = conns.iter().enumerate().map(|(ix, conn)| {
            let (local_addr, local_port) = split_addr(&conn.local);
            let (remote_addr, remote_port) = split_addr(&conn.remote);
            let row_key = conn_key(conn);
            let selected = selected_key.as_deref() == Some(row_key.as_str());
            let menu_conn = conn.clone();
            let menu_app = weak.clone();
            h_flex()
                .id(SharedString::from(format!("conn-row-{ix}")))
                .h(zp(30.))
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .bg(row_bg(&theme, ix, selected))
                .border_b_1()
                .border_color(theme.border.opacity(0.4))
                .hover(|this| {
                    if selected {
                        this
                    } else {
                        this.bg(row_hover(&theme))
                    }
                })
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
                .child(
                    h_flex()
                        .w(zp(130.))
                        .flex_shrink_0()
                        .gap_3()
                        .items_center()
                        .child(
                            Icon::new(IconName::Globe)
                                .size(zp(14.))
                                .text_color(theme.blue),
                        )
                        .child(
                            div()
                                .text_size(zp(12.))
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(conn.process.clone()),
                        ),
                )
                .child(cell(format!("{}", conn.pid), 50.))
                .child(cell(i18n::tr_owned(&conn.protocol), 50.))
                .child(cell(local_addr, 95.))
                .child(cell(local_port, 56.))
                .child(cell(remote_addr, 100.))
                .child(cell(remote_port, 56.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(zp(11.))
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(if conn.state == i18n::tr("Established") {
                            theme.green
                        } else {
                            theme.muted_foreground
                        })
                        .child(i18n::tr_owned(&conn.state)),
                )
        })
        .map(|el| el.into_any_element())
        .collect();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(page_heading(i18n::tr("Connections")))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(header)
                    .child(
                        v_flex()
                            .id("connections-list")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_y_scroll()
                            .bg(theme.tokens.table)
                            .px_3()
                            .when(conns.is_empty(), |this| {
                                this.child(
                                    div()
                                        .p_6()
                                        .text_color(theme.muted_foreground)
                                        .child(i18n::tr(
                                            "No connections to display (reading them may require administrator rights)",
                                        )),
                                )
                            })
                            .children(rows),
                    ),
            )
    }
}

fn cell(text: String, width: f32) -> impl IntoElement {
    div()
        .w(zp(width))
        .flex_shrink_0()
        .text_size(zp(12.))
        .text_color(gpui_kit::hsla(0.0, 0.0, 0.45, 1.0))
        .overflow_hidden()
        .text_ellipsis()
        .child(text)
}

fn split_addr(addr: &str) -> (String, String) {
    match addr.rsplit_once(':') {
        Some((a, p)) => (a.to_string(), p.to_string()),
        None => (addr.to_string(), "-".to_string()),
    }
}

/// Windows 11's connection context menu.
#[derive(Clone, Copy)]
enum ConnAction {
    EndTask,
    GoToDetails,
    OpenLocation,
    CopyRemote,
    SearchOnline,
    Properties,
}

fn connection_menu(
    menu: PopupMenu,
    conn: crate::win::ConnInfo,
    app: Option<WeakEntity<TaskManager>>,
) -> PopupMenu {
    let item = |key: &'static str, action: ConnAction, danger: bool| {
        let conn = conn.clone();
        let app = app.clone();
        let mut entry = PopupMenuItem::new(i18n::tr(key)).on_click(move |_, _, cx: &mut App| {
            if let Some(app) = app.as_ref().and_then(|weak| weak.upgrade()) {
                let conn = conn.clone();
                app.update(cx, |this, cx| match action {
                    ConnAction::EndTask => this.terminate_pid(conn.pid, cx),
                    ConnAction::GoToDetails => this.go_to_pid(conn.pid, cx),
                    ConnAction::OpenLocation => this.open_pid_location(conn.pid, cx),
                    ConnAction::CopyRemote => {
                        let remote = conn.remote.clone();
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(remote));
                    }
                    ConnAction::SearchOnline => {
                        let _ = crate::win::search_online(&conn.process);
                    }
                    ConnAction::Properties => this.show_pid_properties(conn.pid, cx),
                });
            }
        });
        if danger {
            entry = entry.danger();
        }
        entry
    };

    menu.item(item("End task", ConnAction::EndTask, true))
        .separator()
        .item(item("Go to details", ConnAction::GoToDetails, false))
        .item(item("Open file location", ConnAction::OpenLocation, false))
        .separator()
        .item(item("Copy remote address", ConnAction::CopyRemote, false))
        .item(item("Search online", ConnAction::SearchOnline, false))
        .item(item("Properties", ConnAction::Properties, false))
}
