//! Connections page — process / PID / protocol / local and remote endpoints,
//! zebra-striped rows and a detail card for the selected connection.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{row_bg, row_hover, TaskManager};
use crate::i18n;
use crate::pages::card;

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

    pub(crate) fn render_connections(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let conns = self.connections.clone();
        let selected_key = self.selected_connection.clone();
        let selected_conn = selected_key
            .as_deref()
            .and_then(|key| conns.iter().find(|conn| conn_key(conn) == key));
        let header = crate::app::list_header(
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
            h_flex()
                .id(SharedString::from(format!("conn-row-{ix}")))
                .h(px(38.))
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
                .child(
                    h_flex()
                        .w(px(130.))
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
                        .text_size(px(11.))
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

        let body = match selected_conn {
            Some(conn) => {
                card::card_frame(&theme)
                    .child(card::card_header(
                        &theme,
                        Some(IconName::Globe),
                        if conn.process.is_empty() {
                            i18n::tr("Unknown").to_string()
                        } else {
                            conn.process.clone()
                        },
                        format!(
                            "{} · {}",
                            i18n::tr_owned(&conn.protocol),
                            i18n::tr_owned(&conn.state)
                        ),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("PID"),
                        conn.pid.to_string(),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Local address"),
                        conn.local.clone(),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Remote address"),
                        if conn.remote.is_empty() {
                            "-".to_string()
                        } else {
                            conn.remote.clone()
                        },
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Status"),
                        i18n::tr_owned(&conn.state),
                    ))
                    .into_any_element()
            }
            None => card::empty_panel(&theme).into_any_element(),
        };

        h_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            // `h_flex()` centres its children vertically; the table column and
            // the detail panel must stretch to the full height instead.
            .items_stretch()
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
            .child(card::side_panel(&theme, body))
    }
}

fn cell(text: String, width: f32) -> impl IntoElement {
    div()
        .w(px(width))
        .flex_shrink_0()
        .text_size(px(12.))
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
