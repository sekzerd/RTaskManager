//! Connections: the TCP/UDP endpoints the process table owns, with the row
//! menu Windows 11 shows on the Connections tab.

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;

use crate::i18n::{tr, tr_args};
use crate::nav::open_details;
use crate::state::{act, connections, search_query, snapshot};
use crate::sys;
use crate::theme::{Ellipsis, MotionStyle, Weight, ui, ui_text};
use crate::ui::{
    Column, ColumnLayout, ROW_PADDING, cell, empty, page_heading, proc_icon, table_frame,
    table_row_width,
};

fn columns() -> Vec<Column> {
    vec![
        Column::flexible("name", tr("Name"), 160.0, 280.0),
        Column::right("pid", tr("PID"), 72.0),
        Column::fixed("protocol", tr("Protocol"), 84.0),
        Column::flexible("local", tr("Local address"), 160.0, 280.0),
        Column::flexible("remote", tr("Remote address"), 160.0, 280.0),
        Column::fixed("state", tr("Status"), 110.0),
    ]
}

#[derive(Clone, PartialEq, Default)]
struct ConnRow {
    key: String,
    protocol: String,
    local: String,
    remote: String,
    state: String,
    pid: u32,
    name: String,
    exe: String,
}

#[derive(Clone, PartialEq)]
struct ConnRows(Vec<ConnRow>);

#[derive(Clone, PartialEq)]
struct ConnItem(ConnRow);

impl std::ops::Deref for ConnItem {
    type Target = ConnRow;
    fn deref(&self) -> &ConnRow {
        &self.0
    }
}

fn menu_for(row: &ConnRow) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let pid = row.pid;
    items.push(MenuItem::new(tr("End task")).on_select(move || {
        let _ = act(sys::terminate(pid), None);
    }));
    items.push(MenuItem::new(tr("Go to details")).on_select(move || open_details(pid)));
    let exe = row.exe.clone();
    items.push(
        MenuItem::new(tr("Open file location"))
            .disabled(exe.is_empty())
            .on_select(move || {
                let _ = act(sys::open_location(&exe), None);
            }),
    );
    items.push(MenuItem::separator());
    let remote = row.remote.clone();
    items.push(MenuItem::new(tr("Copy remote address")).on_select(move || {
        drop(set_clipboard_text(remote.clone()));
    }));
    let local = row.local.clone();
    items.push(MenuItem::new(tr("Copy local address")).on_select(move || {
        drop(set_clipboard_text(local.clone()));
    }));
    let name = row.name.clone();
    items.push(MenuItem::new(tr("Search online")).on_select(move || {
        let _ = act(sys::search_online(&format!("{name} port")), None);
    }));
    items
}

fn process_of(pid: u32) -> (String, String) {
    snapshot().with(|snap| {
        snap.procs
            .iter()
            .find(|row| row.pid == pid)
            .map(|row| (row.name.clone(), row.exe.clone()))
            .unwrap_or_default()
    })
}

fn build_rows() -> Vec<ConnRow> {
    let snap = snapshot().get();
    let query = search_query().trim().to_lowercase();
    let name_of = |pid: u32| -> String {
        snap.procs
            .iter()
            .find(|row| row.pid == pid)
            .map(|row| row.name.clone())
            .unwrap_or_default()
    };
    let mut rows: Vec<ConnRow> = connections()
        .get()
        .into_iter()
        .filter(|conn| {
            if query.is_empty() {
                return true;
            }
            name_of(conn.pid).to_lowercase().contains(&query)
                || conn.local.to_lowercase().contains(&query)
                || conn.remote.to_lowercase().contains(&query)
                || conn.pid.to_string() == query
        })
        .map(|conn| {
            let name = name_of(conn.pid);
            let exe = snap
                .procs
                .iter()
                .find(|row| row.pid == conn.pid)
                .map(|row| row.exe.clone())
                .unwrap_or_default();
            ConnRow {
                key: format!(
                    "{}:{}:{}:{}",
                    conn.protocol, conn.local, conn.remote, conn.pid
                ),
                protocol: conn.protocol,
                local: conn.local,
                remote: conn.remote,
                state: conn.state,
                pid: conn.pid,
                name,
                exe,
            }
        })
        .collect();
    rows.sort_by_key(|a| a.name.to_lowercase());
    rows
}

#[derive(Clone, PartialEq, Default)]
struct ConnUi {
    selected: String,
}

fn conn_ui() -> Signal<ConnUi> {
    global::<ConnUi>()
}

fn row_view(item: Memo<ConnItem>, columns: Memo<Vec<Column>>) -> impl IntoElement {
    view()
        .w(move || px(table_row_width(&columns.get())))
        .h(px(34.0))
        .flex_shrink(0.0)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .bg(move || {
            if conn_ui().get().selected == item.with(|c| c.key.clone()) {
                ui().selected
            } else {
                ui().page
            }
        })
        .border_b_1()
        .border_color(move || ui().border)
        .motion_colors(120.0)
        .hover(|s| s.bg(move || ui().hover))
        .on_press(move || {
            let key = item.with(|c| c.key.clone());
            conn_ui().update(|state| state.selected = key);
        })
        .on_context_menu(move |event: &ContextMenuEvent| {
            let items = menu_for(&item.get().0);
            drop(popup_menu_at(items, event.page_position));
        })
        .child(each(
            columns,
            |column: &Column| column.key.clone(),
            move |col, _| cell_for(col, item),
        ))
}

fn transparent() -> Hsla {
    transparent_black()
}

fn cell_for(col: ReadSignal<Column>, item: Memo<ConnItem>) -> AnyElement {
    let key = untracked(|| col.get().key);
    let width = move || col.get().width;
    match key.as_str() {
        "name" => view()
            .w(move || px(width()))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .overflow_hidden()
            .child(proc_icon(
                move || item.with(|c| process_of(c.pid).1),
                move || item.with(|c| process_of(c.pid).0),
            ))
            .child(
                ui_text(
                    move || {
                        item.with(|c| {
                            if c.name.is_empty() {
                                tr_args("PID %{0}", &[c.pid.to_string()])
                            } else {
                                c.name.clone()
                            }
                        })
                    },
                    13.0,
                    Weight::Body,
                    |p| p.text,
                )
                .ellipsis(),
            )
            .into_element(),
        "pid" => cell(
            width,
            move || item.with(|c| c.pid.to_string()),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "protocol" => cell(
            width,
            move || item.with(|c| c.protocol.clone()),
            false,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "local" => cell(
            width,
            move || item.with(|c| c.local.clone()),
            false,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "remote" => cell(
            width,
            move || {
                item.with(|c| {
                    if c.remote.is_empty() {
                        "*".to_owned()
                    } else {
                        c.remote.clone()
                    }
                })
            },
            false,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "state" => cell(
            width,
            move || item.with(|c| c.state.clone()),
            false,
            || false,
            false,
            transparent,
        )
        .into_element(),
        _ => view().into_element(),
    }
}

pub fn connections_page() -> impl IntoElement {
    let frame_width = signal(0.0_f32);
    let column_layout = ColumnLayout::new("connections", columns);
    let rows = computed(move || ConnRows(build_rows()));
    let layout_controller = column_layout.clone();
    let layout = computed(move || {
        let inner = {
            let width = frame_width.get();
            if width > 0.0 {
                width
            } else {
                window().width.0 - 98.0
            }
        };
        layout_controller.layout((inner - ROW_PADDING * 2.0).max(0.0))
    });
    let list_columns = layout;
    let list_rows = rows;
    let list = list(
        move || rows.with(|rows| rows.0.len()),
        move |at| {
            let item = computed(move || {
                ConnItem(
                    list_rows
                        .with(|rows| rows.0.get(at.index()).cloned())
                        .unwrap_or_default(),
                )
            });
            row_view(item, list_columns)
        },
    )
    .key_at(move |index| {
        rows.with(|rows| {
            rows.0
                .get(index)
                .map(|row| row.key.clone())
                .unwrap_or_default()
        })
    })
    .estimated_item_size(px(34.0))
    .flex_1()
    .empty(empty(move || tr("No connections match the search")));

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Connections"),
            Some(Rc::new(move || {
                tr_args(
                    "%{0} endpoints",
                    &[connections().with(Vec::len).to_string()],
                )
            })),
            Vec::<AnyElement>::new(),
        ))
        .child(
            view()
                .flex_1()
                .pl(px(20.0))
                .pr(px(20.0))
                .pb(px(16.0))
                .child(table_frame(
                    frame_width,
                    "connections-scroll",
                    layout,
                    column_layout,
                    String::new,
                    || false,
                    |_: &str| {},
                    list,
                )),
        )
}
