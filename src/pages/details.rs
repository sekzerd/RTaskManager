//! Details page: a wide, sortable table of every process plus a detail card for
//! the selected row.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, StyledExt as _, Disableable as _,
    ActiveTheme as _, Icon,  Sizable as _,
    button::{Button, ButtonVariants as _},
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder as _;

use crate::app::TaskManager;
use crate::sampler::ProcRow;

pub struct DetailTable {
    pub rows: Vec<ProcRow>,
    pub columns: Vec<Column>,
    pub sort_col: Option<usize>,
    pub sort_desc: bool,
    pub query: String,
}

impl DetailTable {
    pub fn new() -> Self {
        let columns = vec![
            Column::new("name", "名称").width(px(230.)).sortable(),
            Column::new("pid", "PID").width(px(70.)).text_right().sortable(),
            Column::new("status", "状态").width(px(90.)).sortable(),
            Column::new("user", "用户名").width(px(150.)).sortable(),
            Column::new("cpu", "CPU").width(px(70.)).text_right().sortable(),
            Column::new("mem", "内存").width(px(95.)).text_right().sortable(),
            Column::new("disk", "磁盘").width(px(95.)).text_right().sortable(),
            Column::new("threads", "线程数").width(px(70.)).text_right().sortable(),
            Column::new("path", "命令行").width(px(420.)).min_width(px(200.)),
        ];
        Self {
            rows: Vec::new(),
            columns,
            sort_col: None,
            sort_desc: true,
            query: String::new(),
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
        let Some(ix) = self.sort_col else {
            return;
        };
        let desc = self.sort_desc;
        let key = self.columns.get(ix).map(|c| c.key.to_string()).unwrap_or_default();
        self.rows.sort_by(|a, b| {
            let ord = match key.as_str() {
                "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                "pid" => a.pid.cmp(&b.pid),
                "status" => a.status.cmp(&b.status),
                "user" => a.user.cmp(&b.user),
                "cpu" => a.cpu.total_cmp(&b.cpu),
                "mem" => a.mem.cmp(&b.mem),
                "disk" => a.disk_total().cmp(&b.disk_total()),
                "threads" => a.threads.cmp(&b.threads),
                _ => std::cmp::Ordering::Equal,
            };
            if desc { ord.reverse() } else { ord }
        });
    }

    pub fn selected(&self, ix: usize) -> Option<&ProcRow> {
        self.rows.get(ix)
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
        _: &mut Context<TableState<Self>>,
    ) {
        self.sort_col = Some(col_ix);
        self.sort_desc = matches!(sort, ColumnSort::Descending);
        self.sort_rows();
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
            "name" => h_flex().gap_2().items_center().child(
                Icon::new(if p.exe.is_empty() {
                    IconName::File
                } else {
                    IconName::Frame
                })
                .size(px(14.))
                .text_color(muted),
            ).child(div().child(p.name.clone())),
            "pid" => div().text_color(muted).child(p.pid.to_string()),
            "status" => div().text_color(muted).child(p.status.clone()),
            "user" => div().text_size(px(12.)).text_color(muted).child(p.user.clone()),
            "cpu" => div().child(crate::format::percent(p.cpu)),
            "mem" => div().child(crate::format::bytes(p.mem)),
            "disk" => div().text_color(muted).child(crate::format::bytes(p.disk_total())),
            "threads" => div().text_color(muted).child(if p.threads == 0 {
                "-".to_string()
            } else {
                p.threads.to_string()
            }),
            "path" => div()
                .text_size(px(12.))
                .text_color(muted)
                .overflow_hidden()
                .text_ellipsis()
                .child(p.exe.clone()),
            _ => div(),
        };
        cell.into_any_element()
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
            .gap_3()
            .child(
                h_flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_size(px(22.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child("详细信息"))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme.muted_foreground)
                            .child(format!("{} 个进程", self.detail_table.read(cx).delegate().rows.len())),
                    )
                    .child(div().flex_1())
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("details-open-location")
                                    .label("打开文件位置")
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
                                    .label("结束任务")
                                    .disabled(!has_selection)
                                    .on_click(cx.listener(|this, _, _, cx| this.end_detail_task(cx))),
                            ),
                    ),
            )
            .child(
                div().flex_1().min_h_0().child(
                    gpui_kit::component::table::DataTable::new(&table)
                        .with_size(px(34.))
                        .stripe(true),
                ),
            )
            .when_some(selected, |this, p| {
                this.child(self.detail_card(&p, &theme))
            })
    }

    fn detail_card(&self, p: &ProcRow, theme: &gpui_kit::component::Theme) -> impl IntoElement {
        let muted = theme.muted_foreground;
        let field = move |label: &str, value: String| {
            v_flex()
                .gap_1()
                .flex_basis(px(0.))
                .flex_1()
                .min_w(px(120.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(muted)
                        .child(label.to_string()),
                )
                .child(div().text_size(px(13.)).overflow_hidden().text_ellipsis().child(value))
        };

        v_flex()
            .gap_3()
            .p_4()
            .rounded(px(10.))
            .bg(theme.muted)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(p.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(muted)
                            .child(format!("PID {}", p.pid)),
                    ),
            )
            .child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .flex_wrap()
                    .child(field("命令行", p.cmd.clone()))
                    .child(field("启动时间", crate::format::start_time(p.start_time)))
                    .child(field("已运行", crate::format::duration(p.run_secs))),
            )
            .child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .flex_wrap()
                    .child(field("虚拟内存", crate::format::bytes(p.virt)))
                    .child(field("线程数", p.threads.to_string()))
                    .child(field(
                        "父进程 PID",
                        p.parent.map(|x| x.to_string()).unwrap_or_else(|| "-".into()),
                    )),
            )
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
            self.toast("不能结束任务管理器本身".to_string(), true, cx);
            return;
        }
        match crate::win::terminate_process(p.pid) {
            Ok(()) => self.toast(format!("已结束 {}", p.name), false, cx),
            Err(e) => self.toast(e, true, cx),
        }
        self.refresh_now(cx);
    }

    pub(crate) fn sync_detail_rows(&mut self, cx: &mut Context<Self>) {
        let procs = self.snap.procs.clone();
        let query = self.search_query.clone();
        self.detail_table.update(cx, |t, cx| {
            t.delegate_mut().rebuild(&procs, &query);
            cx.notify();
        });
    }
}
