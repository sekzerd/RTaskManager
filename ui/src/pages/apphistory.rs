//! App history: what Windows' SRUM store says each app used over the last
//! day, week or month. The Rust side queries it on its own thread, so this
//! page only switches the range and reads the cache.

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;
use rtm_types::AppEntry;

use crate::format::{bytes, cpu_time};
use crate::i18n::{tr, tr_args};
use crate::state::{act, history, history_range, search_query, set_history_range};
use crate::sys;
use crate::theme::{Ellipsis, MotionStyle, Weight, ui, ui_text};
use crate::ui::{
    Column, ColumnLayout, ROW_PADDING, cell, empty, page_heading, proc_icon, table_frame,
    table_row_width,
};

fn columns() -> Vec<Column> {
    vec![
        Column::flexible("name", tr("Name"), 160.0, 320.0),
        Column::right("cpu", tr("CPU time"), 120.0),
        Column::right("net", tr("Network"), 120.0),
        Column::right("metered", tr("Metered network"), 130.0),
    ]
}

const RANGES: [(&str, &str); 3] = [
    ("day", "Last 24 hours"),
    ("week", "Last 7 days"),
    ("month", "Last 30 days"),
];

fn same_entry(a: &AppEntry, b: &AppEntry) -> bool {
    a.name == b.name
        && a.cpu_seconds == b.cpu_seconds
        && a.network_bytes == b.network_bytes
        && a.metered_bytes == b.metered_bytes
}

#[derive(Clone)]
struct HistoryRows(Vec<AppEntry>);

impl PartialEq for HistoryRows {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(other.0.iter())
                .all(|(a, b)| same_entry(a, b))
    }
}

#[derive(Clone)]
struct AppItem(AppEntry);

impl std::ops::Deref for AppItem {
    type Target = AppEntry;
    fn deref(&self) -> &AppEntry {
        &self.0
    }
}

impl PartialEq for AppItem {
    fn eq(&self, other: &Self) -> bool {
        same_entry(&self.0, &other.0)
    }
}

#[derive(Clone, PartialEq, Default)]
struct HistoryUi {
    selected: String,
}

fn history_ui() -> Signal<HistoryUi> {
    global::<HistoryUi>()
}

fn menu_for(entry: &AppEntry) -> Vec<MenuItem> {
    let mut items = Vec::new();
    let name = entry.name.clone();
    items.push(MenuItem::new(tr("Search online")).on_select(move || {
        let _ = act(sys::search_online(&name), None);
    }));
    let copy_name = entry.name.clone();
    items.push(MenuItem::new(tr("Copy name")).on_select(move || {
        drop(set_clipboard_text(copy_name.clone()));
    }));
    items
}

fn row_view(item: Memo<AppItem>, columns: Memo<Vec<Column>>) -> impl IntoElement {
    view()
        .w(move || px(table_row_width(&columns.get())))
        .h(px(34.0))
        .flex_shrink(0.0)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .bg(move || {
            if history_ui().get().selected == item.with(|e| e.name.clone()) {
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
            let name = item.with(|e| e.name.clone());
            history_ui().update(|state| state.selected = name);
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

fn cell_for(col: ReadSignal<Column>, item: Memo<AppItem>) -> AnyElement {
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
                move || item.with(|e| e.name.clone()),
                move || item.with(|e| e.name.clone()),
            ))
            .child(
                ui_text(
                    move || item.with(|e| e.name.clone()),
                    13.0,
                    Weight::Body,
                    |p| p.text,
                )
                .ellipsis(),
            )
            .into_element(),
        "cpu" => cell(
            width,
            move || cpu_time(item.with(|e| e.cpu_seconds)),
            true,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "net" => cell(
            width,
            move || bytes(item.with(|e| e.network_bytes)),
            true,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "metered" => cell(
            width,
            move || {
                item.with(|e| {
                    if e.metered_bytes == 0 {
                        "—".to_owned()
                    } else {
                        bytes(e.metered_bytes)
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

fn build_rows() -> Vec<AppEntry> {
    let query = search_query().trim().to_lowercase();
    let mut rows: Vec<AppEntry> = history()
        .get()
        .into_iter()
        .filter(|entry| query.is_empty() || entry.name.to_lowercase().contains(&query))
        .collect();
    rows.sort_by(|a, b| {
        b.cpu_seconds
            .partial_cmp(&a.cpu_seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    rows
}

pub fn app_history_page() -> impl IntoElement {
    let frame_width = signal(0.0_f32);
    let column_layout = ColumnLayout::new("apphistory", columns);
    let rows = computed(move || HistoryRows(build_rows()));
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
                AppItem(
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
                .map(|entry| entry.name.clone())
                .unwrap_or_default()
        })
    })
    .estimated_item_size(px(34.0))
    .flex_1()
    .empty(empty(move || tr("Nothing recorded for this range")));

    let ranges = view()
        .flex_row()
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(5.0))
        .overflow_hidden()
        .children(RANGES.iter().map(|&(id, label)| {
            view()
                .role(AccessibilityRole::Tab)
                .accessibility_state(move || {
                    let mut state = AccessibilityState::default();
                    state.selected = history_range() == id;
                    state
                })
                .on_press(move || set_history_range(id))
                .h(px(30.0))
                .pl(px(12.0))
                .pr(px(12.0))
                .items_center()
                .justify_center()
                .bg(move || {
                    if history_range() == id {
                        ui().accent
                    } else {
                        transparent_black()
                    }
                })
                .motion(140.0)
                .hover(move |s| {
                    s.bg(move || {
                        if history_range() == id {
                            ui().accent
                        } else {
                            ui().hover
                        }
                    })
                })
                .child(ui_text(tr(label), 12.0, Weight::Body, move |p| {
                    if history_range() == id {
                        p.accent_text
                    } else {
                        p.text
                    }
                }))
        }));

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("App history"),
            Some(Rc::new(move || {
                tr_args("%{0} apps", &[history().with(Vec::len).to_string()])
            })),
            vec![ranges.into_element()],
        ))
        .child(
            view()
                .flex_1()
                .pl(px(20.0))
                .pr(px(20.0))
                .pb(px(16.0))
                .child(table_frame(
                    frame_width,
                    "apphistory-scroll",
                    layout,
                    column_layout,
                    String::new,
                    || false,
                    |_: &str| {},
                    list,
                )),
        )
}
