//! The Processes page itself: heading with its toolbar, the table, the detail
//! card for the selected row and every action the toolbar and menus dispatch.

use std::sync::Arc;

use gpui_kit::RenderImage;
use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{Page, TaskManager};
use crate::i18n;
use crate::sampler::ProcRow;
use crate::ui::page_heading;
use crate::z::zp;

use super::model::{MenuTarget, RowAction};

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
        let run = toolbar_button(
            &theme,
            "proc-run",
            IconName::Plus,
            i18n::tr("Run new task"),
            true,
        )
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
    fn process_card(&self, p: &ProcRow, theme: &gpui_kit::component::Theme) -> impl IntoElement {
        crate::pages::card::proc_card(theme, p, true)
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
                let toggled = self.proc_table.update(cx, |table, _| {
                    table.delegate_mut().toggle_row(target.row_ix)
                });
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
                            i18n::tr_args("Dump file saved to {}", &[&path.display().to_string()]),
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
            // Details-page commands; that page dispatches them itself, before
            // calling this handler for everything it shares with this one.
            RowAction::EndProcessTree | RowAction::CopyRow | RowAction::ToggleResource(_) => {}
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
