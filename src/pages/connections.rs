//! Connections page — process / PID / protocol / local address / local port /
//! remote address / remote port.

use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;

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
            [
                (i18n::tr("Process"), 220.),
                (i18n::tr("PID"), 80.),
                (i18n::tr("Protocol"), 70.),
                (i18n::tr("Local address"), 150.),
                (i18n::tr("Local port"), 100.),
                (i18n::tr("Remote address"), 160.),
                (i18n::tr("Remote port"), 100.),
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
                                .child(i18n::tr(
                                    "No connections to display (reading them may require administrator rights)",
                                )),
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
                            .child(cell(i18n::tr_owned(&conn.protocol), 70.))
                            .child(cell(local_addr, 150.))
                            .child(cell(local_port, 100.))
                            .child(cell(remote_addr, 160.))
                            .child(cell(remote_port, 100.))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(11.))
                                    .text_color(if conn.state == i18n::tr("Established") {
                                        theme.green
                                    } else {
                                        theme.muted_foreground
                                    })
                                    .child(i18n::tr_owned(&conn.state)),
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
