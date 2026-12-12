//! Application history: cumulative CPU time and network use per app, read from
//! SRUM — the same store Windows Task Manager's "App history" page reads.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, h_flex,
    menu::{ContextMenuExt as _, PopupMenu},
};
use gpui_kit::*;

use crate::app::TaskManager;
use crate::format;
use crate::i18n;
use crate::pages::list::{
    ListColumn, copy_item, letter_tile, list_header, list_page, list_row, menu_item, num_cell,
    order_cells,
};
use crate::srum::HistoryRange;
use crate::ui::{page_heading, page_subtitle};
use crate::z::zp;

pub(crate) const TABLE: &str = "app_history";

pub(crate) const COLUMNS: &[ListColumn] = &[
    ListColumn::new("name", "Name", 0., false),
    ListColumn::new("cpu_time", "CPU time", 120., true),
    ListColumn::new("network", "Network", 105., true),
    ListColumn::new("metered", "Metered network", 110., true),
    ListColumn::new("tiles", "Tile updates", 105., true),
];

impl TaskManager {
    pub(crate) fn load_app_history(&mut self, cx: &mut Context<Self>) {
        if self.history_loading {
            return;
        }
        let range = self.history_range;
        let (tx, rx) = std::sync::mpsc::channel::<Vec<crate::srum::AppEntry>>();
        self.history_rx = Some(rx);
        self.history_loading = true;
        std::thread::spawn(move || {
            let entries = crate::srum::query(range);
            let _ = tx.send(entries);
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let done = this.update(cx, |this, cx| {
                    let Some(rx) = this.history_rx.as_ref() else {
                        return true;
                    };
                    match rx.try_recv() {
                        Ok(entries) => {
                            this.app_history = entries;
                            this.history_loading = false;
                            this.history_rx = None;
                            cx.notify();
                            true
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => false,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            this.history_loading = false;
                            this.history_rx = None;
                            true
                        }
                    }
                });
                if done.is_err() || done.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn set_history_range(&mut self, range: HistoryRange, cx: &mut Context<Self>) {
        if self.history_range == range && !self.app_history.is_empty() {
            return;
        }
        self.history_range = range;
        self.app_history.clear();
        self.history_loading = false;
        self.history_rx = None;
        self.selected_history = None;
        self.load_app_history(cx);
    }

    pub(crate) fn render_app_history(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let order = self.column_order(TABLE);
        let sort = self.column_sort(TABLE);
        let mut entries = self.app_history.clone();
        let loading = self.history_loading;
        let range = self.history_range;
        let selected_key = self.selected_history.clone();
        let weak = cx.entity().downgrade();
        let app = Some(weak.clone());
        let header = list_header(&theme, TABLE, COLUMNS, &order, sort.clone(), &app);

        if let Some((key, descending)) = &sort {
            entries.sort_by(|a, b| {
                let ord = match key.as_str() {
                    "cpu_time" => a.cpu_seconds.total_cmp(&b.cpu_seconds),
                    "network" => a.network_bytes.cmp(&b.network_bytes),
                    "metered" => a.metered_bytes.cmp(&b.metered_bytes),
                    "tiles" => a.tile_updates.cmp(&b.tile_updates),
                    _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                };
                if *descending { ord.reverse() } else { ord }
            });
        }

        let subtitle = if loading {
            i18n::tr("Loading...").to_string()
        } else {
            i18n::tr_args("{} apps", &[&entries.len().to_string()])
        };

        let rows: Vec<AnyElement> = entries
            .iter()
            .enumerate()
            .map(|(ix, entry)| {
                let row_key = entry.name.clone();
                let selected = selected_key.as_deref() == Some(row_key.as_str());
                let menu_name = entry.name.clone();
                let menu_app = weak.clone();

                list_row(
                    &theme,
                    SharedString::from(format!("history-row-{ix}")),
                    34.,
                    ix,
                    selected,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_history = Some(row_key.clone());
                        cx.notify();
                    }),
                )
                .context_menu(move |menu, _, _| {
                    history_menu(menu, menu_name.clone(), Some(menu_app.clone()))
                })
                .children(order_cells(
                    &order,
                    vec![
                        (
                            "name",
                            h_flex()
                                .flex_1()
                                .min_w_0()
                                .gap_3()
                                .items_center()
                                .child(letter_tile(&entry.name, theme.blue, 20.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(zp(12.5))
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .child(entry.name.clone()),
                                )
                                .into_any_element(),
                        ),
                        (
                            "cpu_time",
                            num_cell(format::cpu_time(entry.cpu_seconds as u64), 120.)
                                .into_any_element(),
                        ),
                        (
                            "network",
                            num_cell(format::bytes(entry.network_bytes), 105.)
                                .text_color(theme.muted_foreground)
                                .into_any_element(),
                        ),
                        (
                            "metered",
                            num_cell(format::bytes(entry.metered_bytes), 110.)
                                .text_color(theme.muted_foreground)
                                .into_any_element(),
                        ),
                        (
                            "tiles",
                            num_cell(format::bytes(entry.tile_updates), 105.)
                                .text_color(theme.muted_foreground)
                                .into_any_element(),
                        ),
                    ],
                ))
                .into_any_element()
            })
            .collect();

        list_page(
            &theme,
            page_heading(i18n::tr("App history"))
                .child(page_subtitle(&theme, subtitle))
                .child(div().flex_1())
                .child(
                    div()
                        .id("history-range")
                        .h(zp(32.))
                        .px_3()
                        .gap_2()
                        .flex()
                        .items_center()
                        .rounded(zp(5.))
                        .border_1()
                        .border_color(theme.border)
                        .cursor_pointer()
                        .hover(|d| d.bg(theme.foreground.opacity(0.05)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                let next = match this.history_range {
                                    HistoryRange::Day => HistoryRange::Week,
                                    HistoryRange::Week => HistoryRange::Month,
                                    HistoryRange::Month => HistoryRange::Day,
                                };
                                this.set_history_range(next, cx);
                            }),
                        )
                        .child(div().text_size(zp(12.)).child(i18n::tr(range.label_key())))
                        .child(
                            Icon::new(IconName::ChevronDown)
                                .size(zp(12.))
                                .text_color(theme.muted_foreground),
                        ),
                ),
            header,
            "app-history-list",
            (!loading && entries.is_empty())
                .then_some("No application history is available for this period"),
            rows,
        )
    }
}

/// App-history rows have no file path (SRUM stores an app id), so the menu
/// offers the two actions that do not need one.
fn history_menu(menu: PopupMenu, name: String, app: Option<WeakEntity<TaskManager>>) -> PopupMenu {
    let search = name.clone();
    menu.item(menu_item("Search online", &app, move |_, _| {
        let _ = crate::win::search_online(&search);
    }))
    .item(copy_item("Copy name", name))
}
