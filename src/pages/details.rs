//! Details page: a wide, sortable table of every process plus a detail card for
//! the selected row.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Disableable as _,
    ActiveTheme as _, Icon,  Sizable as _,
    button::{Button, ButtonVariants as _},
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::ImageSource;
use std::collections::HashMap;
use std::sync::Arc;

use crate::app::TaskManager;
use crate::ui::{page_heading, page_subtitle};
use crate::i18n::{self, Language};
use crate::sampler::ProcRow;
use crate::z::zp;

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
}

/// Column labels in column order, as English source keys.
const COLUMN_LABELS: [&str; 12] = [
    "Name",
    "PID",
    "Status",
    "User name",
    "CPU",
    "Memory",
    "Disk",
    "Network",
    "GPU",
    "Threads",
    "Handles",
    "Command line",
];

impl DetailTable {
    pub fn new() -> Self {
        let columns = vec![
            Column::new("name", i18n::tr("Name")).width(zp(190.)).min_width(zp(150.)).sortable(),
            Column::new("pid", i18n::tr("PID"))
                .width(zp(60.))
                .text_right()
                .sortable(),
            Column::new("status", i18n::tr("Status"))
                .width(zp(85.))
                .sortable(),
            Column::new("user", i18n::tr("User name"))
                .width(zp(100.))
                .sortable(),
            Column::new("cpu", i18n::tr("CPU"))
                .width(zp(60.))
                .text_right()
                .sortable(),
            Column::new("mem", i18n::tr("Memory"))
                .width(zp(105.))
                .text_right()
                .sortable(),
            Column::new("disk", i18n::tr("Disk"))
                .width(zp(85.))
                .text_right()
                .sortable(),
            Column::new("net", i18n::tr("Network"))
                .width(zp(60.))
                .text_right(),
            Column::new("gpu", i18n::tr("GPU"))
                .width(zp(55.))
                .text_right()
                .sortable(),
            Column::new("threads", i18n::tr("Threads"))
                .width(zp(60.))
                .text_right()
                .sortable(),
            Column::new("handles", i18n::tr("Handles"))
                .width(zp(60.))
                .text_right()
                .sortable(),
            Column::new("path", i18n::tr("Command line"))
                .width(zp(230.))
                .min_width(zp(140.)),
        ];
        Self {
            rows: Vec::new(),
            columns,
            sort_key: None,
            sort_desc: true,
            query: String::new(),
            app: None,
            labels_language: Some(i18n::language()),
            icons: HashMap::new(),
        }
    }

    /// Rebuild the column labels when the interface language changed.
    pub fn localize(&mut self, language: Language) {
        if self.labels_language == Some(language) {
            return;
        }
        self.labels_language = Some(language);
        for (column, key) in self.columns.iter_mut().zip(COLUMN_LABELS) {
            column.name = i18n::tr(key).into();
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
        cell.into_any_element()
    }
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

    pub(crate) fn sync_detail_rows(&mut self, cx: &mut Context<Self>) {
        let procs = self.snap.procs.clone();
        let query = self.search_query.clone();
        let icons = self.icons.clone();
        self.detail_table.update(cx, |t, cx| {
            let d = t.delegate_mut();
            d.icons = icons;
            d.rebuild(&procs, &query);
            cx.notify();
        });
    }
}
