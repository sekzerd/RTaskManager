//! Users: the WTS sessions on this machine, each with the processes signed in
//! to it, and the disconnect / sign-off menu Windows shows on Users.

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;

use crate::format::{bytes, percent};
use crate::i18n::{tr, tr_args};
use crate::state::{act, search_query, sessions, snapshot};
use crate::sys;
use crate::theme::{Ellipsis, MotionStyle, Weight, ui, ui_text};
use crate::ui::{
    Column, ColumnLayout, ROW_PADDING, cell, empty, page_heading, table_frame, table_row_width,
};

#[derive(Clone, PartialEq, Default)]
struct UserRow {
    key: String,
    user: String,
    session: u32,
    client: String,
    state: String,
    cpu: f32,
    mem: u64,
    disk: u64,
    processes: usize,
    own: bool,
}

fn columns() -> Vec<Column> {
    vec![
        Column::flexible("user", tr("User"), 180.0, 320.0),
        Column::right("id", tr("Session"), 60.0),
        Column::fixed("status", tr("Status"), 120.0),
        Column::flexible("client", tr("Client"), 140.0, 260.0),
        Column::right("cpu", tr("CPU"), 74.0),
        Column::right("mem", tr("Memory"), 92.0),
        Column::right("disk", tr("Disk"), 90.0),
    ]
}

#[derive(Clone, PartialEq)]
struct UserRows(Vec<UserRow>);

fn menu_for(row: &UserRow) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let session = row.session;
    let user = row.user.clone();
    let own = row.own;
    let (disc_user, disc_session) = (user.clone(), session);
    items.push(
        MenuItem::new(tr("Disconnect"))
            .disabled(own)
            .on_select(move || {
                let message = tr_args("Disconnected %{0}", std::slice::from_ref(&disc_user));
                let _ = act(sys::disconnect_session(disc_session), Some(message));
            }),
    );
    let (off_user, off_session) = (user.clone(), session);
    items.push(
        MenuItem::new(tr("Sign off"))
            .disabled(own)
            .on_select(move || {
                let message = tr_args("Signed off %{0}", std::slice::from_ref(&off_user));
                let _ = act(sys::logoff_session(off_session), Some(message));
            }),
    );
    items.push(MenuItem::separator());
    items.push(MenuItem::new(tr("Copy user name")).on_select(move || {
        drop(set_clipboard_text(user.clone()));
    }));
    items
}

fn build_rows() -> Vec<UserRow> {
    let snap = snapshot().get();
    let own = sys::current_session_id();
    let query = search_query().trim().to_lowercase();
    let mut rows: Vec<UserRow> = sessions()
        .get()
        .into_iter()
        .filter(|session| query.is_empty() || session.user.to_lowercase().contains(&query))
        .map(|session| {
            let members: Vec<_> = snap
                .procs
                .iter()
                .filter(|row| row.user == session.user)
                .collect();
            UserRow {
                key: format!("{}:{}", session.id, session.user),
                user: if session.user.is_empty() {
                    tr("(no user)")
                } else {
                    session.user.clone()
                },
                session: session.id,
                client: if session.client.is_empty() {
                    "—".to_owned()
                } else {
                    session.client.clone()
                },
                state: session.state.clone(),
                cpu: members.iter().map(|row| row.cpu).sum(),
                mem: members.iter().map(|row| row.mem).sum(),
                disk: members
                    .iter()
                    .map(|row| row.disk_read + row.disk_write)
                    .sum(),
                processes: members.len(),
                own: session.id == own,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        b.cpu
            .partial_cmp(&a.cpu)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rows
}

fn row_view(item: Memo<UserRow>, columns: Memo<Vec<Column>>) -> impl IntoElement {
    view()
        .w(move || px(table_row_width(&columns.get())))
        .h(px(40.0))
        .flex_shrink(0.0)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .bg(move || ui().page)
        .border_b_1()
        .border_color(move || ui().border)
        .motion_colors(120.0)
        .hover(|s| s.bg(move || ui().hover))
        .on_context_menu(move |event: &ContextMenuEvent| {
            let items = menu_for(&item.get());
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

fn cell_for(col: ReadSignal<Column>, item: Memo<UserRow>) -> AnyElement {
    let key = untracked(|| col.get().key);
    let width = move || col.get().width;
    match key.as_str() {
        "user" => view()
            .w(move || px(width()))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .overflow_hidden()
            .child(
                view()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded(px(12.0))
                    .bg(move || ui().accent)
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(ui_text(
                        move || {
                            item.with(|row| {
                                row.user
                                    .chars()
                                    .next()
                                    .map(|c| c.to_uppercase().collect::<String>())
                                    .unwrap_or_else(|| "?".to_owned())
                            })
                        },
                        11.0,
                        Weight::Fixed(600),
                        |p| p.accent_text,
                    )),
            )
            .child(
                view()
                    .gap(px(1.0))
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .child(
                        ui_text(
                            move || item.with(|row| row.user.clone()),
                            13.0,
                            Weight::Body,
                            |p| p.text,
                        )
                        .ellipsis(),
                    )
                    .child(
                        ui_text(
                            move || {
                                tr_args(
                                    "%{0} processes",
                                    &[item.with(|row| row.processes).to_string()],
                                )
                            },
                            11.0,
                            Weight::Body,
                            |p| p.muted,
                        )
                        .ellipsis(),
                    ),
            )
            .into_element(),
        "id" => cell(
            width,
            move || item.with(|row| row.session.to_string()),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "status" => cell(
            width,
            move || item.with(|row| row.state.clone()),
            false,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "client" => cell(
            width,
            move || item.with(|row| row.client.clone()),
            false,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "cpu" => cell(
            width,
            move || percent(item.with(|row| row.cpu), 1),
            true,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "mem" => cell(
            width,
            move || bytes(item.with(|row| row.mem)),
            true,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "disk" => cell(
            width,
            move || bytes(item.with(|row| row.disk)),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        _ => view().into_element(),
    }
}

pub fn users_page() -> impl IntoElement {
    let frame_width = signal(0.0_f32);
    let column_layout = ColumnLayout::new("users", columns);
    let rows = computed(move || UserRows(build_rows()));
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
                list_rows
                    .with(|rows| rows.0.get(at.index()).cloned())
                    .unwrap_or_default()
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
    .estimated_item_size(px(40.0))
    .flex_1()
    .empty(empty(move || tr("No sessions")));

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Users"),
            Some(Rc::new(move || {
                tr_args(
                    "%{0} sessions",
                    &[rows.with(|rows| rows.0.len()).to_string()],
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
                    "users-scroll",
                    layout,
                    column_layout,
                    String::new,
                    || false,
                    |_: &str| {},
                    list,
                )),
        )
}
