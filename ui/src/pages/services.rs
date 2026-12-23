//! Services: the installed services with their state, and the controls the
//! Windows 11 context menu offers (start, stop, open Services, go to details).

use std::rc::Rc;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;
use rtm_types::ServiceItem;

use crate::i18n::{tr, tr_args};
use crate::recycle;
use crate::state::{act, search_query, services};
use crate::sys;
use crate::theme::{MotionStyle, ui};
use crate::ui::{
    Column, ColumnLayout, ROW_PADDING, cell, empty, glyph, page_heading, table_frame,
    table_row_width, tool_button,
};

#[derive(Clone, PartialEq)]
struct ServicesUi {
    sort: String,
    descending: bool,
    selected: String,
}

impl Default for ServicesUi {
    fn default() -> Self {
        Self {
            sort: "name".to_owned(),
            descending: false,
            selected: String::new(),
        }
    }
}

fn services_ui() -> Signal<ServicesUi> {
    global::<ServicesUi>()
}

fn svc_sort() -> String {
    services_ui().get().sort
}

fn svc_descending() -> bool {
    services_ui().get().descending
}

fn columns() -> Vec<Column> {
    vec![
        Column::flexible("name", tr("Name"), 180.0, 320.0),
        Column::right("pid", tr("PID"), 72.0),
        Column::flexible("description", tr("Description"), 220.0, 480.0),
        Column::fixed("status", tr("Status"), 100.0),
        Column::fixed("group", tr("Group"), 140.0),
    ]
}

fn same_service(a: &ServiceItem, b: &ServiceItem) -> bool {
    a.name == b.name
        && a.display == b.display
        && a.description == b.description
        && a.group == b.group
        && a.status == b.status
        && a.pid == b.pid
        && a.running == b.running
}

#[derive(Clone)]
struct ServiceRows(Vec<ServiceItem>);

impl PartialEq for ServiceRows {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(other.0.iter())
                .all(|(a, b)| same_service(a, b))
    }
}

/// One row's service, with the memo's equality.
#[derive(Clone)]
struct ServiceEntry(ServiceItem);

impl std::ops::Deref for ServiceEntry {
    type Target = ServiceItem;
    fn deref(&self) -> &ServiceItem {
        &self.0
    }
}

impl PartialEq for ServiceEntry {
    fn eq(&self, other: &Self) -> bool {
        same_service(&self.0, &other.0)
    }
}

fn build_rows(list: Vec<ServiceItem>, query: &str, key: &str, desc: bool) -> Vec<ServiceItem> {
    let query = query.trim().to_lowercase();
    let mut rows: Vec<ServiceItem> = list
        .into_iter()
        .filter(|service| {
            query.is_empty()
                || service.name.to_lowercase().contains(&query)
                || service.display.to_lowercase().contains(&query)
                || service.description.to_lowercase().contains(&query)
        })
        .collect();
    rows.sort_by(|a, b| {
        if key == "pid" {
            let diff = if desc {
                b.pid as i64 - a.pid as i64
            } else {
                a.pid as i64 - b.pid as i64
            };
            return diff.cmp(&0);
        }
        let left = if key == "status" { &a.status } else { &a.name };
        let right = if key == "status" { &b.status } else { &b.name };
        let cmp = left.cmp(right);
        if desc { cmp.reverse() } else { cmp }
    });
    rows
}

fn menu_for(service: &ServiceItem) -> Vec<MenuItem> {
    let name = service.name.clone();
    let display = service.display.clone();
    let mut items = Vec::new();
    let (start_name, start_display) = (name.clone(), display.clone());
    items.push(
        MenuItem::new(tr("Start"))
            .disabled(service.running)
            .on_select(move || {
                let message = tr_args("%{0} started", std::slice::from_ref(&start_display));
                let _ = act(sys::service_control(&start_name, true), Some(message));
            }),
    );
    let (stop_name, stop_display) = (name.clone(), display.clone());
    items.push(
        MenuItem::new(tr("Stop"))
            .disabled(!service.running)
            .on_select(move || {
                let message = tr_args("%{0} stopped", std::slice::from_ref(&stop_display));
                let _ = act(sys::service_control(&stop_name, false), Some(message));
            }),
    );
    let (restart_name, restart_display) = (name.clone(), display.clone());
    items.push(
        MenuItem::new(tr("Restart"))
            .disabled(!service.running)
            .on_select(move || {
                if act(sys::service_control(&restart_name, false), None) {
                    let message = tr_args("%{0} restarted", std::slice::from_ref(&restart_display));
                    let _ = act(sys::service_control(&restart_name, true), Some(message));
                }
            }),
    );
    items.push(MenuItem::separator());
    items.push(MenuItem::new(tr("Open Services")).on_select(move || {
        let _ = act(sys::run_task("services.msc"), None);
    }));
    items.push(MenuItem::separator());
    let search_display = display.clone();
    items.push(MenuItem::new(tr("Search online")).on_select(move || {
        let _ = act(sys::search_online(&search_display), None);
    }));
    let copy_display = display.clone();
    items.push(MenuItem::new(tr("Copy name")).on_select(move || {
        drop(set_clipboard_text(copy_display.clone()));
    }));
    items.push(MenuItem::separator());
    // Deleting asks first: the configuration is exported to the recycle bin,
    // but the service leaves the system right away.
    let (delete_name, delete_display) = (name, display);
    items.push(
        MenuItem::new(tr("Delete service"))
            .destructive(true)
            .on_select(move || recycle::ask_delete(&delete_name, &delete_display)),
    );
    items
}

fn row_view(item: Memo<ServiceEntry>, columns: Memo<Vec<Column>>) -> impl IntoElement {
    view()
        .w(move || px(table_row_width(&columns.get())))
        .h(px(34.0))
        .flex_shrink(0.0)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_row()
        .items_center()
        .bg(move || {
            if services_ui().get().selected == item.with(|s| s.name.clone()) {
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
            let name = item.with(|s| s.name.clone());
            services_ui().update(|state| state.selected = name);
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

fn cell_for(col: ReadSignal<Column>, item: Memo<ServiceEntry>) -> AnyElement {
    let key = untracked(|| col.get().key);
    let width = move || col.get().width;
    match key.as_str() {
        "name" => cell(
            width,
            move || item.with(|s| s.name.clone()),
            false,
            || false,
            true,
            transparent,
        )
        .into_element(),
        "pid" => cell(
            width,
            move || item.with(|s| s.pid).to_string(),
            true,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "description" => cell(
            width,
            move || {
                item.with(|s| {
                    if s.description.is_empty() {
                        s.display.clone()
                    } else {
                        s.description.clone()
                    }
                })
            },
            false,
            || true,
            false,
            transparent,
        )
        .into_element(),
        "status" => cell(
            width,
            move || item.with(|s| s.status.clone()),
            false,
            || false,
            false,
            transparent,
        )
        .into_element(),
        "group" => cell(
            width,
            move || {
                item.with(|s| {
                    if s.group.is_empty() {
                        "—".to_owned()
                    } else {
                        s.group.clone()
                    }
                })
            },
            false,
            || true,
            false,
            transparent,
        )
        .into_element(),
        _ => view().into_element(),
    }
}

pub fn services_page() -> impl IntoElement {
    let frame_width = signal(0.0_f32);
    let column_layout = ColumnLayout::new("services", columns);
    let rows = computed(move || {
        ServiceRows(build_rows(
            services().get(),
            &search_query(),
            &svc_sort(),
            svc_descending(),
        ))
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
                ServiceEntry(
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
                .map(|s| s.name.clone())
                .unwrap_or_default()
        })
    })
    .estimated_item_size(px(34.0))
    .flex_1()
    .empty(empty(move || tr("No services match the search")));

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Services"),
            Some(Rc::new(move || {
                tr_args("%{0} services", &[services().with(Vec::len).to_string()])
            })),
            vec![
                tool_button(
                    move || tr("Recycle bin"),
                    Some(glyph::TRASH),
                    false,
                    false,
                    recycle::open,
                )
                .into_element(),
                tool_button(
                    move || tr("Open Services"),
                    None,
                    false,
                    false,
                    || {
                        let _ = act(sys::run_task("services.msc"), None);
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
                .pb(px(16.0))
                .child(table_frame(
                    frame_width,
                    "services-scroll",
                    layout,
                    column_layout,
                    svc_sort,
                    svc_descending,
                    move |key: &str| {
                        services_ui().update(|state| {
                            if state.sort == key {
                                state.descending = !state.descending;
                            } else {
                                state.sort = key.to_owned();
                                state.descending = false;
                            }
                        });
                    },
                    list,
                )),
        )
}
