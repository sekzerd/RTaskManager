//! Connections page — 进程 / PID / 协议 / 本地地址 / 本地端口 / 远程地址 / 远程端口.

use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;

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

    pub(crate) fn render_connections(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let conns = self.connections.clone();
        let header = crate::app::list_header(
            &theme,
            &[
                ("进程", 220.),
                ("PID", 80.),
                ("协议", 70.),
                ("本地地址", 150.),
                ("本地端口", 90.),
                ("远程地址", 160.),
                ("远程端口", 90.),
            ],
        );

        v_flex()
            .size_full()
            .min_h_0()
            .child(header)
            .child(
                v_flex()
                    .id("connections-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .when(conns.is_empty(), |this| {
                        this.child(
                            div()
                                .p_6()
                                .text_color(theme.muted_foreground)
                                .child("没有可显示的连接（读取可能需要管理员权限）"),
                        )
                    })
                    .children(conns.into_iter().map(|conn| {
                        let (local_addr, local_port) = split_addr(&conn.local);
                        let (remote_addr, remote_port) = split_addr(&conn.remote);
                        h_flex()
                            .h(px(40.))
                            .items_center()
                            .gap_2()
                            .border_b_1()
                            .border_color(theme.border.opacity(0.5))
                            .child(
                                h_flex()
                                    .w(px(220.))
                                    .flex_shrink_0()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        Icon::new(IconName::Globe)
                                            .size(px(14.))
                                            .text_color(theme.blue),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(conn.process.clone()),
                                    ),
                            )
                            .child(cell(format!("{}", conn.pid), 80.))
                            .child(cell(conn.protocol.clone(), 70.))
                            .child(cell(local_addr, 150.))
                            .child(cell(local_port, 90.))
                            .child(cell(remote_addr, 160.))
                            .child(cell(remote_port, 90.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(11.))
                                    .text_color(if conn.state == "已建立" {
                                        theme.green
                                    } else {
                                        theme.muted_foreground
                                    })
                                    .child(conn.state.clone()),
                            )
                    })),
            )
    }
}

fn cell(text: String, width: f32) -> impl IntoElement {
    div()
        .w(px(width))
        .flex_shrink_0()
        .text_size(px(12.))
        .text_color(gpui_kit::hsla(0.0, 0.0, 0.45, 1.0))
        .child(text)
}

fn split_addr(addr: &str) -> (String, String) {
    match addr.rsplit_once(':') {
        Some((a, p)) => (a.to_string(), p.to_string()),
        None => (addr.to_string(), "-".to_string()),
    }
}
