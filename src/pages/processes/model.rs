//! Row model of the Processes table: row kinds, totals, executable grouping and
//! the snapshot a context menu acts on. Nothing here renders.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::component::table::Column;
use gpui_kit::{RenderImage, *};

use crate::app::TaskManager;
use crate::i18n::{self, Language};
use crate::sampler::{ProcRow, Snapshot};
use crate::z::zp;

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
    /// Sorted column, by id so it survives a column drag and a restart.
    pub sort_key: Option<String>,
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
    /// End a process and every process it started (Details page).
    EndProcessTree,
    Efficiency(bool),
    Topmost(bool),
    CreateDump,
    GoToDetails,
    GoToServices,
    OpenLocation,
    SearchOnline,
    CopyName,
    /// Copy the whole row as tab-separated text (Details page).
    CopyRow,
    /// Show or hide one resource-value column of the Details table.
    ToggleResource(&'static str),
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
            Column::new("status", i18n::tr("Status"))
                .width(zp(108.))
                .sortable(),
            Column::new("cpu", i18n::tr("CPU"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges {
                    top: zp(0.),
                    bottom: zp(0.),
                    left: zp(0.),
                    right: zp(6.),
                })
                .text_right()
                .sortable(),
            Column::new("gpu", i18n::tr("GPU"))
                .width(zp(72.))
                .paddings(gpui_kit::Edges {
                    top: zp(0.),
                    bottom: zp(0.),
                    left: zp(0.),
                    right: zp(6.),
                })
                .text_right()
                .sortable(),
            Column::new("mem", i18n::tr("Memory"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges {
                    top: zp(0.),
                    bottom: zp(0.),
                    left: zp(0.),
                    right: zp(6.),
                })
                .text_right()
                .sortable(),
            Column::new("disk", i18n::tr("Disk"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges {
                    top: zp(0.),
                    bottom: zp(0.),
                    left: zp(0.),
                    right: zp(6.),
                })
                .text_right()
                .sortable(),
            Column::new("net", i18n::tr("Network"))
                .width(zp(76.))
                .paddings(gpui_kit::Edges {
                    top: zp(0.),
                    bottom: zp(0.),
                    left: zp(0.),
                    right: zp(6.),
                })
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
            sort_key: None,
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
            net: ((snap.net_rx_rate() + snap.net_tx_rate()) as f32 * 8.0 / 1_000_000_000.0 * 100.0)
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
            apps.extend(moved.into_iter().map(|(_, row)| row));
        }

        let mut rows = Vec::new();
        self.push_section(&mut rows, "Apps", apps);
        self.push_section(&mut rows, "Background processes", background);
        self.rows = rows;
        self.sort_rows();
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
                    gpui_kit::component::table::ColumnSort::Descending
                } else {
                    gpui_kit::component::table::ColumnSort::Ascending
                })
            } else {
                column.sort.map(|_| gpui_kit::component::table::ColumnSort::Default)
            };
        }
        self.sort_key = prefs.sort.clone();
        self.sort_desc = prefs.descending;
    }

    /// Order the column at `col_ix` where `to_ix` was, keeping the cells and the
    /// header in step: the table indexes the delegate's columns by position.
    pub fn move_column(&mut self, col_ix: usize, to_ix: usize) {
        if col_ix >= self.columns.len() || to_ix >= self.columns.len() || col_ix == to_ix {
            return;
        }
        let column = self.columns.remove(col_ix);
        self.columns.insert(to_ix, column);
    }

    /// Persisted order of the columns, as left by a drag.
    pub fn column_order(&self) -> Vec<String> {
        self.columns
            .iter()
            .map(|column| column.key.to_string())
            .collect()
    }

    /// Sort each section by the active column, keeping the "Apps" / "Background
    /// processes" bands in place and a group's children under their group.
    fn sort_rows(&mut self) {
        let Some(key) = self.sort_key.clone() else {
            return;
        };
        let desc = self.sort_desc;
        let rows = std::mem::take(&mut self.rows);
        let mut out: Vec<RowKind> = Vec::with_capacity(rows.len());
        let mut block: Vec<RowKind> = Vec::new();
        for row in rows {
            if matches!(row, RowKind::Section { .. }) {
                sort_block(&mut block, &key, desc);
                out.append(&mut block);
                out.push(row);
            } else {
                block.push(row);
            }
        }
        sort_block(&mut block, &key, desc);
        out.append(&mut block);
        self.rows = out;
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
                let is_open =
                    self.expanded.contains(&group_key) && !self.collapsed.contains(&group_key);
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
            Some(RowKind::Section {
                title, expanded, ..
            }) => Some((format!("section:{title}"), *expanded)),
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

    /// Largest single-process value of one metric. Measuring a group's sum
    /// would flatten every real row onto the base tint, so only plain process
    /// rows count.
    pub(super) fn max_metric(&self, metric: impl Fn(&ProcRow) -> f32) -> f32 {
        self.rows
            .iter()
            .map(|row| match row {
                RowKind::Proc { row, .. } => metric(row),
                _ => 0.0,
            })
            .fold(0.0, f32::max)
            .max(0.001)
    }

    pub(super) fn max_bytes(&self, metric: impl Fn(&ProcRow) -> u64) -> u64 {
        self.rows
            .iter()
            .map(|row| match row {
                RowKind::Proc { row, .. } => metric(row),
                _ => 0,
            })
            .max()
            .unwrap_or(1)
            .max(1)
    }
}

pub(super) fn display_name(p: &ProcRow) -> String {
    crate::sampler::strip_exe_suffix(&p.name)
}

/// Power-usage bucket as an English source key; translated where it is shown.
pub(super) fn power_label(cpu: f32) -> &'static str {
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

/// The value a row sorts by, per column. Groups report their aggregate, so a
/// group can be compared against a single-process row.
enum SortValue {
    Text(String),
    Number(f64),
}

fn compare_values(a: SortValue, b: SortValue) -> std::cmp::Ordering {
    match (a, b) {
        (SortValue::Text(a), SortValue::Text(b)) => a.cmp(&b),
        (SortValue::Number(a), SortValue::Number(b)) => a.total_cmp(&b),
        (SortValue::Text(_), SortValue::Number(_)) => std::cmp::Ordering::Less,
        (SortValue::Number(_), SortValue::Text(_)) => std::cmp::Ordering::Greater,
    }
}

fn sort_value(row: &RowKind, key: &str) -> SortValue {
    match row {
        RowKind::Section { .. } => SortValue::Number(0.0),
        RowKind::Group { name, procs, .. } => match key {
            "name" => SortValue::Text(name.to_lowercase()),
            "status" => SortValue::Text(String::new()),
            "cpu" => SortValue::Number(procs.iter().map(|p| p.cpu as f64).sum()),
            "mem" => SortValue::Number(procs.iter().map(|p| p.mem as f64).sum()),
            "disk" => SortValue::Number(procs.iter().map(|p| p.disk_total() as f64).sum()),
            "gpu" => SortValue::Number(procs.iter().map(|p| p.gpu as f64).sum()),
            // Power usage follows CPU, the way Task Manager buckets it.
            _ => SortValue::Number(procs.iter().map(|p| p.cpu as f64).sum()),
        },
        RowKind::Proc { row, .. } => match key {
            "name" => SortValue::Text(display_name(row).to_lowercase()),
            "status" => SortValue::Text(row.status.clone()),
            "cpu" => SortValue::Number(row.cpu as f64),
            "mem" => SortValue::Number(row.mem as f64),
            "disk" => SortValue::Number(row.disk_total() as f64),
            "gpu" => SortValue::Number(row.gpu as f64),
            "power" => SortValue::Number(row.cpu as f64),
            _ => SortValue::Number(0.0),
        },
    }
}

/// Sort one section in place. A group row stays glued to its children, so the
/// group is folded into a unit, the units are ordered, then flattened again.
fn sort_block(block: &mut Vec<RowKind>, key: &str, desc: bool) {
    if block.len() < 2 {
        return;
    }
    let rows = std::mem::take(block);
    let mut units: Vec<(RowKind, Vec<RowKind>)> = Vec::with_capacity(rows.len());
    for row in rows {
        match row {
            RowKind::Proc { child: true, .. } => match units.last_mut() {
                Some(unit) => unit.1.push(row),
                None => units.push((row, Vec::new())),
            },
            _ => units.push((row, Vec::new())),
        }
    }
    units.sort_by(|a, b| {
        let ord = compare_values(sort_value(&a.0, key), sort_value(&b.0, key));
        if desc { ord.reverse() } else { ord }
    });
    for (row, mut children) in units {
        children.sort_by(|a, b| {
            let ord = compare_values(sort_value(a, key), sort_value(b, key));
            if desc { ord.reverse() } else { ord }
        });
        block.push(row);
        block.append(&mut children);
    }
}

#[cfg(test)]
mod tests {
    // No `use super::*`: the gpui glob exports a `test` macro that would shadow
    // the built-in attribute.
    use super::{ProcTable, RowKind};
    use crate::sampler::{ProcRow, Snapshot};

    fn proc(name: &str, pid: u32, cpu: f32, mem: u64) -> ProcRow {
        ProcRow {
            pid,
            name: name.to_string(),
            exe: format!("C:/apps/{name}.exe"),
            cpu,
            mem,
            status: "Running".to_string(),
            has_window: true,
            ..Default::default()
        }
    }

    fn names(table: &ProcTable) -> Vec<String> {
        table
            .rows
            .iter()
            .filter_map(|row| match row {
                RowKind::Proc { row, .. } => Some(row.name.clone()),
                _ => None,
            })
            .collect()
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            procs: vec![
                proc("alpha", 1, 1.0, 10),
                proc("bravo", 2, 50.0, 5),
                proc("charlie", 3, 10.0, 20),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn rebuild_keeps_insertion_order_without_a_sort() {
        let mut table = ProcTable::new();
        table.rebuild(&snapshot(), "");
        assert_eq!(names(&table), ["alpha", "bravo", "charlie"]);
    }

    #[test]
    fn sort_survives_a_rebuild_in_both_directions() {
        let mut table = ProcTable::new();
        table.sort_key = Some("cpu".to_string());
        table.sort_desc = true;
        table.rebuild(&snapshot(), "");
        assert_eq!(names(&table), ["bravo", "charlie", "alpha"]);

        table.sort_desc = false;
        table.rebuild(&snapshot(), "");
        assert_eq!(names(&table), ["alpha", "charlie", "bravo"]);

        table.sort_key = Some("mem".to_string());
        table.sort_desc = true;
        table.rebuild(&snapshot(), "");
        assert_eq!(names(&table), ["charlie", "alpha", "bravo"]);
    }

    #[test]
    fn rebuild_keeps_the_section_bands_above_their_rows() {
        let mut table = ProcTable::new();
        let mut snap = snapshot();
        snap.procs.push(ProcRow {
            has_window: false,
            name: "svc".to_string(),
            exe: "C:/apps/svc.exe".to_string(),
            cpu: 99.0,
            ..Default::default()
        });
        table.sort_key = Some("cpu".to_string());
        table.sort_desc = true;
        table.rebuild(&snap, "");
        assert!(matches!(table.rows.first(), Some(RowKind::Section { title: "Apps", .. })));
        assert!(table.rows.iter().any(|row| matches!(row, RowKind::Section { title: "Background processes", .. })));
        // The background band still opens the background section, so the app
        // row that sorts first stays above it.
        let background_ix = table
            .rows
            .iter()
            .position(|row| matches!(row, RowKind::Section { title: "Background processes", .. }))
            .unwrap();
        assert!(matches!(table.rows.get(background_ix + 1), Some(RowKind::Proc { row, .. }) if row.name == "svc"));
    }

    #[test]
    fn moving_a_column_moves_its_cells() {
        let mut table = ProcTable::new();
        let before: Vec<String> = table.column_order();
        table.move_column(0, 2);
        let after = table.column_order();
        assert_eq!(after[2], before[0]);
        assert_eq!(after[0], before[1]);
        assert_eq!(after[1], before[2]);
        assert_eq!(after.len(), before.len());
    }

    #[test]
    fn a_saved_layout_reorders_and_marks_the_sort() {
        let mut table = ProcTable::new();
        let default = table.column_order();
        let mut order: Vec<String> = default.clone();
        order.reverse();
        let prefs = crate::settings::ColumnPrefs {
            order,
            sort: Some("mem".to_string()),
            descending: true,
            widths: vec![("cpu".to_string(), 120.)],
        };
        table.apply_layout(&prefs);
        let mut expected = default;
        expected.reverse();
        assert_eq!(table.column_order(), expected);
        assert_eq!(table.sort_key.as_deref(), Some("mem"));
        assert!(table.sort_desc);
        let cpu = table
            .columns
            .iter()
            .find(|column| column.key.as_ref() == "cpu")
            .unwrap();
        assert_eq!(f32::from(cpu.width), 120.);
    }
}
