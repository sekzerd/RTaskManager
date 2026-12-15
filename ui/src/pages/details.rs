//! Details: every process with its full column set, the page Task Manager
//! opens when you pick "Go to details" on another tab.

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;
use rtm_types::{ProcRow, Snapshot};

use crate::format::{bytes, percent, rate, start_moment};
use crate::i18n::{tr, tr_args};
use crate::state::{act, search_query, snapshot};
use crate::sys;
use crate::theme::{Ellipsis, MotionStyle, Weight, ui, ui_text};
use crate::ui::{
    BarField, Column, ColumnLayout, ROW_PADDING, cell, details_bar, empty, glyph, page_heading,
    proc_icon, table_frame, table_row_width, tool_button,
};

#[derive(Clone, PartialEq)]
struct DetailsUi {
    sort: String,
    descending: bool,
    selected: u32,
}

impl Default for DetailsUi {
    fn default() -> Self {
        Self {
            sort: "name".to_owned(),
            descending: false,
            selected: 0,
        }
    }
}

fn details_ui() -> Signal<DetailsUi> {
    global::<DetailsUi>()
}

fn det_sort() -> String {
    details_ui().get().sort
}

fn det_descending() -> bool {
    details_ui().get().descending
}

fn det_selected() -> u32 {
    details_ui().get().selected
}

fn columns() -> Vec<Column> {
    vec![
        Column::flexible("name", tr("Name"), 170.0, 300.0),
        Column::right("pid", tr("PID"), 64.0),
        Column::fixed("status", tr("Status"), 84.0),
        Column::flexible("user", tr("User name"), 130.0, 240.0),
        Column::right("cpu", tr("CPU"), 62.0),
        Column::right("mem", tr("Memory"), 84.0),
        Column::right("virt", tr("Virtual memory"), 84.0),
        Column::right("disk", tr("Disk"), 74.0),
        Column::right("gpu", tr("GPU"), 52.0),
        Column::right("threads", tr("Threads"), 64.0),
        Column::right("handles", tr("Handles"), 64.0),
        Column::right("start", tr("Started"), 84.0),
    ]
}

fn same_row(a: &ProcRow, b: &ProcRow) -> bool {
    a.pid == b.pid
        && a.name == b.name
        && a.exe == b.exe
        && a.status == b.status
        && a.user == b.user
        && a.cpu == b.cpu
        && a.mem == b.mem
        && a.virt == b.virt
        && a.disk_read == b.disk_read
        && a.disk_write == b.disk_write
        && a.gpu == b.gpu
        && a.threads == b.threads
        && a.handles == b.handles
        && a.start_time == b.start_time
        && a.net_rx == b.net_rx
        && a.net_tx == b.net_tx
        && a.efficiency == b.efficiency
        && a.topmost == b.topmost
        && a.has_window == b.has_window
}

/// Rows keyed by pid; equality compares what the table displays so the memo
/// notifies when a value changed.
#[derive(Clone)]
struct DetailRows(Vec<ProcRow>);

impl PartialEq for DetailRows {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(other.0.iter())
                .all(|(a, b)| same_row(a, b))
    }
}

/// One row's process, with the memo's equality.
#[derive(Clone)]
struct ProcItem(ProcRow);

impl std::ops::Deref for ProcItem {
    type Target = ProcRow;
    fn deref(&self) -> &ProcRow {
        &self.0
    }
}

impl PartialEq for ProcItem {
    fn eq(&self, other: &Self) -> bool {
        same_row(&self.0, &other.0)
    }
}

fn sort_value(row: &ProcRow, key: &str) -> Option<f64> {
    Some(match key {
        "pid" => row.pid as f64,
        "cpu" => row.cpu as f64,
        "mem" => row.mem as f64,
        "virt" => row.virt as f64,
        "disk" => (row.disk_read + row.disk_write) as f64,
        "gpu" => row.gpu as f64,
        "threads" => row.threads as f64,
        "handles" => row.handles as f64,
        "start" => row.start_time as f64,
        _ => return None,
    })
}

fn sort_text<'a>(row: &'a ProcRow, key: &str) -> &'a str {
    match key {
        "status" => &row.status,
        "user" => &row.user,
        _ => &row.name,
    }
}

fn build_rows(snap: &Snapshot, query: &str, key: &str, desc: bool) -> Vec<ProcRow> {
    let mut list: Vec<ProcRow> = snap
        .procs
        .iter()
        .filter(|row| {
            query.is_empty()
                || row.name.to_lowercase().contains(query)
                || row.exe.to_lowercase().contains(query)
                || row.user.to_lowercase().contains(query)
                || row.pid.to_string() == query
        })
        .cloned()
        .collect();
    list.sort_by(|a, b| {
        if let (Some(left), Some(right)) = (sort_value(a, key), sort_value(b, key)) {
            let diff = if desc { right - left } else { left - right };
            return diff.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
        }
        let cmp = sort_text(a, key)
            .to_lowercase()
            .cmp(&sort_text(b, key).to_lowercase());
        if desc { cmp.reverse() } else { cmp }
    });
    list
}

fn menu_for(row: &ProcRow) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let pid = row.pid;
    items.push(
        MenuItem::new(tr("End task"))
            .shortcut("delete")
            .on_select(move || {
                let _ = act(sys::terminate(pid), None);
            }),
    );
    items.push(MenuItem::new(tr("End process tree")).on_select(move || {
        let _ = act(sys::terminate_tree(pid).map(|_| ()), None);
    }));
    items.push(MenuItem::separator());
    let efficiency = row.efficiency;
    items.push(
        MenuItem::new(tr("Efficiency mode"))
            .checked(efficiency)
            .on_select(move || {
                let _ = act(sys::set_efficiency(pid, !efficiency), None);
            }),
    );
    let topmost = row.topmost;
    let has_window = row.has_window;
    items.push(
        MenuItem::new(tr("Always on top"))
            .checked(topmost)
            .disabled(!has_window)
            .on_select(move || {
                let _ = act(sys::set_topmost(pid, !topmost), None);
            }),
    );
    items.push(MenuItem::separator());
    let dump_name = row.name.clone();
    items.push(MenuItem::new(tr("Create dump file")).on_select(move || {
        match sys::create_dump(pid, &dump_name) {
            Ok(path) => {
                let _ = act(sys::open_location(&path), Some(tr("Dump file created")));
            }
            Err(failure) => {
                let _ = act(Err(failure), None);
            }
        }
    }));
    let exe = row.exe.clone();
    items.push(
        MenuItem::new(tr("Open file location"))
            .disabled(exe.is_empty())
            .on_select(move || {
                let _ = act(sys::open_location(&exe), None);
            }),
    );
    let name = row.name.clone();
    items.push(MenuItem::new(tr("Search online")).on_select(move || {
        let _ = act(sys::search_online(&name), None);
    }));
    items.push(MenuItem::separator());
    let copy_row = row.clone();
    items.push(MenuItem::new(tr("Copy")).on_select(move || {
        let text = [
            copy_row.name.clone(),
            copy_row.pid.to_string(),
            copy_row.status.clone(),
            copy_row.user.clone(),
            format!("{:.1}", copy_row.cpu),
            copy_row.mem.to_string(),
            copy_row.virt.to_string(),
            copy_row.threads.to_string(),
            copy_row.handles.to_string(),
            copy_row.exe.clone(),
        ]
        .join("\t");
        drop(set_clipboard_text(text));
    }));
    let prop_exe = row.exe.clone();
    items.push(
        MenuItem::new(tr("Properties"))
            .disabled(prop_exe.is_empty())
            .on_select(move || {
                let _ = act(sys::properties(&prop_exe), None);
            }),
    );
    items
}

fn row_view(
    item: Memo<ProcItem>,
    columns: Memo<Vec<Column>>,
    active: Memo<u32>,
) -> impl IntoElement {
    view()
        .w(move || px(table_row_width(&columns.get())))
        .h(px(34.0))
        .flex_shrink(0.0)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .bg(move || {
            if active.get() == item.with(|row| row.pid) {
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
            let pid = item.with(|row| row.pid);
            details_ui().update(|state| state.selected = pid);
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

fn cell_for(col: ReadSignal<Column>, item: Memo<ProcItem>) -> AnyElement {
    let key = untracked(|| col.get().key);
    let width = move || col.get().width;
    match key.as_str() {
        "name" => view()
            .w(move || px(width()))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(px(7.0))
            .overflow_hidden()
            .child(proc_icon(
                move || item.with(|row| row.exe.clone()),
                move || item.with(|row| row.name.clone()),
            ))
            .child(
                ui_text(
                    move || item.with(|row| row.name.clone()),
                    13.0,
                    Weight::Body,
                    |p| p.text,
                )
                .ellipsis(),
            )
            .into_element(),
        "pid" => cell(
            width,
            move || item.with(|row| row.pid.to_string()),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "status" => cell(
            width,
            move || item.with(|row| row.status.clone()),
            false,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "user" => cell(
            width,
            move || {
                item.with(|row| {
                    if row.user.is_empty() {
                        "—".to_owned()
                    } else {
                        row.user.clone()
                    }
                })
            },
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
        "virt" => cell(
            width,
            move || bytes(item.with(|row| row.virt)),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "disk" => cell(
            width,
            move || bytes(item.with(|row| row.disk_read + row.disk_write)),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "gpu" => cell(
            width,
            move || percent(item.with(|row| row.gpu), 0),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "threads" => cell(
            width,
            move || item.with(|row| row.threads.to_string()),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "handles" => cell(
            width,
            move || item.with(|row| row.handles.to_string()),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "start" => cell(
            width,
            move || start_moment(item.with(|row| row.start_time)),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        _ => view().into_element(),
    }
}

fn transparent() -> Hsla {
    transparent_black()
}

/// The process the page shows in its bar, compared by what the bar displays.
#[derive(Clone)]
struct Chosen(Option<ProcRow>);

impl PartialEq for Chosen {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.pid == b.pid
                    && a.name == b.name
                    && a.exe == b.exe
                    && a.status == b.status
                    && a.user == b.user
                    && a.cpu == b.cpu
                    && a.mem == b.mem
                    && a.virt == b.virt
                    && a.threads == b.threads
                    && a.handles == b.handles
                    && a.net_rx == b.net_rx
                    && a.net_tx == b.net_tx
            }
            _ => false,
        }
    }
}

pub fn details_page(pid: u32) -> impl IntoElement {
    let frame_width = signal(0.0_f32);
    let column_layout = ColumnLayout::new("details", columns);
    let rows = computed(move || {
        let snap = snapshot().get();
        let query = search_query().trim().to_lowercase();
        DetailRows(build_rows(&snap, &query, &det_sort(), det_descending()))
    });
    let active = computed(move || det_selected().max(pid));
    let chosen = computed(move || {
        let pid = active.get();
        Chosen(snapshot().with(|snap| snap.procs.iter().find(|row| row.pid == pid).cloned()))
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
        move || rows.with(|list| list.0.len()),
        move |at| {
            let item = computed(move || {
                ProcItem(
                    list_rows
                        .with(|list| list.0.get(at.index()).cloned())
                        .unwrap_or_default(),
                )
            });
            row_view(item, list_columns, active)
        },
    )
    .key_at(move |index| {
        rows.with(|list| {
            list.0
                .get(index)
                .map(|row| row.pid.to_string())
                .unwrap_or_default()
        })
    })
    .estimated_item_size(px(34.0))
    .flex_1()
    .empty(empty(move || tr("No processes match the search")));

    let bar = chosen;
    let bar_cond = chosen;
    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Details"),
            Some(Rc::new(move || {
                tr_args(
                    "%{0} processes",
                    &[rows.with(|list| list.0.len()).to_string()],
                )
            })),
            vec![
                tool_button(
                    move || tr("End task"),
                    Some(glyph::CLOSE),
                    false,
                    move || bar_cond.with(|c| c.0.is_none()),
                    move || {
                        if let Some(row) = bar_cond.get().0 {
                            let _ = act(sys::terminate(row.pid), None);
                        }
                    },
                )
                .into_element(),
            ],
        ))
        .child(
            view()
                .flex_1()
                .pl(px(20.0))
                .pr(px(20.0))
                .pb(px(12.0))
                .gap(px(12.0))
                .child(table_frame(
                    frame_width,
                    "details-scroll",
                    layout,
                    column_layout,
                    det_sort,
                    det_descending,
                    move |key: &str| {
                        details_ui().update(|state| {
                            if state.sort == key {
                                state.descending = !state.descending;
                            } else {
                                state.sort = key.to_owned();
                                state.descending = !matches!(key, "name" | "status" | "user");
                            }
                        });
                    },
                    list,
                ))
                .child(when(
                    move || bar.with(|c| c.0.is_some()),
                    move || {
                        let make =
                            |label: SharedString, f: Rc<dyn Fn(&ProcRow) -> String>| BarField {
                                label,
                                value: Rc::new(move || {
                                    bar.with(|c| c.0.as_ref().map(|row| f(row)).unwrap_or_default())
                                }),
                            };
                        let fields = vec![
                            make(
                                SharedString::from("PID"),
                                Rc::new(|row: &ProcRow| row.pid.to_string()),
                            ),
                            make(
                                SharedString::from(tr("Status")),
                                Rc::new(|row: &ProcRow| tr(&row.status)),
                            ),
                            make(
                                SharedString::from(tr("User name")),
                                Rc::new(|row: &ProcRow| {
                                    if row.user.is_empty() {
                                        "—".to_owned()
                                    } else {
                                        row.user.clone()
                                    }
                                }),
                            ),
                            make(
                                SharedString::from(tr("CPU")),
                                Rc::new(|row: &ProcRow| percent(row.cpu, 1)),
                            ),
                            make(
                                SharedString::from(tr("Memory")),
                                Rc::new(|row: &ProcRow| bytes(row.mem)),
                            ),
                            make(
                                SharedString::from(tr("Virtual memory")),
                                Rc::new(|row: &ProcRow| bytes(row.virt)),
                            ),
                            make(
                                SharedString::from(tr("Threads")),
                                Rc::new(|row: &ProcRow| row.threads.to_string()),
                            ),
                            make(
                                SharedString::from(tr("Handles")),
                                Rc::new(|row: &ProcRow| row.handles.to_string()),
                            ),
                            make(
                                SharedString::from(tr("Network")),
                                Rc::new(|row: &ProcRow| {
                                    format!("↓ {} · ↑ {}", rate(row.net_rx), rate(row.net_tx))
                                }),
                            ),
                            make(
                                SharedString::from(tr("Location")),
                                Rc::new(|row: &ProcRow| {
                                    if row.exe.is_empty() {
                                        "—".to_owned()
                                    } else {
                                        row.exe.clone()
                                    }
                                }),
                            ),
                        ];
                        details_bar(
                            proc_icon(
                                move || {
                                    bar.with(|c| {
                                        c.0.as_ref().map(|r| r.exe.clone()).unwrap_or_default()
                                    })
                                },
                                move || {
                                    bar.with(|c| {
                                        c.0.as_ref().map(|r| r.name.clone()).unwrap_or_default()
                                    })
                                },
                            ),
                            move || {
                                bar.with(|c| {
                                    c.0.as_ref().map(|r| r.name.clone()).unwrap_or_default()
                                })
                            },
                            fields,
                        )
                    },
                )),
        )
}
