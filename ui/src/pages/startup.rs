//! Startup apps: the registry Run entries Explorer starts with Windows, with
//! the enable/disable switch Task Manager offers (written through
//! StartupApproved, never by moving the value out of Run).

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;
use rtm_types::StartupItem;

use crate::i18n::{tr, tr_args};
use crate::state::{act, search_query, startup};
use crate::sys;
use crate::theme::{Ellipsis, MotionStyle, Weight, ui, ui_text};
use crate::ui::{
    Column, ColumnLayout, ROW_PADDING, cell, empty, page_heading, proc_icon, table_frame,
    table_row_width,
};

fn columns() -> Vec<Column> {
    vec![
        Column::flexible("name", tr("Name"), 170.0, 320.0),
        Column::flexible("publisher", tr("Publisher"), 140.0, 280.0),
        Column::fixed("status", tr("Status"), 110.0),
        Column::right("impact", tr("Startup impact"), 130.0),
    ]
}

fn same_item(a: &StartupItem, b: &StartupItem) -> bool {
    a.name == b.name
        && a.command == b.command
        && a.publisher == b.publisher
        && a.enabled == b.enabled
        && a.impact == b.impact
}

#[derive(Clone)]
struct StartupRows(Vec<StartupItem>);

impl PartialEq for StartupRows {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(other.0.iter())
                .all(|(a, b)| same_item(a, b))
    }
}

/// One row's entry, with the memo's equality.
#[derive(Clone)]
struct StartupEntry(StartupItem);

impl std::ops::Deref for StartupEntry {
    type Target = StartupItem;
    fn deref(&self) -> &StartupItem {
        &self.0
    }
}

impl PartialEq for StartupEntry {
    fn eq(&self, other: &Self) -> bool {
        same_item(&self.0, &other.0)
    }
}

#[derive(Clone, PartialEq, Default)]
struct StartupUi {
    selected: String,
}

fn startup_ui() -> Signal<StartupUi> {
    global::<StartupUi>()
}

fn toggle(item: &StartupItem, enabled: bool) {
    let message = format!(
        "{}: {}",
        tr(if enabled { "Enabled" } else { "Disabled" }),
        item.name
    );
    let _ = act(sys::set_startup(enabled, item), Some(message));
}

fn menu_for(item: &StartupItem) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let enabled = item.enabled;
    let toggled = item.clone();
    items.push(
        MenuItem::new(tr(if enabled { "Disable" } else { "Enable" }))
            .on_select(move || toggle(&toggled, !enabled)),
    );
    items.push(MenuItem::separator());
    let command = item.command.clone();
    items.push(
        MenuItem::new(tr("Open file location"))
            .disabled(command.is_empty())
            .on_select(move || {
                let exe = sys::exe_from_command(&command);
                if !exe.is_empty() {
                    let _ = act(sys::open_location(&exe), None);
                }
            }),
    );
    let name = item.name.clone();
    items.push(MenuItem::new(tr("Search online")).on_select(move || {
        let _ = act(sys::search_online(&name), None);
    }));
    let prop_command = item.command.clone();
    items.push(
        MenuItem::new(tr("Properties"))
            .disabled(prop_command.is_empty())
            .on_select(move || {
                let exe = sys::exe_from_command(&prop_command);
                if !exe.is_empty() {
                    let _ = act(sys::properties(&exe), None);
                }
            }),
    );
    items.push(MenuItem::separator());
    let copy_command = item.command.clone();
    items.push(MenuItem::new(tr("Copy command")).on_select(move || {
        drop(set_clipboard_text(copy_command.clone()));
    }));
    items
}

fn row_view(item: Memo<StartupEntry>, columns: Memo<Vec<Column>>) -> impl IntoElement {
    view()
        .w(move || px(table_row_width(&columns.get())))
        .h(px(40.0))
        .flex_shrink(0.0)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .bg(move || {
            if startup_ui().get().selected == item.with(|s| s.command.clone()) {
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
            let command = item.with(|s| s.command.clone());
            startup_ui().update(|state| state.selected = command);
        })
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

fn cell_for(col: ReadSignal<Column>, item: Memo<StartupEntry>) -> AnyElement {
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
                move || sys::exe_from_command(&item.with(|s| s.command.clone())),
                move || item.with(|s| s.name.clone()),
            ))
            .child(
                ui_text(
                    move || item.with(|s| s.name.clone()),
                    13.0,
                    Weight::Body,
                    |p| p.text,
                )
                .ellipsis(),
            )
            .into_element(),
        "publisher" => cell(
            width,
            move || {
                item.with(|s| {
                    if s.publisher.is_empty() {
                        "—".to_owned()
                    } else {
                        s.publisher.clone()
                    }
                })
            },
            false,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "status" => view()
            .w(move || px(width()))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .pl(px(4.0))
            .pr(px(4.0))
            .overflow_hidden()
            .child(
                ui_text(
                    move || {
                        tr(if item.with(|s| s.enabled) {
                            "Enabled"
                        } else {
                            "Disabled"
                        })
                    },
                    13.0,
                    Weight::Body,
                    move |p| {
                        if item.with(|s| s.enabled) {
                            p.text
                        } else {
                            p.muted
                        }
                    },
                )
                .ellipsis(),
            )
            .into_element(),
        "impact" => cell(
            width,
            move || {
                item.with(|s| {
                    if s.impact.is_empty() {
                        "—".to_owned()
                    } else {
                        tr(&s.impact)
                    }
                })
            },
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        _ => view().into_element(),
    }
}

pub fn startup_page() -> impl IntoElement {
    let frame_width = signal(0.0_f32);
    let column_layout = ColumnLayout::new("startup", columns);
    let rows = computed(move || {
        let query = search_query().trim().to_lowercase();
        StartupRows(
            startup()
                .get()
                .into_iter()
                .filter(|item| {
                    query.is_empty()
                        || item.name.to_lowercase().contains(&query)
                        || item.publisher.to_lowercase().contains(&query)
                        || item.command.to_lowercase().contains(&query)
                })
                .collect(),
        )
    });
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
                StartupEntry(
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
                .map(|item| format!("{}{}", item.command, item.name))
                .unwrap_or_default()
        })
    })
    .estimated_item_size(px(40.0))
    .flex_1()
    .empty(empty(move || tr("No startup apps match the search")));

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Startup apps"),
            Some(Rc::new(move || {
                tr_args("%{0} apps", &[startup().with(Vec::len).to_string()])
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
                    "startup-scroll",
                    layout,
                    column_layout,
                    String::new,
                    || false,
                    |_: &str| {},
                    list,
                )),
        )
}
