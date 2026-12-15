//! Processes: the default page. Every process, folded into applications by
//! executable, sorted by the column the user picked, with the resource
//! columns heat-washed like Task Manager's own.

use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;
use rtm_types::{ProcRow, Snapshot};

use crate::format::{bytes, percent, rate};
use crate::i18n::{tr, tr_args, tr_status};
use crate::nav::open_details;
use crate::state::{act, search_query, snapshot};
use crate::sys;
use crate::theme::{Ellipsis, MotionStyle, Palette, Weight, ui, ui_text, wash};
use crate::ui::{
    Column, ColumnLayout, ROW_PADDING, cell, empty, glyph, icon, page_heading, proc_icon,
    table_frame, table_row_width, tool_button,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RowKind {
    Section,
    App,
    Proc,
}

#[derive(Clone, Copy, PartialEq, Default)]
struct Totals {
    cpu: f32,
    mem: u64,
    disk: u64,
    net: u64,
    gpu: f32,
}

#[derive(Clone)]
struct RowItem {
    kind: RowKind,
    key: String,
    title: String,
    count: usize,
    depth: usize,
    row: Option<ProcRow>,
    sum: Totals,
    group: String,
    has_window: bool,
    efficiency: bool,
    topmost: bool,
}

impl PartialEq for RowItem {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.key == other.key
            && self.title == other.title
            && self.count == other.count
            && self.depth == other.depth
            && self.sum == other.sum
            && self.group == other.group
            && self.has_window == other.has_window
            && self.efficiency == other.efficiency
            && self.topmost == other.topmost
            && rows_equal(self.row.as_ref(), other.row.as_ref())
    }
}

/// The selected process, compared by the fields the toolbar reads so the
/// memo notifies when its efficiency mode changes.
#[derive(Clone)]
struct ChosenRow(Option<ProcRow>);

impl PartialEq for ChosenRow {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.pid == b.pid
                    && a.name == b.name
                    && a.efficiency == b.efficiency
                    && a.topmost == b.topmost
                    && a.has_window == b.has_window
            }
            _ => false,
        }
    }
}

fn rows_equal(left: Option<&ProcRow>, right: Option<&ProcRow>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.pid == b.pid
                && a.name == b.name
                && a.exe == b.exe
                && a.status == b.status
                && a.cpu == b.cpu
                && a.mem == b.mem
                && a.disk_read == b.disk_read
                && a.disk_write == b.disk_write
                && a.net_rx == b.net_rx
                && a.net_tx == b.net_tx
                && a.gpu == b.gpu
                && a.has_window == b.has_window
                && a.efficiency == b.efficiency
                && a.topmost == b.topmost
        }
        _ => false,
    }
}

#[derive(Clone, PartialEq)]
struct ProcUi {
    sort: String,
    descending: bool,
    collapsed: Vec<String>,
    selected: u32,
}

impl Default for ProcUi {
    fn default() -> Self {
        Self {
            sort: "cpu".to_owned(),
            descending: true,
            collapsed: Vec::new(),
            selected: 0,
        }
    }
}

fn proc_ui() -> Signal<ProcUi> {
    global::<ProcUi>()
}

fn proc_sort() -> String {
    proc_ui().get().sort
}

fn proc_descending() -> bool {
    proc_ui().get().descending
}

fn proc_selected() -> u32 {
    proc_ui().get().selected
}

fn proc_collapsed() -> Vec<String> {
    proc_ui().get().collapsed
}

fn columns() -> Vec<Column> {
    vec![
        Column::flexible("name", tr("Name"), 180.0, 320.0),
        Column::fixed("status", tr("Status"), 84.0),
        Column::right("cpu", tr("CPU"), 72.0),
        Column::right("mem", tr("Memory"), 92.0),
        Column::right("disk", tr("Disk"), 88.0),
        Column::right("net", tr("Network"), 84.0),
        Column::right("gpu", tr("GPU"), 62.0),
    ]
}

fn totals(rows: &[ProcRow]) -> Totals {
    rows.iter().fold(Totals::default(), |sum, row| Totals {
        cpu: sum.cpu + row.cpu,
        mem: sum.mem + row.mem,
        disk: sum.disk + row.disk_read + row.disk_write,
        net: sum.net + row.net_rx + row.net_tx,
        gpu: sum.gpu + row.gpu,
    })
}

enum SortValue {
    Text(String),
    Number(f64),
}

fn metric(row: &ProcRow, key: &str) -> SortValue {
    match key {
        "name" => SortValue::Text(row.name.to_lowercase()),
        "status" => SortValue::Text(row.status.clone()),
        "cpu" => SortValue::Number(row.cpu as f64),
        "mem" => SortValue::Number(row.mem as f64),
        "disk" => SortValue::Number((row.disk_read + row.disk_write) as f64),
        "net" => SortValue::Number((row.net_rx + row.net_tx) as f64),
        _ => SortValue::Number(row.gpu as f64),
    }
}

fn metric_of(totals: &Totals, key: &str) -> f64 {
    match key {
        "cpu" => totals.cpu as f64,
        "mem" => totals.mem as f64,
        "disk" => totals.disk as f64,
        "gpu" => totals.gpu as f64,
        _ => totals.cpu as f64,
    }
}

/// Folds the snapshot into the sections, groups and rows the list shows.
fn build_rows(
    snap: &Snapshot,
    query: &str,
    key: &str,
    desc: bool,
    closed: &[String],
) -> Vec<RowItem> {
    let mut out = Vec::new();
    let visible: Vec<&ProcRow> = snap
        .procs
        .iter()
        .filter(|row| {
            query.is_empty()
                || row.name.to_lowercase().contains(query)
                || row.exe.to_lowercase().contains(query)
                || row.pid.to_string() == query
        })
        .collect();

    let mut group_order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, Vec<ProcRow>> = HashMap::new();
    for row in visible {
        let group = if row.exe.is_empty() {
            format!("name:{}", row.name)
        } else {
            row.exe.to_lowercase()
        };
        if !groups.contains_key(&group) {
            group_order.push(group.clone());
        }
        groups.entry(group).or_default().push(row.clone());
    }

    let mut apps: Vec<(String, Vec<ProcRow>)> = Vec::new();
    let mut background: Vec<(String, Vec<ProcRow>)> = Vec::new();
    for group in group_order {
        let members = groups.remove(&group).unwrap_or_default();
        let is_app = members.iter().any(|row| row.has_window);
        if is_app {
            apps.push((group, members));
        } else {
            background.push((group, members));
        }
    }

    let order = |list: &mut Vec<(String, Vec<ProcRow>)>| {
        list.sort_by(|left, right| {
            let a = totals(&left.1);
            let b = totals(&right.1);
            if key == "name" {
                let cmp = left.0.cmp(&right.0);
                if desc { cmp.reverse() } else { cmp }
            } else {
                let diff = metric_of(&b, key) - metric_of(&a, key);
                if desc {
                    diff.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
                } else {
                    (-diff)
                        .partial_cmp(&0.0)
                        .unwrap_or(std::cmp::Ordering::Equal)
                }
            }
        });
    };
    order(&mut apps);
    order(&mut background);

    let mut push =
        |section: &str, label: &str, list: Vec<(String, Vec<ProcRow>)>, has_window: bool| {
            if list.is_empty() {
                return;
            }
            let count = list.len();
            out.push(RowItem {
                kind: RowKind::Section,
                key: format!("section:{section}"),
                title: format!("{} ({})", tr(label), count),
                count,
                depth: 0,
                row: None,
                sum: Totals::default(),
                group: String::new(),
                has_window,
                efficiency: false,
                topmost: false,
            });
            for (group_key, mut members) in list {
                members.sort_by(|a, b| {
                    if key == "name" {
                        let cmp = a.name.cmp(&b.name);
                        if desc { cmp.reverse() } else { cmp }
                    } else {
                        match (metric(a, key), metric(b, key)) {
                            (SortValue::Text(left), SortValue::Text(right)) => {
                                let cmp = left.cmp(&right);
                                if desc { cmp.reverse() } else { cmp }
                            }
                            (left, right) => {
                                let left = match left {
                                    SortValue::Text(s) => s.parse::<f64>().unwrap_or(0.0),
                                    SortValue::Number(n) => n,
                                };
                                let right = match right {
                                    SortValue::Text(s) => s.parse::<f64>().unwrap_or(0.0),
                                    SortValue::Number(n) => n,
                                };
                                let diff = if desc { right - left } else { left - right };
                                diff.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
                            }
                        }
                    }
                });
                if members.len() == 1 {
                    let row = members.remove(0);
                    out.push(RowItem {
                        kind: RowKind::Proc,
                        key: format!("proc:{}", row.pid),
                        title: row.name.clone(),
                        count: 1,
                        depth: 0,
                        sum: totals(std::slice::from_ref(&row)),
                        group: group_key,
                        has_window: row.has_window,
                        efficiency: row.efficiency,
                        topmost: row.topmost,
                        row: Some(row),
                    });
                } else {
                    let all_efficiency = members.iter().all(|row| row.efficiency);
                    let app_title = rtm_types::strip_exe_suffix(&members[0].name).to_owned();
                    let topmost = members[0].topmost;
                    let sum = totals(&members);
                    out.push(RowItem {
                        kind: RowKind::App,
                        key: format!("app:{group_key}"),
                        title: app_title,
                        count: members.len(),
                        depth: 0,
                        row: Some(members[0].clone()),
                        sum,
                        group: group_key.clone(),
                        has_window,
                        efficiency: all_efficiency,
                        topmost,
                    });
                    if !closed.iter().any(|c| c == &group_key) {
                        for row in members {
                            out.push(RowItem {
                                kind: RowKind::Proc,
                                key: format!("proc:{}", row.pid),
                                title: row.name.clone(),
                                count: 1,
                                depth: 1,
                                sum: totals(std::slice::from_ref(&row)),
                                group: group_key.clone(),
                                has_window: row.has_window,
                                efficiency: row.efficiency,
                                topmost: row.topmost,
                                row: Some(row),
                            });
                        }
                    }
                }
            }
        };
    push("apps", "Apps", apps, true);
    push("background", "Background processes", background, false);
    out
}

fn toggle_group(key: &str) {
    proc_ui().update(|state| {
        if let Some(pos) = state.collapsed.iter().position(|k| k == key) {
            state.collapsed.remove(pos);
        } else {
            state.collapsed.push(key.to_owned());
        }
    });
}

thread_local! {
    static LAST_PRESS: std::cell::RefCell<(String, Option<std::time::Instant>)> =
        const { std::cell::RefCell::new((String::new(), None)) };
}

/// Toggles a group (or selects a process) from anywhere in the row. A repeat
/// within 250 ms is ignored so a press that reaches both a cell and its row
/// does not undo itself.
fn press_row(item: &RowItem) {
    let now = std::time::Instant::now();
    let skip = LAST_PRESS.with(|last| {
        let mut last = last.borrow_mut();
        let repeat = last.0 == item.key
            && last
                .1
                .is_some_and(|at| now.duration_since(at) < std::time::Duration::from_millis(250));
        if !repeat {
            last.0 = item.key.clone();
            last.1 = Some(now);
        }
        repeat
    });
    if skip {
        return;
    }
    if item.kind == RowKind::App {
        toggle_group(&item.group);
    }
    if let Some(row) = &item.row {
        proc_ui().update(|state| state.selected = row.pid);
    }
}

fn heat_amount(value: f64, largest: f64) -> f32 {
    if largest <= 0.0 || value <= 0.0 {
        return 0.0;
    }
    let share = value / largest;
    if share < 0.04 {
        return 0.0;
    }
    (0.12 + share * 0.88).min(1.0) as f32
}

fn set_sort(key: &str) {
    proc_ui().update(|state| {
        if state.sort == key {
            state.descending = !state.descending;
        } else {
            state.sort = key.to_owned();
            state.descending = !matches!(key, "name" | "status");
        }
    });
}

fn menu_for(item: &RowItem) -> Vec<MenuItem> {
    let Some(row) = item.row.clone() else {
        return Vec::new();
    };
    let mut items: Vec<MenuItem> = Vec::new();
    if item.kind == RowKind::App {
        let collapsed = proc_collapsed().iter().any(|k| k == &item.group);
        let group = item.group.clone();
        items.push(
            MenuItem::new(if collapsed { "Expand" } else { "Collapse" })
                .on_select(move || toggle_group(&group)),
        );
        items.push(MenuItem::separator());
    }
    let pid = row.pid;
    let is_app = item.kind == RowKind::App;
    items.push(
        MenuItem::new(tr("End task"))
            .shortcut("delete")
            .on_select(move || {
                if is_app {
                    let _ = act(sys::terminate_tree(pid).map(|_| ()), None);
                } else {
                    let _ = act(sys::terminate(pid), None);
                }
            }),
    );
    if item.kind == RowKind::App {
        items.push(MenuItem::new(tr("End process tree")).on_select(move || {
            let _ = act(sys::terminate_tree(pid).map(|_| ()), None);
        }));
    }
    items.push(MenuItem::separator());
    let efficiency = item.efficiency;
    let title = item.title.clone();
    items.push(
        MenuItem::new(tr("Efficiency mode"))
            .checked(efficiency)
            .on_select(move || {
                let message = if efficiency {
                    tr_args("%{0}: efficiency mode off", std::slice::from_ref(&title))
                } else {
                    tr_args("%{0}: efficiency mode on", std::slice::from_ref(&title))
                };
                let _ = act(sys::set_efficiency(pid, !efficiency), Some(message));
            }),
    );
    let topmost = item.topmost;
    let has_window = row.has_window;
    items.push(
        MenuItem::new(tr("Always on top"))
            .checked(topmost)
            .disabled(!has_window)
            .on_select(move || {
                let _ = act(sys::set_topmost(pid, !topmost), None);
            }),
    );
    if has_window {
        items.push(
            MenuItem::new("Switch to")
                .disabled(true)
                .on_select(move || {
                    let _ = act(sys::set_topmost(pid, topmost), None);
                }),
        );
    }
    items.push(MenuItem::separator());
    let dump_pid = row.pid;
    let dump_name = row.name.clone();
    items.push(MenuItem::new(tr("Create dump file")).on_select(move || {
        match sys::create_dump(dump_pid, &dump_name) {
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
    let prop_exe = row.exe.clone();
    items.push(
        MenuItem::new(tr("Properties"))
            .disabled(prop_exe.is_empty())
            .on_select(move || {
                let _ = act(sys::properties(&prop_exe), None);
            }),
    );
    items.push(MenuItem::separator());
    let details_pid = row.pid;
    items.push(MenuItem::new(tr("Go to details")).on_select(move || open_details(details_pid)));
    items
}

fn popup_menu(event: &ContextMenuEvent, item: &RowItem) {
    let items = menu_for(item);
    if items.is_empty() {
        return;
    }
    drop(popup_menu_at(items, event.page_position));
}

fn transparent() -> Hsla {
    transparent_black()
}

fn row_view(
    item: Memo<Option<RowItem>>,
    columns: Memo<Vec<Column>>,
    largest_mem: Memo<f64>,
    largest_disk: Memo<f64>,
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
            let Some(item) = item.get() else {
                return transparent();
            };
            let selected = item
                .row
                .as_ref()
                .is_some_and(|row| proc_selected() == row.pid);
            if selected {
                ui().selected
            } else if item.kind == RowKind::App {
                ui().subtle
            } else {
                ui().page
            }
        })
        .border_b_1()
        .border_color(move || ui().border)
        .motion_colors(120.0)
        .hover(|s| s.bg(move || ui().hover))
        .on_press(move || {
            if let Some(item) = item.get() {
                press_row(&item);
            }
        })
        .on_context_menu(move |event: &ContextMenuEvent| {
            if let Some(item) = item.get() {
                popup_menu(event, &item);
            }
        })
        .child(each(
            columns,
            |column: &Column| column.key.clone(),
            move |col, _| cell_for(col, item, largest_mem, largest_disk),
        ))
}

fn cell_for(
    col: ReadSignal<Column>,
    item: Memo<Option<RowItem>>,
    largest_mem: Memo<f64>,
    largest_disk: Memo<f64>,
) -> AnyElement {
    let key = untracked(|| col.get().key);
    let width = move || col.get().width;
    match key.as_str() {
        "name" => view()
            .w(move || px(width()))
            .flex_shrink_0()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .pl(move || {
                px(item.with(|i| {
                    i.as_ref()
                        .map(|item| item.depth as f32 * 22.0)
                        .unwrap_or(0.0)
                }))
            })
            .overflow_hidden()
            .child(when(
                move || item.with(|i| i.as_ref().is_some_and(|x| x.kind == RowKind::App)),
                move || {
                    dynamic(move || {
                        let collapsed = item.with(|i| {
                            i.as_ref()
                                .is_some_and(|x| proc_collapsed().iter().any(|k| k == &x.group))
                        });
                        icon(
                            if collapsed {
                                glyph::CHEVRON_RIGHT
                            } else {
                                glyph::CHEVRON_DOWN
                            },
                            10.0,
                            |p| p.muted,
                        )
                    })
                },
            ))
            .child(proc_icon(
                move || {
                    item.with(|i| {
                        i.as_ref()
                            .and_then(|x| x.row.as_ref())
                            .map(|r| r.exe.clone())
                            .unwrap_or_default()
                    })
                },
                move || item.with(|i| i.as_ref().map(|x| x.title.clone()).unwrap_or_default()),
            ))
            .child(
                ui_text(
                    move || item.with(|i| i.as_ref().map(|x| x.title.clone()).unwrap_or_default()),
                    13.0,
                    Weight::Body,
                    move |p| {
                        if item.with(|i| i.as_ref().is_some_and(|x| x.kind == RowKind::App)) {
                            p.muted
                        } else {
                            p.text
                        }
                    },
                )
                .ellipsis(),
            )
            .child(when(
                move || item.with(|i| i.as_ref().is_some_and(|x| x.efficiency)),
                move || icon(glyph::LEAF, 12.0, |p| p.accent),
            ))
            .child(when(
                move || item.with(|i| i.as_ref().is_some_and(|x| x.count > 1)),
                move || {
                    ui_text(
                        move || {
                            format!(
                                "({})",
                                item.with(|i| i.as_ref().map(|x| x.count).unwrap_or(1))
                            )
                        },
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                    .flex_shrink_0()
                },
            ))
            .into_element(),
        "status" => cell(
            width,
            move || {
                item.with(|i| match i {
                    Some(item) if item.kind != RowKind::App => item
                        .row
                        .as_ref()
                        .map(|row| tr_status(&row.status))
                        .unwrap_or_default(),
                    _ => String::new(),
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
            move || {
                percent(
                    item.with(|i| i.as_ref().map(|x| x.sum.cpu).unwrap_or(0.0)),
                    0,
                )
            },
            true,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "mem" => cell(
            width,
            move || bytes(item.with(|i| i.as_ref().map(|x| x.sum.mem).unwrap_or(0))),
            true,
            || false,
            false,
            move || {
                let heat = item.with(|i| {
                    heat_amount(
                        i.as_ref().map(|x| x.sum.mem as f64).unwrap_or(0.0),
                        largest_mem.get(),
                    )
                });
                if heat > 0.0 {
                    wash(ui().page, ui().heat, heat)
                } else {
                    transparent()
                }
            },
        )
        .into_element(),
        "disk" => cell(
            width,
            move || bytes(item.with(|i| i.as_ref().map(|x| x.sum.disk).unwrap_or(0))),
            true,
            || false,
            false,
            move || {
                let heat = item.with(|i| {
                    heat_amount(
                        i.as_ref().map(|x| x.sum.disk as f64).unwrap_or(0.0),
                        largest_disk.get(),
                    )
                });
                if heat > 0.0 {
                    wash(ui().page, ui().heat, heat)
                } else {
                    transparent()
                }
            },
        )
        .into_element(),
        "net" => cell(
            width,
            move || rate(item.with(|i| i.as_ref().map(|x| x.sum.net).unwrap_or(0))),
            true,
            move || item.with(|i| i.as_ref().map(|x| x.sum.net).unwrap_or(0) == 0),
            false,
            transparent,
        )
        .into_element(),
        "gpu" => cell(
            width,
            move || match item.with(|i| i.as_ref().cloned()) {
                Some(item) if item.kind != RowKind::App => {
                    percent(item.row.as_ref().map(|r| r.gpu).unwrap_or(0.0), 0)
                }
                _ => String::new(),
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

fn section_row(item: Memo<Option<RowItem>>, columns: Memo<Vec<Column>>) -> impl IntoElement {
    view()
        .w(move || px(table_row_width(&columns.get())))
        .h(px(30.0))
        .flex_shrink(0.0)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .bg(move || ui().subtle)
        .border_t_1()
        .border_color(move || ui().border)
        .child(
            ui_text(
                move || item.with(|i| i.as_ref().map(|x| x.title.clone()).unwrap_or_default()),
                12.0,
                Weight::Fixed(600),
                |p| p.muted,
            )
            .number_of_lines(1),
        )
}

pub fn processes_page() -> impl IntoElement {
    let frame_width = signal(0.0_f32);
    let column_layout = ColumnLayout::new("processes", columns);
    let rows = computed(move || {
        let snap = snapshot().get();
        let query = search_query().trim().to_lowercase();
        build_rows(
            &snap,
            &query,
            &proc_sort(),
            proc_descending(),
            &proc_collapsed(),
        )
    });
    let largest_mem = computed(move || {
        snapshot().with(|snap| {
            snap.procs
                .iter()
                .map(|row| row.mem as f64)
                .fold(1.0, f64::max)
        })
    });
    let largest_disk = computed(move || {
        snapshot().with(|snap| {
            snap.procs
                .iter()
                .map(|row| (row.disk_read + row.disk_write) as f64)
                .fold(1.0, f64::max)
        })
    });
    let chosen = computed(move || {
        let pid = proc_selected();
        ChosenRow(snapshot().with(|snap| snap.procs.iter().find(|row| row.pid == pid).cloned()))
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
        move || rows.with(Vec::len),
        move |at| {
            let item = computed(move || list_rows.with(|list| list.get(at.index()).cloned()));
            let section_item = item;
            let proc_item = item;
            when(
                move || item.with(|i| i.as_ref().is_some_and(|x| x.kind == RowKind::Section)),
                move || section_row(section_item, list_columns),
            )
            .otherwise(move || row_view(proc_item, list_columns, largest_mem, largest_disk))
        },
    )
    .key_at(move |index| {
        rows.with(|list| {
            list.get(index)
                .map(|item| item.key.clone())
                .unwrap_or_default()
        })
    })
    .estimated_item_size(px(34.0))
    .flex_1()
    .empty(empty(move || tr("No processes match the search")));

    let end_task_chosen = chosen;
    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Processes"),
            Some(Rc::new(move || {
                tr_args(
                    "%{0} processes",
                    &[snapshot().with(|s| s.procs.len()).to_string()],
                )
            })),
            vec![
                tool_button(
                    move || tr("Run new task"),
                    Some(glyph::PLUS),
                    false,
                    false,
                    crate::shell::open_run_task_dialog,
                )
                .into_element(),
                tool_button(
                    move || tr("End task"),
                    Some(glyph::CLOSE),
                    false,
                    move || end_task_chosen.with(|c| c.0.is_none()),
                    move || {
                        if let Some(row) = end_task_chosen.get().0 {
                            let _ = act(sys::terminate(row.pid), None);
                        }
                    },
                )
                .into_element(),
                tool_button(
                    move || tr("Efficiency mode"),
                    Some(glyph::LEAF),
                    false,
                    move || end_task_chosen.with(|c| c.0.is_none()),
                    move || {
                        if let Some(row) = end_task_chosen.get().0 {
                            let _ = act(sys::set_efficiency(row.pid, !row.efficiency), None);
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
                    "processes-scroll",
                    layout,
                    column_layout,
                    proc_sort,
                    proc_descending,
                    move |key: &str| set_sort(key),
                    list,
                )),
        )
}

#[allow(dead_code)]
fn _palette_marker(_: &Palette) {}
