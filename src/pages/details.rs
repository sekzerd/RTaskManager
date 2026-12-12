//! Details page: a wide, sortable table of every process plus a detail card for
//! the selected row.
//!
//! Rows carry Windows Task Manager's Details-tab context menu: end the process
//! or its whole tree, choose which resource-value columns are shown, efficiency
//! mode, always-on-top, create a dump, go to the hosting service and the shell
//! actions. The menu state is snapshotted at render time, so it keeps pointing
//! at the row it was opened on while the sampler rebuilds the table.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Disableable as _,
    ActiveTheme as _, Icon,  Sizable as _,
    button::{Button, ButtonVariants as _},
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::ImageSource;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::app::TaskManager;
use crate::ui::{page_heading, page_subtitle};
use crate::i18n::{self, Language};
use crate::pages::list::menu_item;
use crate::pages::processes::{MenuTarget, RowAction};
use crate::sampler::ProcRow;
use crate::z::zp;

/// One column of the Details table, defined once so a column the "Resource
/// values" submenu hides can be put back in its canonical slot later.
struct ColumnSpec {
    key: &'static str,
    /// English source text; translated when the column is built.
    label: &'static str,
    width: f32,
    min_width: Option<f32>,
    right: bool,
    sortable: bool,
}

const COLUMNS: [ColumnSpec; 12] = [
    ColumnSpec {
        key: "name",
        label: "Name",
        width: 190.,
        min_width: Some(150.),
        right: false,
        sortable: true,
    },
    ColumnSpec {
        key: "pid",
        label: "PID",
        width: 60.,
        min_width: None,
        right: true,
        sortable: true,
    },
    ColumnSpec {
        key: "status",
        label: "Status",
        width: 85.,
        min_width: None,
        right: false,
        sortable: true,
    },
    ColumnSpec {
        key: "user",
        label: "User name",
        width: 100.,
        min_width: None,
        right: false,
        sortable: true,
    },
    ColumnSpec {
        key: "cpu",
        label: "CPU",
        width: 60.,
        min_width: None,
        right: true,
        sortable: true,
    },
    ColumnSpec {
        key: "mem",
        label: "Memory",
        width: 105.,
        min_width: None,
        right: true,
        sortable: true,
    },
    ColumnSpec {
        key: "disk",
        label: "Disk",
        width: 85.,
        min_width: None,
        right: true,
        sortable: true,
    },
    ColumnSpec {
        key: "net",
        label: "Network",
        width: 60.,
        min_width: None,
        right: true,
        sortable: false,
    },
    ColumnSpec {
        key: "gpu",
        label: "GPU",
        width: 55.,
        min_width: None,
        right: true,
        sortable: true,
    },
    ColumnSpec {
        key: "threads",
        label: "Threads",
        width: 60.,
        min_width: None,
        right: true,
        sortable: true,
    },
    ColumnSpec {
        key: "handles",
        label: "Handles",
        width: 60.,
        min_width: None,
        right: true,
        sortable: true,
    },
    ColumnSpec {
        key: "path",
        label: "Command line",
        width: 230.,
        min_width: Some(140.),
        right: false,
        sortable: false,
    },
];

/// The "Resource values" submenu entries, in Task Manager's order: the column
/// key and the English label the menu shows.
const RESOURCES: [(&str, &str); 5] = [
    ("cpu", "CPU"),
    ("mem", "Memory"),
    ("disk", "Disk"),
    ("net", "Network"),
    ("gpu", "GPU"),
];

fn build_column(spec: &ColumnSpec, width: f32) -> Column {
    let mut column = Column::new(spec.key, i18n::tr(spec.label)).width(zp(width));
    if let Some(min) = spec.min_width {
        column = column.min_width(zp(min));
    }
    if spec.right {
        column = column.text_right();
    }
    if spec.sortable {
        column = column.sortable();
    }
    column
}

fn canonical_index(key: &str) -> usize {
    COLUMNS
        .iter()
        .position(|spec| spec.key == key)
        .unwrap_or(COLUMNS.len())
}

pub struct DetailTable {
    pub rows: Vec<ProcRow>,
    pub columns: Vec<Column>,
    /// Sorted column, by id so a column drag or a restart cannot point it at
    /// the wrong column.
    pub sort_key: Option<String>,
    pub sort_desc: bool,
    pub query: String,
    /// The owning app, so a drag or a sort can be persisted.
    pub app: Option<WeakEntity<TaskManager>>,
    /// Language the column labels were last built for.
    pub labels_language: Option<Language>,
    pub icons: HashMap<String, Arc<RenderImage>>,
    /// PIDs that host at least one Windows service, so a row's menu knows
    /// whether "Go to services" applies.
    pub service_pids: HashSet<u32>,
    /// Resource-value columns hidden from the row menu, by key.
    hidden: HashSet<String>,
    /// Widths of the hidden columns, so restoring one keeps its size.
    hidden_widths: HashMap<String, f32>,
}

impl DetailTable {
    pub fn new() -> Self {
        let columns = COLUMNS
            .iter()
            .map(|spec| build_column(spec, spec.width))
            .collect();
        Self {
            rows: Vec::new(),
            columns,
            sort_key: None,
            sort_desc: true,
            query: String::new(),
            app: None,
            labels_language: Some(i18n::language()),
            icons: HashMap::new(),
            service_pids: HashSet::new(),
            hidden: HashSet::new(),
            hidden_widths: HashMap::new(),
        }
    }

    /// Rebuild the column labels when the interface language changed.
    pub fn localize(&mut self, language: Language) {
        if self.labels_language == Some(language) {
            return;
        }
        self.labels_language = Some(language);
        for column in self.columns.iter_mut() {
            if let Some(spec) = COLUMNS.iter().find(|spec| spec.key == column.key.as_ref()) {
                column.name = i18n::tr(spec.label).into();
            }
        }
    }

    pub fn rebuild(&mut self, procs: &[ProcRow], query: &str) {
        let q = query.trim().to_lowercase();
        self.query = query.to_string();
        self.rows = procs
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.pid.to_string().contains(&q)
                    || p.user.to_lowercase().contains(&q)
                    || p.cmd.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        self.sort_rows();
    }

    fn sort_rows(&mut self) {
        let Some(key) = self.sort_key.clone() else {
            return;
        };
        let desc = self.sort_desc;
        self.rows.sort_by(|a, b| {
            let ord = match key.as_str() {
                "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                "pid" => a.pid.cmp(&b.pid),
                "status" => a.status.cmp(&b.status),
                "user" => a.user.cmp(&b.user),
                "cpu" => a.cpu.total_cmp(&b.cpu),
                "mem" => a.mem.cmp(&b.mem),
                "disk" => a.disk_total().cmp(&b.disk_total()),
                "gpu" => a.gpu.total_cmp(&b.gpu),
                "threads" => a.threads.cmp(&b.threads),
                "handles" => a.handles.cmp(&b.handles),
                _ => std::cmp::Ordering::Equal,
            };
            if desc { ord.reverse() } else { ord }
        });
    }

    pub fn selected(&self, ix: usize) -> Option<&ProcRow> {
        self.rows.get(ix)
    }

    /// Apply a saved layout: display order, widths and the sort column.
    pub fn apply_layout(&mut self, prefs: &crate::settings::ColumnPrefs) {
        let order = &prefs.order;
        self.columns.sort_by_key(|column| {
            order
                .iter()
                .position(|key| key == column.key.as_ref())
                .unwrap_or(order.len())
        });
        for column in self.columns.iter_mut() {
            let key = column.key.to_string();
            if let Some(width) = prefs.width(&key) {
                column.width = zp(width);
            }
            column.sort = if prefs.sort.as_deref() == Some(key.as_str()) {
                Some(if prefs.descending {
                    ColumnSort::Descending
                } else {
                    ColumnSort::Ascending
                })
            } else {
                column.sort.map(|_| ColumnSort::Default)
            };
        }
        self.sort_key = prefs.sort.clone();
        self.sort_desc = prefs.descending;
    }

    /// Order the column at `col_ix` where `to_ix` was. The table indexes this
    /// list by position, so the body cells follow the header.
    pub fn move_column(&mut self, col_ix: usize, to_ix: usize) {
        if col_ix >= self.columns.len() || to_ix >= self.columns.len() || col_ix == to_ix {
            return;
        }
        let column = self.columns.remove(col_ix);
        self.columns.insert(to_ix, column);
    }

    pub fn column_order(&self) -> Vec<String> {
        self.columns
            .iter()
            .map(|column| column.key.to_string())
            .collect()
    }

    /// Whether a resource-value column is currently shown.
    pub fn resource_visible(&self, key: &str) -> bool {
        !self.hidden.contains(key)
    }

    /// Show or hide one resource-value column, as the row menu's "Resource
    /// values" submenu does. A restored column goes back to its place in the
    /// canonical order, and keeps the width it had when it was hidden.
    pub fn set_resource_visible(&mut self, key: &str, visible: bool) {
        if visible == self.resource_visible(key) {
            return;
        }
        if !visible {
            let Some(ix) = self
                .columns
                .iter()
                .position(|column| column.key.as_ref() == key)
            else {
                return;
            };
            let width = f32::from(self.columns[ix].width);
            self.hidden_widths.insert(key.to_string(), width);
            self.columns.remove(ix);
            self.hidden.insert(key.to_string());
            return;
        }
        let Some(spec) = COLUMNS.iter().find(|spec| spec.key == key) else {
            return;
        };
        let width = self.hidden_widths.get(key).copied().unwrap_or(spec.width);
        let column = build_column(spec, width);
        let canonical = canonical_index(key);
        let at = self
            .columns
            .iter()
            .position(|column| canonical_index(column.key.as_ref()) > canonical)
            .unwrap_or(self.columns.len());
        self.columns.insert(at, column);
        self.hidden.remove(key);
    }

    /// Snapshot the row a context menu was opened on. The table rebuilds every
    /// sampling tick, so the menu must not hold a live borrow.
    pub fn menu_target(&self, row_ix: usize) -> Option<MenuTarget> {
        let p = self.rows.get(row_ix)?;
        Some(MenuTarget {
            row_ix,
            label: p.name.clone(),
            exe: p.exe.clone(),
            pid: p.pid,
            pids: vec![p.pid],
            efficiency: p.efficiency,
            has_window: p.has_window,
            has_service: self.service_pids.contains(&p.pid),
            expandable: false,
            expanded: false,
        })
    }

    /// The visible cells of one row as Task Manager's "Copy" puts them on the
    /// clipboard: one line of tab-separated values.
    pub fn row_text(&self, row_ix: usize) -> Option<String> {
        let p = self.rows.get(row_ix)?;
        let cells: Vec<String> = self
            .columns
            .iter()
            .map(|column| cell_text(p, column.key.as_ref()))
            .collect();
        Some(cells.join("\t"))
    }
}

/// The text content of one cell, shared by the renderer and by "Copy" so the
/// clipboard always matches the table.
fn cell_text(p: &ProcRow, key: &str) -> String {
    match key {
        "name" => p.name.clone(),
        "pid" => p.pid.to_string(),
        "status" => i18n::tr_owned(&p.status),
        "user" => p.user.clone(),
        "cpu" => crate::format::percent(p.cpu),
        "mem" => crate::format::bytes(p.mem),
        "disk" => crate::format::rate_or_zero(p.disk_total()),
        "net" => "—".to_string(),
        "gpu" => format!("{:.1}%", p.gpu.min(100.0)),
        "handles" => p.handles.to_string(),
        "threads" => {
            if p.threads == 0 {
                "-".to_string()
            } else {
                p.threads.to_string()
            }
        }
        "path" => p.cmd.clone(),
        _ => String::new(),
    }
}

impl TableDelegate for DetailTable {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        self.columns[col_ix].clone()
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let key = self.columns.get(col_ix).map(|column| column.key.to_string());
        self.sort_key = match sort {
            ColumnSort::Default => None,
            _ => key,
        };
        self.sort_desc = matches!(sort, ColumnSort::Descending);
        self.sort_rows();
        let table_sort = self.sort_key.clone().map(|key| (key, self.sort_desc));
        if let Some(app) = self.app.clone() {
            let _ = app.update(cx, |app, cx| {
                app.set_column_sort(crate::pages::columns::DETAILS, table_sort, cx)
            });
        }
    }

    fn move_column(
        &mut self,
        col_ix: usize,
        to_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        DetailTable::move_column(self, col_ix, to_ix);
        let order = self.column_order();
        if let Some(app) = self.app.clone() {
            let _ = app.update(cx, |app, cx| {
                app.set_column_order(crate::pages::columns::DETAILS, order, cx)
            });
        }
        cx.notify();
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        // The band, border and height come from `DataTable`; the label type is
        // the app's one header style, shared with the hand-drawn list pages.
        let column = &self.columns[col_ix];
        let sorted = self.sort_key.as_deref() == Some(column.key.as_ref());
        crate::pages::list::header_label(cx.theme(), column.name.clone(), sorted)
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(p) = self.rows.get(row_ix) else {
            return div().into_any_element();
        };
        let muted = cx.theme().muted_foreground;
        let key = self.columns[col_ix].key.clone();
        let cell = match key.as_ref() {
            "name" => h_flex()
                .gap_2()
                .items_center()
                .child(self.icon_for(p, cx))
                .child(div().child(p.name.clone())),
            "pid" => div().text_color(muted).child(p.pid.to_string()),
            "status" => div().text_color(muted).child(i18n::tr_owned(&p.status)),
            "user" => div().text_size(zp(12.)).text_color(muted).child(p.user.clone()),
            "cpu" => div().child(crate::format::percent(p.cpu)),
            "mem" => div().child(crate::format::bytes(p.mem)),
            "disk" => div().text_color(muted).child(crate::format::rate_or_zero(p.disk_total())),
            "net" => div().text_color(muted).child("—".to_string()),
            "gpu" => div().child(format!("{:.1}%", p.gpu.min(100.0))),
            "handles" => div().text_color(muted).child(p.handles.to_string()),
            "threads" => div().text_color(muted).child(if p.threads == 0 {
                "-".to_string()
            } else {
                p.threads.to_string()
            }),
            "path" => div()
                .text_size(zp(12.))
                .text_color(muted)
                .overflow_hidden()
                .text_ellipsis()
                .child(p.cmd.clone()),
            _ => div(),
        };

        let Some(target) = self.menu_target(row_ix) else {
            return cell.into_any_element();
        };
        let app = self.app.clone();
        let resources: Vec<(&'static str, &'static str, bool)> = RESOURCES
            .iter()
            .map(|(key, label)| (*key, *label, self.resource_visible(key)))
            .collect();
        // Windows selects the row under the cursor before the menu opens, so
        // the card under the table describes what the menu acts on. The
        // listener sits on the cell because the context menu stops the press
        // once it has opened.
        let select_app = self.app.clone();
        div()
            .id(SharedString::from(format!("detail-cell-{row_ix}-{col_ix}")))
            .size_full()
            .on_mouse_down(MouseButton::Right, move |_, _, cx: &mut App| {
                if let Some(app) = select_app.as_ref().and_then(|weak| weak.upgrade()) {
                    app.update(cx, |this, cx| this.select_detail_row(row_ix, cx));
                }
            })
            .context_menu(move |menu, window, cx| {
                detail_row_menu(menu, target.clone(), app.clone(), resources.clone(), window, cx)
            })
            .child(cell)
            .into_any_element()
    }
}

/// Build the Details-tab row menu, mirroring Windows 11 Task Manager: end task,
/// end process tree, the resource-value columns, efficiency mode, always on
/// top, a dump file, the service jump and the shell actions.
fn detail_row_menu(
    menu: PopupMenu,
    target: MenuTarget,
    app: Option<WeakEntity<TaskManager>>,
    resources: Vec<(&'static str, &'static str, bool)>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let item = |key: &'static str, action: RowAction| {
        let target = target.clone();
        let app = app.clone();
        menu_item(key, &app, move |this, cx| {
            this.detail_menu_action(action, target.clone(), cx)
        })
    };

    let mut menu = menu;
    menu = menu.item(item("End task", RowAction::EndTask).danger());
    menu = menu.item(item("End process tree", RowAction::EndProcessTree).danger());
    menu = menu.separator();

    // Which resource columns the table shows. The submenu is rebuilt on every
    // open, so it reflects a toggle made from the previous menu.
    let submenu_target = target.clone();
    let submenu_app = app.clone();
    menu = menu.submenu(i18n::tr("Resource values"), window, cx, move |menu, _, _| {
        let mut menu = menu;
        for (key, label, visible) in resources.iter().copied() {
            let target = submenu_target.clone();
            let app = submenu_app.clone();
            menu = menu.item(
                menu_item(label, &app, move |this, cx| {
                    this.detail_menu_action(RowAction::ToggleResource(key), target.clone(), cx)
                })
                .checked(visible),
            );
        }
        menu
    });

    menu = menu.item(
        item("Efficiency mode", RowAction::Efficiency(!target.efficiency))
            .checked(target.efficiency),
    );
    if target.has_window {
        // Read live: another Task Manager window may have changed it since the
        // row was rendered.
        let on_top = crate::win::main_window(target.pid).is_some()
            && crate::win::window_is_topmost(target.pid);
        menu = menu.item(item("Always on top", RowAction::Topmost(!on_top)).checked(on_top));
    } else {
        menu = menu.item(PopupMenuItem::new(i18n::tr("Always on top")).disabled(true));
    }
    menu = menu.item(item("Create dump file", RowAction::CreateDump));
    menu = menu.separator();
    if target.has_service {
        menu = menu.item(item("Go to services", RowAction::GoToServices));
    }
    menu = menu.item(item("Open file location", RowAction::OpenLocation));
    menu = menu.item(item("Search online", RowAction::SearchOnline));
    menu = menu.separator();
    menu = menu.item(item("Copy", RowAction::CopyRow));
    menu = menu.item(item("Properties", RowAction::Properties));
    menu
}

impl DetailTable {
    fn icon_for(&self, p: &ProcRow, cx: &App) -> AnyElement {
        if !p.exe.is_empty() {
            if let Some(icon) = self.icons.get(&p.exe.to_lowercase()) {
                return img(ImageSource::Render(icon.clone()))
                    .w(zp(18.))
                    .h(zp(18.))
                    .flex_shrink_0()
                    .into_any_element();
            }
        }
        let theme = cx.theme();
        Icon::new(IconName::File)
            .size(zp(14.))
            .text_color(theme.muted_foreground)
            .into_any_element()
    }
}

impl TaskManager {
    pub(crate) fn render_details(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let table = self.detail_table.clone();
        let selected = {
            let table = self.detail_table.read(cx);
            table
                .selected_row()
                .and_then(|ix| table.delegate().selected(ix).cloned())
        };
        let has_selection = selected.is_some();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                page_heading(i18n::tr("Details"))
                    .child(page_subtitle(
                        &theme,
                        i18n::tr_args(
                            "{} processes",
                            &[&self.detail_table.read(cx).delegate().rows.len().to_string()],
                        ),
                    ))
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("details-open-location")
                                    .label(i18n::tr("Open file location"))
                                    .disabled(!has_selection)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(p) = this.selected_detail_proc(cx) {
                                            let _ = crate::win::open_file_location(&p.exe);
                                        }
                                    })),
                            )
                            .child(
                                Button::new("details-end-task")
                                    .danger()
                                    .label(i18n::tr("End task"))
                                    .disabled(!has_selection)
                                    .on_click(cx.listener(|this, _, _, cx| this.end_detail_task(cx))),
                            ),
                    ),
            )
            .child(
                div().flex_1().min_w_0().min_h_0().child(
                    gpui_kit::component::table::DataTable::new(&table)
                        .with_size(zp(34.))
                        .stripe(true),
                ),
            )
            .when_some(selected, |this, p| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .px_3()
                        .pb_3()
                        .child(self.detail_card(&p, &theme)),
                )
            })
    }

    fn detail_card(&self, p: &ProcRow, theme: &gpui_kit::component::Theme) -> impl IntoElement {
        crate::pages::card::proc_card(theme, p, false)
    }

    pub(crate) fn selected_detail_proc(&self, cx: &Context<Self>) -> Option<ProcRow> {
        let table = self.detail_table.read(cx);
        let ix = table.selected_row()?;
        table.delegate().selected(ix).cloned()
    }

    /// Select a Details row from its context menu, so the card under the table
    /// and the toolbar describe what the menu acts on.
    pub(crate) fn select_detail_row(&mut self, row_ix: usize, cx: &mut Context<Self>) {
        self.detail_table
            .update(cx, |table, cx| table.set_selected_row(row_ix, cx));
        cx.notify();
    }

    /// Run one item of a Details row's context menu. The entries shared with
    /// the Processes page are dispatched there; the Details-only ones (end the
    /// process tree, the resource-value columns, copy the row) are handled here.
    pub(crate) fn detail_menu_action(
        &mut self,
        action: RowAction,
        target: MenuTarget,
        cx: &mut Context<Self>,
    ) {
        match action {
            RowAction::EndProcessTree => self.confirm_end_process_tree(&target, cx),
            RowAction::CopyRow => {
                if let Some(text) = self
                    .detail_table
                    .read(cx)
                    .delegate()
                    .row_text(target.row_ix)
                {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                }
            }
            RowAction::ToggleResource(key) => {
                let visible = self
                    .detail_table
                    .read(cx)
                    .delegate()
                    .resource_visible(key);
                self.detail_table.update(cx, |table, cx| {
                    table.delegate_mut().set_resource_visible(key, !visible);
                    // The table caches its column groups; rebuild them so the
                    // header and the body drop or regain the column together.
                    table.refresh(cx);
                    cx.notify();
                });
                cx.notify();
            }
            other => self.proc_menu_action(other, target, cx),
        }
    }

    pub(crate) fn end_detail_task(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.selected_detail_proc(cx) else {
            return;
        };
        if p.pid == std::process::id() {
            self.toast(i18n::tr("Cannot end the Task Manager itself"), true, cx);
            return;
        }
        match crate::win::terminate_process(p.pid) {
            Ok(()) => self.toast(i18n::tr_args("Ended {}", &[&p.name]), false, cx),
            Err(e) => self.toast(e, true, cx),
        }
        self.refresh_now(cx);
    }

    /// Ask before ending a whole process tree, the way Task Manager does: one
    /// menu click can otherwise end every process an app started.
    pub(crate) fn confirm_end_process_tree(&mut self, target: &MenuTarget, cx: &mut Context<Self>) {
        if target.pid == 0 {
            return;
        }
        if target.pid == std::process::id() {
            self.toast(i18n::tr("Cannot end the Task Manager itself"), true, cx);
            return;
        }
        self.confirm = Some(crate::app::ConfirmDialog {
            message: i18n::tr_args(
                "Do you want to end the process tree of {}?",
                &[&target.label],
            ),
            accept: "End process tree",
            action: crate::app::ConfirmAction::EndProcessTree { pid: target.pid },
        });
        cx.notify();
    }

    /// End a process and every process it started. The confirmation dialog
    /// calls this once the user accepts.
    pub(crate) fn end_process_tree(&mut self, pid: u32, cx: &mut Context<Self>) {
        if pid == 0 {
            return;
        }
        if pid == std::process::id() {
            self.toast(i18n::tr("Cannot end the Task Manager itself"), true, cx);
            return;
        }
        match crate::win::terminate_process_tree(pid) {
            Ok(count) => self.toast(
                i18n::tr_args("Ended {} process(es)", &[&count.to_string()]),
                false,
                cx,
            ),
            Err(error) => self.toast(error, true, cx),
        }
        self.refresh_now(cx);
    }

    pub(crate) fn sync_detail_rows(&mut self, cx: &mut Context<Self>) {
        let procs = self.snap.procs.clone();
        let query = self.search_query.clone();
        let icons = self.icons.clone();
        let service_pids: HashSet<u32> = self
            .services
            .iter()
            .filter(|s| s.pid != 0)
            .map(|s| s.pid)
            .collect();
        self.detail_table.update(cx, |t, cx| {
            let d = t.delegate_mut();
            d.icons = icons;
            d.service_pids = service_pids;
            d.rebuild(&procs, &query);
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::DetailTable;
    use crate::sampler::ProcRow;

    fn row() -> ProcRow {
        ProcRow {
            pid: 42,
            name: "app.exe".to_string(),
            exe: "C:/apps/app.exe".to_string(),
            user: "rs".to_string(),
            status: "Running".to_string(),
            cmd: "app.exe --flag".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn hiding_and_restoring_a_resource_column_keeps_the_order() {
        let mut table = DetailTable::new();
        let before = table.column_order();
        table.set_resource_visible("mem", false);
        let without = table.column_order();
        assert_eq!(without.len(), before.len() - 1);
        assert!(!without.contains(&"mem".to_string()));
        assert!(!table.resource_visible("mem"));

        table.set_resource_visible("mem", true);
        assert_eq!(table.column_order(), before);
        assert!(table.resource_visible("mem"));
    }

    #[test]
    fn a_restored_column_keeps_its_width() {
        let mut table = DetailTable::new();
        table.set_resource_visible("gpu", false);
        table.set_resource_visible("gpu", true);
        let gpu = table
            .columns
            .iter()
            .find(|column| column.key.as_ref() == "gpu")
            .expect("gpu column is back");
        assert_eq!(f32::from(gpu.width), 55.);
    }

    #[test]
    fn the_menu_target_and_copy_text_describe_the_row() {
        let mut table = DetailTable::new();
        table.rebuild(&[row()], "");
        let target = table.menu_target(0).expect("one process row");
        assert_eq!(target.pid, 42);
        assert_eq!(target.label, "app.exe");
        assert_eq!(target.pids, vec![42]);
        assert!(!target.expandable);

        let text = table.row_text(0).expect("copyable row");
        let cells: Vec<&str> = text.split('\t').collect();
        assert_eq!(cells.len(), table.columns.len());
        assert_eq!(cells[0], "app.exe");
        assert_eq!(cells[1], "42");
    }

    #[test]
    fn a_hidden_column_is_left_out_of_the_copied_row() {
        let mut table = DetailTable::new();
        table.rebuild(&[row()], "");
        let full = table.row_text(0).unwrap().split('\t').count();
        table.set_resource_visible("net", false);
        assert_eq!(table.row_text(0).unwrap().split('\t').count(), full - 1);
    }
}
