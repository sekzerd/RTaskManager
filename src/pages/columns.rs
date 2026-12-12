//! Column layout state shared by every table: display order, sort column and
//! dragged widths, persisted in `settings.json` under one key per table.
//!
//! Layouts are stored by column id, never by index, so a saved layout keeps
//! working after a column is added to or moved in the code, and after an
//! interface language change relabels the headers.

use gpui_kit::*;

use crate::app::TaskManager;
use crate::pages::list::ListColumn;
use crate::settings::ColumnPrefs;

/// Table ids written to settings.json.
pub(crate) const PROCESSES: &str = "processes";
pub(crate) const DETAILS: &str = "details";

/// Default column order of the two `DataTable` pages; the hand-drawn pages keep
/// theirs next to their renderer.
const PROCESS_KEYS: &[&str] = &["name", "status", "cpu", "mem", "disk", "net", "gpu", "power"];
const DETAIL_KEYS: &[&str] = &[
    "name", "pid", "status", "user", "cpu", "mem", "disk", "net", "gpu", "threads", "handles",
    "path",
];

/// The column registry of a hand-drawn list page, so a drag only has to name
/// the page it belongs to.
pub(crate) fn list_columns(table: &str) -> &'static [ListColumn] {
    match table {
        crate::pages::services::TABLE => crate::pages::services::COLUMNS,
        crate::pages::startup::TABLE => crate::pages::startup::COLUMNS,
        crate::pages::app_history::TABLE => crate::pages::app_history::COLUMNS,
        crate::pages::users::TABLE => crate::pages::users::COLUMNS,
        crate::pages::connections::TABLE => crate::pages::connections::COLUMNS,
        _ => &[],
    }
}

/// Every column id of `table` in its default order.
pub(crate) fn default_keys(table: &str) -> Vec<&'static str> {
    match table {
        PROCESSES => PROCESS_KEYS.to_vec(),
        DETAILS => DETAIL_KEYS.to_vec(),
        _ => list_columns(table).iter().map(|column| column.key).collect(),
    }
}

impl TaskManager {
    /// Display order of one table's columns: the saved order first, then any
    /// column the saved layout does not mention, in registry order. Saved ids
    /// this build no longer knows are dropped.
    pub(crate) fn column_order(&self, table: &str) -> Vec<String> {
        let defaults = default_keys(table);
        let mut order: Vec<String> = Vec::with_capacity(defaults.len());
        if let Some(prefs) = self.settings.columns.get(table) {
            for key in &prefs.order {
                if defaults.contains(&key.as_str()) && !order.iter().any(|id| id == key) {
                    order.push(key.clone());
                }
            }
        }
        for key in defaults {
            if !order.iter().any(|id| id == key) {
                order.push(key.to_string());
            }
        }
        order
    }

    /// The active sort column of one table, as `(column id, descending)`.
    pub(crate) fn column_sort(&self, table: &str) -> Option<(String, bool)> {
        let prefs = self.settings.columns.get(table)?;
        prefs.sort.clone().map(|key| (key, prefs.descending))
    }

    /// Store a layout change and write settings.json. An empty layout is
    /// removed, so an untouched table leaves no trace in the file.
    fn store_columns(&mut self, table: &str, edit: impl FnOnce(&mut ColumnPrefs)) {
        let prefs = self.settings.columns.entry(table.to_string()).or_default();
        edit(prefs);
        if prefs.is_empty() {
            self.settings.columns.remove(table);
        }
        crate::settings::save(&self.settings);
    }

    /// Persist the display order left by a column drag.
    pub(crate) fn set_column_order(
        &mut self,
        table: &str,
        order: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if order == self.column_order(table) {
            return;
        }
        self.store_columns(table, |prefs| prefs.order = order);
        cx.notify();
    }

    /// Move the column `from` to the position of the column `to`, the way
    /// dropping a dragged header there reads.
    pub(crate) fn move_column(
        &mut self,
        table: &str,
        from: &str,
        to: &str,
        cx: &mut Context<Self>,
    ) {
        if from == to {
            return;
        }
        let mut order = self.column_order(table);
        let (Some(from_ix), Some(to_ix)) = (
            order.iter().position(|key| key == from),
            order.iter().position(|key| key == to),
        ) else {
            return;
        };
        if from_ix == to_ix {
            return;
        }
        let moved = order.remove(from_ix);
        order.insert(to_ix, moved);
        self.set_column_order(table, order, cx);
    }

    /// Persist the sort column a header click selected, `None` clearing it.
    pub(crate) fn set_column_sort(
        &mut self,
        table: &str,
        sort: Option<(String, bool)>,
        cx: &mut Context<Self>,
    ) {
        self.store_columns(table, |prefs| match &sort {
            Some((key, descending)) => {
                prefs.sort = Some(key.clone());
                prefs.descending = *descending;
            }
            None => {
                prefs.sort = None;
                prefs.descending = false;
            }
        });
        cx.notify();
    }

    /// Cycle one column through ascending → descending → unsorted, the way a
    /// click on a Windows header behaves.
    pub(crate) fn toggle_column_sort(&mut self, table: &str, key: &str, cx: &mut Context<Self>) {
        let next = match self.column_sort(table) {
            Some((sorted, false)) if sorted == key => Some((key.to_string(), true)),
            Some((sorted, true)) if sorted == key => None,
            _ => Some((key.to_string(), false)),
        };
        self.set_column_sort(table, next, cx);
    }

    /// Persist the widths a resize drag left on a `DataTable`. No repaint is
    /// requested: the table already drew the new widths.
    ///
    /// Widths are merged, not replaced: a Details column hidden by the
    /// "Resource values" submenu is not in the drag list, and its saved width
    /// must survive so unhiding it (or restarting) does not reset it.
    pub(crate) fn set_column_widths(&mut self, table: &str, widths: Vec<(String, f32)>) {
        self.store_columns(table, |prefs| {
            for (key, width) in widths {
                match prefs.widths.iter_mut().find(|(saved, _)| *saved == key) {
                    Some(saved) => saved.1 = width,
                    None => prefs.widths.push((key, width)),
                }
            }
        });
    }

}
