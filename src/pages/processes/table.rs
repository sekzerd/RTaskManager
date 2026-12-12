//! Rendering half of the Processes table: the `TableDelegate` implementation,
//! the heat-washed metric cells and the row context menu.

use gpui_kit::ImageSource;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, h_flex,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    table::{Column, ColumnSort, TableDelegate, TableState},
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::format;
use crate::i18n;
use crate::z::zp;

use super::model::{MenuTarget, ProcTable, RowAction, RowKind, display_name, power_label};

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
    let letter = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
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
        cx: &mut Context<TableState<Self>>,
    ) {
        let key = self.columns.get(col_ix).map(|column| column.key.to_string());
        self.sort_key = match sort {
            ColumnSort::Default => None,
            _ => key,
        };
        self.sort_desc = matches!(sort, ColumnSort::Descending);
        let table_sort = self.sort_key.clone().map(|key| (key, self.sort_desc));
        if let Some(app) = self.app.clone() {
            let _ = app.update(cx, |app, cx| {
                app.set_column_sort(crate::pages::columns::PROCESSES, table_sort, cx)
            });
        }
        cx.notify();
    }

    fn move_column(
        &mut self,
        col_ix: usize,
        to_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        ProcTable::move_column(self, col_ix, to_ix);
        let order = self.column_order();
        if let Some(app) = self.app.clone() {
            let _ = app.update(cx, |app, cx| {
                app.set_column_order(crate::pages::columns::PROCESSES, order, cx)
            });
        }
        cx.notify();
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
        let max_mem = self.max_bytes(|p| p.mem);
        let max_disk = self.max_bytes(|p| p.disk_total());
        let max_cpu = self.max_metric(|p| p.cpu);
        let max_gpu = self.max_metric(|p| p.gpu);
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
                        .child(self.icon_for(
                            procs.first().map(|p| p.exe.as_str()).unwrap_or(""),
                            name,
                            cx,
                        ))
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
                        format::bytes_compact(mem),
                        cx.theme().foreground,
                        Some(heat(mem, max_mem, dark)),
                    )
                    .into_any_element(),
                    "disk" => metric_cell(
                        format::rate_or_zero(disk),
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
                    .child(div().text_size(zp(12.5)).child(if *child {
                        row.name.clone()
                    } else {
                        display_name(row)
                    }))
                    .into_any_element(),
                "status" => efficiency_cell(row.efficiency, muted).into_any_element(),
                "cpu" => metric_cell(
                    format::percent(row.cpu),
                    cpu_color(cx, row.cpu),
                    Some(heat_f32(row.cpu, max_cpu, dark)),
                )
                .into_any_element(),
                "mem" => metric_cell(
                    format::bytes_compact(row.mem),
                    cx.theme().foreground,
                    Some(heat(row.mem, max_mem, dark)),
                )
                .into_any_element(),
                "disk" => metric_cell(
                    format::rate_or_zero(row.disk_total()),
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
                "power" => metric_cell(i18n::tr(power_label(row.cpu)).to_string(), muted, None)
                    .into_any_element(),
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
fn row_menu(
    menu: PopupMenu,
    target: MenuTarget,
    app: Option<WeakEntity<TaskManager>>,
) -> PopupMenu {
    let item = |key: &'static str, action: RowAction| {
        let target = target.clone();
        let app = app.clone();
        PopupMenuItem::new(i18n::tr(key)).on_click(move |_, _, cx: &mut App| {
            if let Some(app) = app.as_ref().and_then(|weak| weak.upgrade()) {
                app.update(cx, |this, cx| {
                    this.proc_menu_action(action, target.clone(), cx)
                });
            }
        })
    };

    let mut menu = menu;
    if target.expandable {
        menu = menu.item(item(
            if target.expanded {
                "Collapse"
            } else {
                "Expand"
            },
            RowAction::ToggleExpand,
        ));
        menu = menu.separator();
    }
    menu = menu.item(item("End task", RowAction::EndTask).danger());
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
        div()
            .text_size(zp(12.))
            .text_color(muted)
            .into_any_element()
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
