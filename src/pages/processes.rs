//! Processes page — rebuilt to mirror KTaskManager / Windows 11 Task Manager:
//! a two-section table (apps / background processes) with two-line metric
//! headers, heat tinted memory cells and expandable application groups.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    table::{Column, ColumnSort, TableDelegate, TableState},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_kit::{ImageSource, RenderImage};

use crate::app::{Page, TaskManager};
use crate::ui::page_heading;
use crate::format;
use crate::i18n::{self, Language};
use crate::sampler::{ProcRow, Snapshot};

pub enum RowKind {
    /// "Apps (7)" / "Background processes (36)" band; `title` is the English
    /// source text, translated at render time.
    Section {
        title: &'static str,
        expanded: bool,
    },
    /// Several processes of one executable shown as a single row.
    Group {
        key: String,
        name: String,
        procs: Vec<ProcRow>,
        expanded: bool,
    },
    Proc {
        row: ProcRow,
        child: bool,
    },
}

#[derive(Clone, Default)]
pub struct Totals {
    pub cpu: f32,
    pub mem: f32,
    pub disk: f32,
    pub gpu: f32,
    pub net: f32,
    pub power: String,
}

pub struct ProcTable {
    pub rows: Vec<RowKind>,
    pub columns: Vec<Column>,
    pub totals: Totals,
    pub sort_col: Option<usize>,
    pub sort_desc: bool,
    pub expanded: HashSet<String>,
    pub collapsed: HashSet<String>,
    pub query: String,
    pub icons: HashMap<String, Arc<RenderImage>>,
    /// PIDs that host at least one Windows service, refreshed with the
    /// snapshot, so a row's menu knows whether "Go to services" applies.
    pub service_pids: HashSet<u32>,
    /// Language the column labels were last built for.
    pub labels_language: Option<Language>,
    /// The owning app, so the row context menu can act on it. Set right after
    /// the table is created; `None` in unit tests and previews.
    pub app: Option<WeakEntity<TaskManager>>,
}

/// What a row's context menu acts on, snapshotted at render time so the menu
/// keeps working even after the table rebuilds underneath it.
#[derive(Clone)]
pub struct MenuTarget {
    pub row_ix: usize,
    pub label: String,
    pub exe: String,
    pub pid: u32,
    pub pids: Vec<u32>,
    pub efficiency: bool,
    /// The row owns a visible top-level window, so "Always on top" applies.
    pub has_window: bool,
    /// One of the row's processes hosts a service, so "Go to services" applies.
    pub has_service: bool,
    pub expandable: bool,
    pub expanded: bool,
}

/// A context-menu command, dispatched on the owning `TaskManager`.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum RowAction {
    ToggleExpand,
    EndTask,
    Efficiency(bool),
    Topmost(bool),
    CreateDump,
    GoToDetails,
    GoToServices,
    OpenLocation,
    SearchOnline,
    CopyName,
    Properties,
}

/// Column labels in column order, as English source keys.
const COLUMN_LABELS: [&str; 8] = [
    "Name",
    "Status",
    "CPU",
    "Memory",
    "Disk",
    "Network",
    "GPU",
    "Power usage",
];

impl ProcTable {
    pub fn new() -> Self {
        let columns = vec![
            Column::new("name", i18n::tr("Name"))
                .width(zp(260.))
                .min_width(zp(160.))
                .sortable(),
            Column::new("status", i18n::tr("Status")).width(zp(108.)).sortable(),
            Column::new("cpu", i18n::tr("CPU"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges { top: zp(0.), bottom: zp(0.), left: zp(0.), right: zp(6.) })
                .text_right()
                .sortable(),
            Column::new("gpu", i18n::tr("GPU"))
                .width(zp(72.))
                .paddings(gpui_kit::Edges { top: zp(0.), bottom: zp(0.), left: zp(0.), right: zp(6.) })
                .text_right()
                .sortable(),
            Column::new("mem", i18n::tr("Memory"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges { top: zp(0.), bottom: zp(0.), left: zp(0.), right: zp(6.) })
                .text_right()
                .sortable(),
            Column::new("disk", i18n::tr("Disk"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges { top: zp(0.), bottom: zp(0.), left: zp(0.), right: zp(6.) })
                .text_right()
                .sortable(),
            Column::new("net", i18n::tr("Network"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges { top: zp(0.), bottom: zp(0.), left: zp(0.), right: zp(6.) })
                .text_right(),
            Column::new("power", i18n::tr("Power usage"))
                .width(zp(100.))
                .text_right()
                .sortable(),
        ];
        Self {
            rows: Vec::new(),
            columns,
            totals: Totals::default(),
            sort_col: None,
            sort_desc: false,
            expanded: HashSet::new(),
            collapsed: HashSet::new(),
            query: String::new(),
            icons: HashMap::new(),
            service_pids: HashSet::new(),
            labels_language: Some(i18n::language()),
            app: None,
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

    /// Rebuild rows from a snapshot, keeping expansion state across refreshes.
    pub fn rebuild(&mut self, snap: &Snapshot, query: &str) {
        self.query = query.to_string();
        let q = query.trim().to_lowercase();
        self.totals = Totals {
            cpu: snap.cpu_total,
            mem: snap.mem_percent(),
            disk: snap.disk_active,
            gpu: snap.gpu_util,
            net: ((snap.net_rx_rate() + snap.net_tx_rate()) as f32 * 8.0 / 1_000_000_000.0
                * 100.0)
                .clamp(0.0, 100.0),
            power: power_label(snap.cpu_total).to_string(),
        };

        let matches = |p: &ProcRow| {
            q.is_empty()
                || p.name.to_lowercase().contains(&q)
                || p.pid.to_string().contains(&q)
                || p.user.to_lowercase().contains(&q)
                || p.exe.to_lowercase().contains(&q)
        };

        let mut apps: Vec<ProcRow> = Vec::new();
        let mut background: Vec<ProcRow> = Vec::new();
        for p in snap.procs.iter().filter(|p| matches(p)) {
            if p.has_window {
                apps.push(p.clone());
            } else {
                background.push(p.clone());
            }
        }

        // Processes owned by an application (same executable) belong to its
        // group, even when they have no window of their own.
        if !apps.is_empty() {
            let app_keys: Vec<String> = apps.iter().map(|p| p.app_key()).collect();
            let mut moved: Vec<(String, ProcRow)> = Vec::new();
            background.retain(|p| {
                if app_keys.contains(&p.app_key()) {
                    moved.push((p.app_key(), p.clone()));
                    false
                } else {
                    true
                }
            });
            for (key, row) in moved {
                if let Some(p) = apps.iter_mut().find(|p| p.app_key() == key) {
                    let _ = p;
                }
                apps.push(row);
            }
        }

        let mut rows = Vec::new();
        self.push_section(&mut rows, "Apps", apps);
        self.push_section(&mut rows, "Background processes", background);
        self.rows = rows;
    }

    fn push_section(&self, rows: &mut Vec<RowKind>, title: &'static str, procs: Vec<ProcRow>) {
        if procs.is_empty() {
            return;
        }
        let section_key = format!("section:{title}");
        let expanded = !self.collapsed.contains(&section_key);

        // Group by executable path; single-process groups render as one row.
        let mut groups: Vec<(String, String, Vec<ProcRow>)> = Vec::new();
        let mut index: HashMap<String, usize> = HashMap::new();
        for p in procs {
            let key = p.app_key();
            match index.get(&key) {
                Some(&i) => groups[i].2.push(p),
                None => {
                    index.insert(key.clone(), groups.len());
                    groups.push((key, display_name(&p), vec![p]));
                }
            }
        }

        rows.push(RowKind::Section { title, expanded });
        if !expanded {
            return;
        }

        for (key, name, mut members) in groups {
            members.sort_by(|a, b| b.mem.cmp(&a.mem));
            let count = members.len();
            if count == 1 {
                let row = members.pop().unwrap();
                rows.push(RowKind::Proc { row, child: false });
            } else {
                let group_key = format!("group:{key}");
                let is_open = self.expanded.contains(&group_key)
                    && !self.collapsed.contains(&group_key);
                rows.push(RowKind::Group {
                    key: group_key.clone(),
                    name,
                    procs: members.clone(),
                    expanded: is_open,
                });
                if is_open {
                    for row in members {
                        rows.push(RowKind::Proc { row, child: true });
                    }
                }
            }
        }
    }

    pub fn pid_at(&self, row: usize) -> Option<u32> {
        match self.rows.get(row)? {
            RowKind::Proc { row, .. } => Some(row.pid),
            RowKind::Group { procs, .. } => procs.first().map(|p| p.pid),
            RowKind::Section { .. } => None,
        }
    }

    pub fn pids_at(&self, row: usize) -> Vec<u32> {
        match self.rows.get(row) {
            Some(RowKind::Group { procs, .. }) => procs.iter().map(|p| p.pid).collect(),
            Some(RowKind::Proc { row, .. }) => vec![row.pid],
            _ => Vec::new(),
        }
    }

    pub fn row_at(&self, row: usize) -> Option<&ProcRow> {
        match self.rows.get(row)? {
            RowKind::Proc { row, .. } => Some(row),
            RowKind::Group { procs, .. } => procs.first(),
            RowKind::Section { .. } => None,
        }
    }

    /// The process of a plain process row; group and section rows return `None`
    /// so the detail card is only shown for a single process.
    pub fn proc_row_at(&self, row: usize) -> Option<&ProcRow> {
        match self.rows.get(row)? {
            RowKind::Proc { row, .. } => Some(row),
            _ => None,
        }
    }

    /// Toggle a section or group row; returns true when the row was toggled.
    pub fn toggle_row(&mut self, row: usize) -> bool {
        let target = match self.rows.get(row) {
            Some(RowKind::Section { title, expanded, .. }) => {
                Some((format!("section:{title}"), *expanded))
            }
            Some(RowKind::Group { key, expanded, .. }) => Some((key.clone(), *expanded)),
            _ => None,
        };
        let Some((key, expanded)) = target else {
            return false;
        };
        if expanded {
            self.collapsed.insert(key.clone());
            self.expanded.remove(&key);
        } else {
            self.collapsed.remove(&key);
            if key.starts_with("group:") {
                self.expanded.insert(key);
            }
        }
        if let Some(row) = self.rows.get_mut(row) {
            match row {
                RowKind::Section { expanded: e, .. } => *e = !expanded,
                RowKind::Group { expanded: e, .. } => *e = !expanded,
                _ => {}
            }
        }
        true
    }

    /// Snapshot the row a context menu was opened on, so the menu keeps
    /// pointing at the same process even if the table rebuilds underneath it.
    pub fn menu_target(&self, row_ix: usize) -> Option<MenuTarget> {
        match self.rows.get(row_ix)? {
            RowKind::Section {
                title, expanded, ..
            } => Some(MenuTarget {
                row_ix,
                label: i18n::tr(title).to_string(),
                exe: String::new(),
                pid: 0,
                pids: Vec::new(),
                efficiency: false,
                has_window: false,
                has_service: false,
                expandable: true,
                expanded: *expanded,
            }),
            RowKind::Group {
                name,
                procs,
                expanded,
                ..
            } => Some(MenuTarget {
                row_ix,
                label: name.clone(),
                exe: procs.first().map(|p| p.exe.clone()).unwrap_or_default(),
                pid: procs.first().map(|p| p.pid).unwrap_or(0),
                pids: procs.iter().map(|p| p.pid).collect(),
                efficiency: procs.iter().any(|p| p.efficiency),
                has_window: procs.iter().any(|p| p.has_window),
                has_service: procs.iter().any(|p| self.service_pids.contains(&p.pid)),
                expandable: procs.len() > 1,
                expanded: *expanded,
            }),
            RowKind::Proc { row, .. } => Some(MenuTarget {
                row_ix,
                label: display_name(row),
                exe: row.exe.clone(),
                pid: row.pid,
                pids: vec![row.pid],
                efficiency: row.efficiency,
                has_window: row.has_window,
                has_service: self.service_pids.contains(&row.pid),
                expandable: false,
                expanded: false,
            }),
        }
    }

    fn max_cpu(&self) -> f32 {
        self.rows
            .iter()
            .map(|r| match r {
                // Heat is relative to the busiest single process; including a
                // group's sum would flatten every real row to the base tint.
                RowKind::Proc { row, .. } => row.cpu,
                _ => 0.0,
            })
            .fold(0.0, f32::max)
            .max(0.001)
    }

    fn max_gpu(&self) -> f32 {
        self.rows
            .iter()
            .map(|r| match r {
                // Heat is relative to the busiest single process; including a
                // group's sum would flatten every real row to the base tint.
                RowKind::Proc { row, .. } => row.gpu,
                _ => 0.0,
            })
            .fold(0.0, f32::max)
            .max(0.001)
    }

    fn max_mem(&self) -> u64 {
        self.rows
            .iter()
            .map(|r| match r {
                RowKind::Proc { row, .. } => row.mem,
                _ => 0,
            })
            .max()
            .unwrap_or(1)
            .max(1)
    }

    fn max_disk(&self) -> u64 {
        self.rows
            .iter()
            .map(|r| match r {
                RowKind::Proc { row, .. } => row.disk_total(),
                _ => 0,
            })
            .max()
            .unwrap_or(1)
            .max(1)
    }
}

fn display_name(p: &ProcRow) -> String {
    crate::sampler::strip_exe_suffix(&p.name)
}

/// Power-usage bucket as an English source key; translated where it is shown.
fn power_label(cpu: f32) -> &'static str {
    if cpu < 1.0 {
        "Very low"
    } else if cpu < 5.0 {
        "Low"
    } else if cpu < 20.0 {
        "Medium"
    } else if cpu < 45.0 {
        "High"
    } else {
        "Very high"
    }
}

impl ProcTable {
    fn icon_for(&self, exe: &str, name: &str, cx: &App) -> AnyElement {
        if !exe.is_empty() {
            if let Some(icon) = self.icons.get(&exe.to_lowercase()) {
                return img(ImageSource::Render(icon.clone()))
                    .w(zp(20.))
                    .h(zp(20.))
                    .flex_shrink_0()
                    .into_any_element();
            }
        }
        app_tile(name, cx).into_any_element()
    }
}

fn app_tile(name: &str, cx: &App) -> impl IntoElement {
    let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    let palette = [
        cx.theme().blue,
        cx.theme().green,
        cx.theme().yellow,
        cx.theme().red,
        cx.theme().magenta,
        cx.theme().cyan,
    ];
    let idx = name.bytes().fold(0usize, |a, b| a.wrapping_add(b as usize)) % palette.len();
    div()
        .size(zp(20.))
        .flex_shrink_0()
        .rounded(zp(4.))
        .bg(palette[idx].opacity(0.16))
        .flex()
        .items_center()
        .justify_center()
        .text_size(zp(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(palette[idx])
        .child(letter)
}

/// Task Manager paints every CPU/GPU/memory/disk cell with a pale blue wash
/// and deepens it in proportion to the value (the column's visible maximum),
/// so an idle machine still shows the light base tint.
fn heat_tint(t: f32, dark: bool) -> Hsla {
    // Interpolate in RGB: the light ramp goes #D6F1FF -> #79CFFF. The dark ramp
    // starts at a muted navy and ends at a saturated blue so the white row text
    // keeps its contrast instead of sitting on near-white cells.
    let t = t.clamp(0.0, 1.0);
    let (r0, g0, b0, r1, g1, b1) = if dark {
        (30.0, 58.0, 78.0, 40.0, 125.0, 190.0)
    } else {
        (214.0, 241.0, 255.0, 121.0, 207.0, 255.0)
    };
    let lerp = |a: f32, b: f32| (a + (b - a) * t) / 255.0;
    gpui_kit::Rgba {
        r: lerp(r0, r1),
        g: lerp(g0, g1),
        b: lerp(b0, b1),
        a: 1.0,
    }
    .into()
}

fn heat(value: u64, max: u64, dark: bool) -> Hsla {
    heat_tint(value as f32 / max.max(1) as f32, dark)
}

fn heat_f32(value: f32, max: f32, dark: bool) -> Hsla {
    heat_tint(value / max.max(0.001), dark)
}

impl TableDelegate for ProcTable {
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
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        // Task Manager's rows have no separator lines; section bands ("Apps" /
        // "Background processes") sit on a slightly recessed surface so the two
        // halves of the list read as groups.
        let section = matches!(self.rows.get(row_ix), Some(RowKind::Section { .. }));
        let mut row = div()
            .id(("proc-row", row_ix))
            .border_color(gpui_kit::transparent_white());
        if section {
            row = row
                .bg(cx.theme().background.opacity(0.8))
                .border_t_1()
                .border_color(cx.theme().border.opacity(0.55));
        }
        row
    }

    /// Task Manager's header band is the same white as the rows; the theme's
    /// default table head is a shade darker.
    fn th_bg(&self, _col_ix: usize, cx: &App) -> Option<Background> {
        Some(cx.theme().tokens.table.color.into())
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let key = self.columns[col_ix].key.clone();
        let muted = cx.theme().muted_foreground;
        let label = self.columns[col_ix].name.clone();
        let (value, right) = match key.as_ref() {
            "cpu" => (format!("{:.0}%", self.totals.cpu), true),
            "mem" => (format!("{:.0}%", self.totals.mem), true),
            "disk" => (format!("{:.0}%", self.totals.disk), true),
            "net" => (format!("{:.0}%", self.totals.net), true),
            "gpu" => (format!("{:.0}%", self.totals.gpu), true),
            "power" => (i18n::tr_owned(&self.totals.power), true),
            _ => (String::new(), false),
        };

        if right {
            v_flex()
                .h_full()
                .pr_4()
                .justify_center()
                .items_end()
                .gap_1()
                .child(
                    div()
                        .text_size(zp(13.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(value),
                )
                .child(div().text_size(zp(11.)).text_color(muted).child(label))
        } else {
            v_flex()
                .h_full()
                .pl_3()
                .justify_center()
                .gap_1()
                .child(div().text_size(zp(11.5)).text_color(muted).child(label))
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let dark = cx.theme().is_dark();
        let key = self.columns[col_ix].key.clone();
        let max_mem = self.max_mem();
        let max_disk = self.max_disk();
        let max_cpu = self.max_cpu();
        let max_gpu = self.max_gpu();
        let Some(row) = self.rows.get(row_ix) else {
            return div().into_any_element();
        };

        let cell: AnyElement = match row {
            RowKind::Section { title, expanded } => {
                if key.as_ref() != "name" {
                    return div().into_any_element();
                }
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        Icon::new(if *expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .size(zp(15.))
                        .text_color(muted),
                    )
                    .child(
                        div()
                            .text_size(zp(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::tr(*title).to_string()),
                    )
                    .into_any_element()
            }
            RowKind::Group {
                name,
                procs,
                expanded,
                ..
            } => {
                let cpu: f32 = procs.iter().map(|p| p.cpu).sum();
                let mem: u64 = procs.iter().map(|p| p.mem).sum();
                let disk: u64 = procs.iter().map(|p| p.disk_total()).sum();
                let efficiency = procs.iter().any(|p| p.efficiency);
                let gpu: f32 = procs.iter().map(|p| p.gpu).sum();
                match key.as_ref() {
                    "name" => h_flex()
                        .gap_2()
                        .items_center()
                        .child(
                            Icon::new(if *expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            })
                            .size(zp(15.))
                            .text_color(muted),
                        )
                        .child(self.icon_for(procs.first().map(|p| p.exe.as_str()).unwrap_or(""), name, cx))
                        .child(
                            div()
                                .text_size(zp(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{name} ({})", procs.len())),
                        )
                        .into_any_element(),
                    "status" => efficiency_cell(efficiency, muted).into_any_element(),
                    "cpu" => metric_cell(
                        format::percent(cpu),
                        cpu_color(cx, cpu),
                        Some(heat_f32(cpu, max_cpu, dark)),
                    )
                    .into_any_element(),
                    "mem" => metric_cell(
                        book::bytes_compact(mem),
                        cx.theme().foreground,
                        Some(heat(mem, max_mem, dark)),
                    )
                    .into_any_element(),
                    "disk" => metric_cell(
                        book::rate_or_zero(disk),
                        muted,
                        Some(heat(disk, max_disk, dark)),
                    )
                    .into_any_element(),
                    "net" => metric_cell("—".into(), muted, None).into_any_element(),
                    "gpu" => metric_cell(
                        format!("{:.1}%", gpu.min(100.0)),
                        muted,
                        Some(heat_f32(gpu, max_gpu, dark)),
                    )
                    .into_any_element(),
                    "power" => metric_cell(i18n::tr(power_label(cpu)).to_string(), muted, None)
                        .into_any_element(),
                    _ => div().into_any_element(),
                }
            }
            RowKind::Proc { row, child } => match key.as_ref() {
                "name" => h_flex()
                    .gap_2()
                    .items_center()
                    .when(*child, |this| this.pl_7())
                    .child(self.icon_for(&row.exe, &row.name, cx))
                    .child(
                        div()
                            .text_size(zp(12.5))
                            .child(if *child {
                                row.name.clone()
                            } else {
                                display_name(row)
                            }),
                    )
                    .into_any_element(),
                "status" => efficiency_cell(row.efficiency, muted).into_any_element(),
                "cpu" => metric_cell(
                    format::percent(row.cpu),
                    cpu_color(cx, row.cpu),
                    Some(heat_f32(row.cpu, max_cpu, dark)),
                )
                .into_any_element(),
                "mem" => metric_cell(
                    book::bytes_compact(row.mem),
                    cx.theme().foreground,
                    Some(heat(row.mem, max_mem, dark)),
                )
                .into_any_element(),
                "disk" => metric_cell(
                    book::rate_or_zero(row.disk_total()),
                    muted,
                    Some(heat(row.disk_total(), max_disk, dark)),
                )
                .into_any_element(),
                "net" => metric_cell("—".into(), muted, None).into_any_element(),
                "gpu" => metric_cell(
                    format!("{:.1}%", row.gpu.min(100.0)),
                    muted,
                    Some(heat_f32(row.gpu, max_gpu, dark)),
                )
                .into_any_element(),
                "power" => {
                    metric_cell(i18n::tr(power_label(row.cpu)).to_string(), muted, None)
                        .into_any_element()
                }
                _ => div().into_any_element(),
            },
        };

        let Some(target) = self.menu_target(row_ix) else {
            return cell;
        };
        let app = self.app.clone();
        // Windows selects the row under the cursor before the menu opens, so
        // the toolbar and the detail card describe what the menu acts on. The
        // listener sits on this cell rather than the table row because the
        // context menu stops the press once it has opened.
        let select_app = self.app.clone();
        div()
            .id(SharedString::from(format!("proc-cell-{row_ix}-{col_ix}")))
            .size_full()
            .on_mouse_down(MouseButton::Right, move |_, _, cx: &mut App| {
                if let Some(app) = select_app.as_ref().and_then(|weak| weak.upgrade()) {
                    app.update(cx, |this, cx| this.select_proc_row(row_ix, cx));
                }
            })
            .context_menu(move |menu, _, _| row_menu(menu, target.clone(), app.clone()))
            .child(cell)
            .into_any_element()
    }
}

/// Build the right-click menu for one process row, mirroring the Windows 11
/// Task Manager entries (expand/collapse, end task, efficiency mode, always on
/// top, dump file, and the shell actions).
fn row_menu(menu: PopupMenu, target: MenuTarget, app: Option<WeakEntity<TaskManager>>) -> PopupMenu {
    let item = |key: &'static str, action: RowAction| {
        let target = target.clone();
        let app = app.clone();
        PopupMenuItem::new(i18n::tr(key)).on_click(move |_, _, cx: &mut App| {
            if let Some(app) = app.as_ref().and_then(|weak| weak.upgrade()) {
                app.update(cx, |this, cx| this.proc_menu_action(action, target.clone(), cx));
            }
        })
    };

    let mut menu = menu;
    if target.expandable {
        menu = menu.item(item(
            if target.expanded { "Collapse" } else { "Expand" },
            RowAction::ToggleExpand,
        ));
        menu = menu.separator();
    }
    menu = menu.item(item("End task", RowAction::EndTask).danger());
    menu = menu.item(
        item("Efficiency mode", RowAction::Efficiency(!target.efficiency)).checked(target.efficiency),
    );
    if target.has_window {
        // Read live: another Task Manager window may have changed it since the
        // row was rendered.
        let on_top = crate::win::main_window(target.pid).is_some()
            && crate::win::window_is_topmost(target.pid);
        menu = menu.item(item("Always on top", RowAction::Topmost(!on_top)).checked(on_top));
    }
    menu = menu.item(item("Create dump file", RowAction::CreateDump));
    menu = menu.separator();
    menu = menu.item(item("Go to details", RowAction::GoToDetails));
    if target.has_service {
        menu = menu.item(item("Go to services", RowAction::GoToServices));
    }
    menu = menu.item(item("Open file location", RowAction::OpenLocation));
    menu = menu.item(item("Search online", RowAction::SearchOnline));
    menu = menu.separator();
    menu = menu.item(item("Copy", RowAction::CopyName));
    menu = menu.item(item("Properties", RowAction::Properties));
    menu
}

fn metric_cell(text: String, color: Hsla, bg: Option<Hsla>) -> impl IntoElement {
    let mut cell = h_flex()
        .h_full()
        .w_full()
        .pr_4()
        .justify_end()
        .items_center()
        .text_size(zp(12.5))
        .text_color(color);
    if let Some(bg) = bg {
        cell = cell.bg(bg);
    }
    cell.child(text)
}

fn efficiency_cell(on: bool, muted: Hsla) -> impl IntoElement {
    if on {
        h_flex()
            .gap_2()
            .items_center()
            .text_size(zp(12.5))
            .child(div().child(i18n::tr("Efficiency mode")))
            .child(
                div()
                    .text_size(zp(13.))
                    .text_color(hsla(110.0 / 360.0, 0.55, 0.42, 1.0))
                    .child("🍃"),
            )
            .into_any_element()
    } else {
        div().text_size(zp(12.)).text_color(muted).into_any_element()
    }
}

fn cpu_color(cx: &App, cpu: f32) -> Hsla {
    if cpu >= 50.0 {
        cx.theme().danger
    } else if cpu >= 15.0 {
        cx.theme().warning
    } else if cpu < 0.05 {
        cx.theme().muted_foreground
    } else {
        cx.theme().foreground
    }
}

// `format` is re-exported under a short alias so the long paths above stay short.
use crate::format as book;
use crate::z::zp;

impl TaskManager {
    pub(crate) fn render_processes(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let table = self.proc_table.clone();
        let selected_row = self.proc_table.read(cx).selected_row();
        let selected = selected_row
            .and_then(|ix| self.proc_table.read(cx).delegate().proc_row_at(ix).cloned());
        let has_selection = selected_row.is_some();
        let run = toolbar_button(&theme, "proc-run", IconName::Plus, i18n::tr("Run new task"), true)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.open_run_dialog(window, cx)),
            );
        let end = toolbar_button(
            &theme,
            "proc-end",
            IconName::CircleX,
            i18n::tr("End task"),
            has_selection,
        )
        .when(has_selection, |this| {
            this.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.end_task(cx)),
            )
        });
        let efficiency = toolbar_button(
            &theme,
            "proc-efficiency",
            IconName::Ban,
            i18n::tr("Efficiency mode"),
            has_selection,
        )
        .when(has_selection, |this| {
            this.on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.toggle_selected_efficiency(cx)),
            )
        });

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(
                page_heading(i18n::tr("Processes"))
                    .gap_2()
                    .child(div().flex_1())
                    .child(run)
                    .child(end)
                    .child(efficiency),
            )
            .child(
                div().flex_1().min_w_0().min_h_0().child(
                    gpui_kit::component::table::DataTable::new(&table)
                        .with_size(zp(28.))
                        .header_row_height(zp(52.)),
                ),
            )
            .when_some(selected, |this, p| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .px_3()
                        .pb_3()
                        .child(self.process_card(&p, &theme)),
                )
            })
    }

    /// Toggle efficiency mode on the selected process row.
    pub(crate) fn toggle_selected_efficiency(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.proc_table.read(cx).selected_row() else {
            return;
        };
        let (target, on) = {
            let table = self.proc_table.read(cx);
            let Some(target) = table.delegate().menu_target(ix) else {
                return;
            };
            let on = table
                .delegate()
                .row_at(ix)
                .map(|p| !p.efficiency)
                .unwrap_or(true);
            (target, on)
        };
        self.proc_menu_action(RowAction::Efficiency(on), target, cx);
    }

    /// Compact version of the Details card for the selected process row.
    fn process_card(
        &self,
        p: &ProcRow,
        theme: &gpui_kit::component::Theme,
    ) -> impl IntoElement {
        use crate::pages::card;
        card::card_frame(theme)
            .child(card::card_header(
                theme,
                Some(IconName::FileText),
                display_name(p),
                format!("PID {}", p.pid),
            ))
            .child(card::field_grid(
                theme,
                vec![
                    vec![
                        (i18n::tr("Command line").to_string(), p.cmd.clone()),
                        (
                            i18n::tr("Start time").to_string(),
                            crate::format::start_time(p.start_time),
                        ),
                        (
                            i18n::tr("Uptime").to_string(),
                            crate::format::duration(p.run_secs),
                        ),
                    ],
                    vec![
                        (
                            i18n::tr("Memory").to_string(),
                            crate::format::bytes(p.mem),
                        ),
                        (
                            i18n::tr("Disk").to_string(),
                            crate::format::rate_or_zero(p.disk_total()),
                        ),
                        (i18n::tr("Threads").to_string(), p.threads.to_string()),
                    ],
                ],
            ))
    }

    pub(crate) fn sync_proc_rows(&mut self, cx: &mut Context<Self>) {
        let snap = self.snap.clone();
        let query = self.search_query.clone();
        self.ensure_icons(&snap.procs);
        let icons = self.icons.clone();
        let service_pids: std::collections::HashSet<u32> = self
            .services
            .iter()
            .filter(|s| s.pid != 0)
            .map(|s| s.pid)
            .collect();
        self.proc_table.update(cx, |t, cx| {
            let d = t.delegate_mut();
            d.icons = icons;
            d.service_pids = service_pids;
            d.rebuild(&snap, &query);
            cx.notify();
        });
    }

    /// Extract shell icons for executables seen for the first time.
    fn ensure_icons(&mut self, procs: &[ProcRow]) {
        for p in procs {
            if p.exe.is_empty() {
                continue;
            }
            let key = p.exe.to_lowercase();
            if self.icons.contains_key(&key) || self.icon_miss.contains(&key) {
                continue;
            }
            match crate::win::icon_rgba(&p.exe) {
                Some((w, h, bgra)) => {
                    // `image` needs an RgbaImage container; the bytes stay BGRA,
                    // which is what RenderImage reads.
                    if let Some(img) = image::RgbaImage::from_raw(w, h, bgra) {
                        let frame = image::Frame::new(img);
                        self.icons.insert(key, Arc::new(RenderImage::new([frame])));
                    }
                }
                None => {
                    self.icon_miss.insert(key);
                }
            }
        }
    }

    pub(crate) fn handle_proc_row_click(&mut self, row_ix: usize, cx: &mut Context<Self>) {
        if self.selecting_for_menu {
            // A right click selects what its menu acts on; it must not toggle a
            // section or group the way a left click does.
            self.selected_pid = self.proc_table.read(cx).delegate().pid_at(row_ix);
            cx.notify();
            return;
        }
        let toggled = self
            .proc_table
            .update(cx, |t, _| t.delegate_mut().toggle_row(row_ix));
        if toggled {
            self.sync_proc_rows(cx);
        } else {
            let pid = self.proc_table.read(cx).delegate().pid_at(row_ix);
            self.selected_pid = pid;
            cx.notify();
        }
    }

    /// Select a row from its context menu. `TableState` has no quiet setter, so
    /// the `SelectRow` it emits is routed through `selecting_for_menu` to keep
    /// `handle_proc_row_click` from expanding the row.
    pub(crate) fn select_proc_row(&mut self, row_ix: usize, cx: &mut Context<Self>) {
        self.selecting_for_menu = true;
        self.proc_table
            .update(cx, |table, cx| table.set_selected_row(row_ix, cx));
        self.selecting_for_menu = false;
        cx.notify();
    }

    pub(crate) fn end_task(&mut self, cx: &mut Context<Self>) {
        let Some(ix) = self.proc_table.read(cx).selected_row() else {
            return;
        };
        let (pids, name) = {
            let table = self.proc_table.read(cx);
            let delegate = table.delegate();
            (
                delegate.pids_at(ix),
                delegate
                    .row_at(ix)
                    .map(|p| p.name.clone())
                    .unwrap_or_default(),
            )
        };
        self.end_pids(&pids, &name, cx);
    }

    /// Terminate every pid of one row; a group ends all of its processes.
    fn end_pids(&mut self, pids: &[u32], name: &str, cx: &mut Context<Self>) {
        if pids.is_empty() {
            return;
        }
        if pids.contains(&std::process::id()) {
            self.toast(i18n::tr("Cannot end the Task Manager itself"), true, cx);
            return;
        }
        let mut failed = 0;
        for pid in pids {
            if crate::win::terminate_process(*pid).is_err() {
                failed += 1;
            }
        }
        if failed == 0 {
            self.toast(i18n::tr_args("Ended {}", &[name]), false, cx);
        } else {
            self.toast(
                i18n::tr_args(
                    "{}: {} process(es) could not be ended (access denied)",
                    &[name, &failed.to_string()],
                ),
                true,
                cx,
            );
        }
        self.refresh_now(cx);
    }

    /// Run one item of a row's context menu.
    pub(crate) fn proc_menu_action(
        &mut self,
        action: RowAction,
        target: MenuTarget,
        cx: &mut Context<Self>,
    ) {
        match action {
            RowAction::ToggleExpand => {
                let toggled = self
                    .proc_table
                    .update(cx, |table, _| table.delegate_mut().toggle_row(target.row_ix));
                if toggled {
                    self.sync_proc_rows(cx);
                }
            }
            RowAction::EndTask => self.end_pids(&target.pids, &target.label, cx),
            RowAction::Efficiency(on) => {
                let mut failed = 0;
                let mut first_error = String::new();
                for pid in &target.pids {
                    if let Err(error) = crate::win::set_efficiency(*pid, on) {
                        if failed == 0 {
                            first_error = error;
                        }
                        failed += 1;
                    }
                }
                if failed == 0 {
                    let key = if on {
                        "{}: efficiency mode on"
                    } else {
                        "{}: efficiency mode off"
                    };
                    self.toast(i18n::tr_args(key, &[&target.label]), false, cx);
                } else if target.pids.len() == 1 {
                    self.toast(first_error, true, cx);
                } else {
                    self.toast(
                        i18n::tr_args(
                            "{}: {} process(es) could not be changed",
                            &[&target.label, &failed.to_string()],
                        ),
                        true,
                        cx,
                    );
                }
                self.refresh_now(cx);
            }
            RowAction::GoToDetails => {
                self.selected_pid = Some(target.pid);
                self.select_page(Page::Details, cx);
                let index = self
                    .detail_table
                    .read(cx)
                    .delegate()
                    .rows
                    .iter()
                    .position(|p| p.pid == target.pid);
                if let Some(index) = index {
                    self.detail_table.update(cx, |table, cx| {
                        table.set_selected_row(index, cx);
                        table.scroll_to_row(index, cx);
                    });
                }
                cx.notify();
            }
            RowAction::Topmost(on) => {
                // A group row covers windowless children too; the toggle belongs
                // to the first member that actually owns a window.
                let pid = target
                    .pids
                    .iter()
                    .copied()
                    .find(|pid| crate::win::main_window(*pid).is_some());
                match pid {
                    Some(pid) => {
                        if let Err(error) = crate::win::set_window_topmost(pid, on) {
                            self.toast(error, true, cx);
                        }
                    }
                    None => self.toast(i18n::tr("This process has no window"), true, cx),
                }
            }
            RowAction::CreateDump => {
                if target.pid == 0 {
                    return;
                }
                let (pid, label) = (target.pid, target.label.clone());
                self.toast(
                    i18n::tr_args("Creating a dump file for {}...", &[&label]),
                    false,
                    cx,
                );
                // A full dump of a large process takes seconds; keep it off the
                // UI thread and report back through the toast.
                let dump = cx.background_executor().spawn({
                    let label = label.clone();
                    async move { crate::win::create_dump(pid, &label) }
                });
                cx.spawn(async move |this, cx| {
                    let (message, error) = match dump.await {
                        Ok(path) => (
                            i18n::tr_args(
                                "Dump file saved to {}",
                                &[&path.display().to_string()],
                            ),
                            false,
                        ),
                        Err(error) => (error, true),
                    };
                    let _ = this.update(cx, |this, cx| this.toast(message, error, cx));
                })
                .detach();
            }
            RowAction::GoToServices => self.go_to_service(&target.pids, cx),
            RowAction::CopyName => {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(target.label.clone()))
            }
            RowAction::OpenLocation => {
                if let Err(error) = crate::win::open_file_location(&target.exe) {
                    self.toast(error, true, cx);
                }
            }
            RowAction::SearchOnline => {
                if let Err(error) = crate::win::search_online(&target.label) {
                    self.toast(error, true, cx);
                }
            }
            RowAction::Properties => {
                if let Err(error) = crate::win::show_properties(&target.exe) {
                    self.toast(error, true, cx);
                }
            }
        }
    }
}

/// A flat text-and-icon button for the page toolbar, like Task Manager's
/// "Run new task / End task / Efficiency mode" actions.
fn toolbar_button(
    theme: &gpui_kit::component::Theme,
    id: &'static str,
    icon: IconName,
    label: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    let color = if enabled {
        theme.foreground.opacity(0.9)
    } else {
        theme.muted_foreground.opacity(0.5)
    };
    let mut button = div()
        .id(id)
        .h(zp(30.))
        .px_2()
        .gap_1()
        .flex()
        .items_center()
        .rounded(zp(6.))
        .text_size(zp(12.))
        .text_color(color)
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(move |this| this.bg(theme.foreground.opacity(0.06)))
        })
        .child(Icon::new(icon).size(zp(14.)).text_color(color))
        .child(div().child(label));
    if !enabled {
        button = button.opacity(0.6);
    }
    button
}
