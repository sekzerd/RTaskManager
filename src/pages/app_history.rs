//! Application history: cumulative CPU time and network use per app, read from
//! SRUM — the same store Windows Task Manager's "App history" page reads.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::format;
use crate::i18n;
use crate::srum::HistoryRange;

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
        cx.spawn(async move |this, cx| loop {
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
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn set_history_range(
        &mut self,
        range: HistoryRange,
        cx: &mut Context<Self>,
    ) {
        if self.history_range == range && !self.app_history.is_empty() {
            return;
        }
        self.history_range = range;
        self.app_history.clear();
        self.history_loading = false;
        self.history_rx = None;
        self.load_app_history(cx);
    }

    pub(crate) fn render_app_history(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let entries = self.app_history.clone();
        let loading = self.history_loading;
        let range = self.history_range;
        let header = crate::app::list_header(
            &theme,
            [
                (i18n::tr("Name"), 430.),
                (i18n::tr("CPU time"), 150.),
                (i18n::tr("Network"), 150.),
                (i18n::tr("Metered network"), 170.),
                (i18n::tr("Tile updates"), 140.),
            ],
        );

        v_flex()
            .size_full()
            .min_h_0()
            .child(
                h_flex()
                    .px_6()
                    .pt_5()
                    .pb_3()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(i18n::tr("App history")),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.muted_foreground)
                            .child(if loading {
                                i18n::tr("Loading...").to_string()
                            } else {
                                i18n::tr_args(
                                    "{} apps",
                                    &[&entries.len().to_string()],
                                )
                            }),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("history-range")
                            .h(px(32.))
                            .px_3()
                            .gap_2()
                            .flex()
                            .items_center()
                            .rounded(px(5.))
                            .border_1()
                            .border_color(theme.border)
                            .cursor_pointer()
                            .hover(|d| d.bg(theme.foreground.opacity(0.05)))
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                                let next = match this.history_range {
                                    HistoryRange::Day => HistoryRange::Week,
                                    HistoryRange::Week => HistoryRange::Month,
                                    HistoryRange::Month => HistoryRange::Day,
                                };
                                this.set_history_range(next, cx);
                            }))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .child(i18n::tr(range.label_key())),
                            )
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(px(12.))
                                    .text_color(theme.muted_foreground),
                            ),
                    ),
            )
            .child(header)
            .child(
                v_flex()
                    .id("app-history-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .when(!loading && entries.is_empty(), |this| {
                        this.child(
                            div()
                                .p_6()
                                .text_color(theme.muted_foreground)
                                .child(i18n::tr(
                                    "No application history is available for this period",
                                )),
                        )
                    })
                    .children(entries.into_iter().map(|entry| {
                        let tile = app_tile(&entry.name, &theme);
                        h_flex()
                            .h(px(40.))
                            .items_center()
                            .gap_2()
                            .border_b_1()
                            .border_color(theme.border.opacity(0.5))
                            .child(
                                h_flex()
                                    .w(px(430.))
                                    .flex_shrink_0()
                                    .gap_3()
                                    .items_center()
                                    .child(tile)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.5))
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(entry.name.clone()),
                                    ),
                            )
                            .child(cell(format::cpu_time(entry.cpu_seconds as u64), 150., false, &theme))
                            .child(cell(format::bytes(entry.network_bytes), 150., true, &theme))
                            .child(cell(format::bytes(entry.metered_bytes), 170., true, &theme))
                            .child(cell(format::bytes(entry.tile_updates), 140., true, &theme))
                    })),
            )
    }
}

fn cell(
    text: String,
    width: f32,
    muted: bool,
    theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    div()
        .w(px(width))
        .flex_shrink_0()
        .pr_4()
        .text_right()
        .text_size(px(12.))
        .when(muted, |d| d.text_color(theme.muted_foreground))
        .child(text)
}

fn app_tile(name: &str, theme: &gpui_kit::component::Theme) -> impl IntoElement {
    let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    div()
        .size(px(20.))
        .flex_shrink_0()
        .rounded(px(4.))
        .bg(theme.blue.opacity(0.16))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.blue)
        .child(letter)
}
