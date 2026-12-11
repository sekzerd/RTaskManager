//! Performance page, rebuilt to match KTaskManager: a column of resource cards
//! with sparklines on the left, a large title, an area chart in a card, and a
//! grid of labelled statistics underneath.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _,
    chart::{AreaChart, LineChart},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::ChartPoint;
use crate::app::TaskManager;
use crate::format;
use crate::i18n;
use crate::z::zp;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerfTab {
    Cpu,
    Memory,
    Disk,
    Gpu,
    Network,
}

impl PerfTab {
    /// English source text, used as the translation key.
    pub fn label_key(self) -> &'static str {
        match self {
            PerfTab::Cpu => "CPU",
            PerfTab::Memory => "Memory",
            PerfTab::Disk => "Disk",
            PerfTab::Gpu => "GPU",
            PerfTab::Network => "Network",
        }
    }

    pub fn label(self) -> &'static str {
        i18n::tr(self.label_key())
    }

    pub fn icon(self) -> IconName {
        match self {
            PerfTab::Cpu => IconName::Cpu,
            PerfTab::Memory => IconName::MemoryStick,
            PerfTab::Disk => IconName::HardDrive,
            PerfTab::Gpu => IconName::ChartLine,
            PerfTab::Network => IconName::Network,
        }
    }
}

impl TaskManager {
    fn perf_display(&self) -> f64 {
        match self.perf_tab {
            PerfTab::Cpu => self.snap.cpu_total as f64,
            PerfTab::Memory => self.snap.mem_percent() as f64,
            PerfTab::Disk => self.disk_busy(),
            PerfTab::Gpu => self.snap.gpu_util as f64,
            PerfTab::Network => self.net_utilization(),
        }
    }

    fn perf_color(&self, cx: &App) -> Hsla {
        match self.perf_tab {
            PerfTab::Cpu => cx.theme().blue,
            PerfTab::Memory => hsla(285.0 / 360.0, 0.55, 0.52, 1.0),
            PerfTab::Disk => cx.theme().green,
            PerfTab::Gpu => hsla(150.0 / 360.0, 0.55, 0.42, 1.0),
            PerfTab::Network => hsla(28.0 / 360.0, 0.65, 0.52, 1.0),
        }
    }

    fn history_for(&self, tab: PerfTab) -> &Vec<f32> {
        match tab {
            PerfTab::Cpu => &self.history_cpu,
            PerfTab::Memory => &self.history_mem,
            PerfTab::Disk => &self.history_disk,
            PerfTab::Gpu => &self.history_gpu,
            PerfTab::Network => &self.history_net,
        }
    }

    fn points_for(&self, tab: PerfTab) -> Vec<ChartPoint> {
        let history = self.history_for(tab);
        let len = history.len();
        history
            .iter()
            .enumerate()
            .map(|(i, v)| ChartPoint {
                x: format!("{}", len.saturating_sub(i)),
                y: *v as f64,
            })
            .collect()
    }

    fn card_value(&self, tab: PerfTab) -> (String, String) {
        match tab {
            PerfTab::Cpu => (
                format!("{:.0}%", self.snap.cpu_total),
                format!("{:.2} GHz", self.snap.cpu_freq_mhz as f64 / 1000.0),
            ),
            PerfTab::Memory => (
                format!(
                    "{:.1}/{:.1} GB",
                    self.snap.mem_used as f64 / 1_073_741_824.0,
                    self.snap.mem_total as f64 / 1_073_741_824.0
                ),
                format!("{:.0}%", self.snap.mem_percent()),
            ),
            PerfTab::Disk => (
                format!("{:.0}%", self.disk_busy()),
                self.disk_title(),
            ),
            PerfTab::Gpu => (
                format!("{:.0}%", self.snap.gpu_util),
                format!(
                    "{}/{}",
                    format::bytes(self.snap.gpu_dedicated_used),
                    format::bytes(self.snap.gpu_memory)
                ),
            ),
            PerfTab::Network => (
                format!("↓ {}", format::rate(self.snap.net_rx_rate())),
                format!("↑ {}", format::rate(self.snap.net_tx_rate())),
            ),
        }
    }

    fn gpu_title(&self) -> String {
        if self.snap.gpu_name.is_empty() {
            i18n::tr("GPU").to_string()
        } else {
            format!("GPU 0 · {}", self.snap.gpu_name)
        }
    }

    /// Narrow card label: the model name lives in the detail subtitle instead.
    fn gpu_card_title(&self) -> String {
        if self.snap.gpu_name.is_empty() {
            i18n::tr("GPU").to_string()
        } else {
            "GPU 0".to_string()
        }
    }

    fn disk_title(&self) -> String {
        let mounts: Vec<String> = self
            .snap
            .disks
            .iter()
            .map(|d| d.mount.trim_end_matches('\\').to_string())
            .collect();
        format!("Disk 0 ({})", mounts.join(" "))
    }

    fn net_title(&self) -> String {
        self.snap
            .nets
            .iter()
            .find(|n| n.rx_rate + n.tx_rate > 0)
            .or_else(|| self.snap.nets.first())
            .map(|n| n.name.clone())
            .unwrap_or_else(|| i18n::tr("Network").to_string())
    }

    pub(crate) fn render_performance(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tab = self.perf_tab;
        let color = self.perf_color(cx);
        let points = self.points_for(tab);
        let max_y = match tab {
            PerfTab::Network => points.iter().map(|p| p.y).fold(1.0f64, f64::max) * 1.2,
            _ => 100.0,
        };
        let tiles = self.perf_stats(&theme);
        let title = match tab {
            PerfTab::Cpu => "CPU".to_string(),
            PerfTab::Memory => i18n::tr("Memory").to_string(),
            PerfTab::Disk => self.disk_title(),
            PerfTab::Gpu => self.gpu_title(),
            PerfTab::Network => self.net_title(),
        };
        let subtitle = match tab {
            PerfTab::Cpu => self.snap.cpu_brand.clone(),
            PerfTab::Memory => format!(
                "{:.1} GB / {:.1} GB ({:.0}%)",
                self.snap.mem_used as f64 / 1_073_741_824.0,
                self.snap.mem_total as f64 / 1_073_741_824.0,
                self.snap.mem_percent()
            ),
            PerfTab::Disk => self
                .snap
                .disks
                .first()
                .map(|d| format!("{} · {}", d.name, format::bytes(d.total)))
                .unwrap_or_default(),
            PerfTab::Gpu => {
                if self.snap.gpu_driver.is_empty() {
                    self.snap.gpu_name.clone()
                } else {
                    format!("{} · Driver {}", self.snap.gpu_name, self.snap.gpu_driver)
                }
            }
            PerfTab::Network => self
                .snap
                .nets
                .iter()
                .find(|n| !n.mac.is_empty())
                .map(|n| format!("MAC {}", n.mac))
                .unwrap_or_default(),
        };

        h_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(self.perf_cards(&theme, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .px_5()
                    .py_4()
                    .gap_4()
                    .child(
                        h_flex()
                            .items_baseline()
                            .gap_3()
                            .child(
                                div()
                                    .text_size(zp(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(zp(12.))
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        v_flex()
                            .rounded(zp(10.))
                            .border_1()
                            .border_color(theme.border.opacity(0.8))
                            .bg(theme.background.opacity(0.55))
                            .p_4()
                            .gap_3()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(zp(13.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(if tab == PerfTab::Network {
                                                i18n::tr("Network throughput (60 s)").to_string()
                                            } else {
                                                i18n::tr_args(
                                                    "{} utilization % (60 s)",
                                                    &[tab.label()],
                                                )
                                            }),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .px_2()
                                            .py_1()
                                            .rounded_full()
                                            .bg(theme.tokens.table)
                                            .border_1()
                                            .border_color(theme.border.opacity(0.7))
                                            .child(
                                                div()
                                                    .size(zp(7.))
                                                    .rounded_full()
                                                    .bg(color),
                                            )
                                            .child(
                                                div()
                                                    .text_size(zp(12.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .child(format!("{:.0}%", self.perf_display())),
                                            ),
                                    ),
                            )
                            .child(
                                div().h(zp(240.)).w_full().min_w_0().child(
                                    AreaChart::new(points)
                                        .x(|d: &ChartPoint| d.x.clone())
                                        .y(|d: &ChartPoint| d.y)
                                        .y_domain(0f64, max_y)
                                        .stroke(color)
                                        .fill(color.opacity(0.20))
                                        .tooltip_value(|d: &ChartPoint, _: usize, _: f64| {
                                            SharedString::from(format!("{:.0}%", d.y))
                                        })
                                        .x_axis(false)
                                        .y_axis(true)
                                        .y_tick_count(5)
                                        .y_padding(0., 0.)
                                        .grid(true)
                                        .grid_columns(6),
                                ),
                            ),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .children(tiles.into_iter().map(|(label, value)| {
                                v_flex()
                                    .gap_0()
                                    .p_2()
                                    .rounded(zp(6.))
                                    .border_1()
                                    .border_color(theme.border.opacity(0.45))
                                    .bg(theme.tokens.table)
                                    .flex_basis(zp(0.))
                                    .flex_1()
                                    .min_w(zp(104.))
                                    .child(
                                        div()
                                            .text_size(zp(10.5))
                                            .text_color(theme.muted_foreground)
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(label),
                                    )
                                    .child(
                                        div()
                                            .text_size(zp(17.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(value),
                                    )
                            })),
                    )
                    .child(
                        h_flex().justify_end().child(
                            div()
                                .id("open-resource-monitor")
                                .h(zp(28.))
                                .px_2()
                                .flex()
                                .items_center()
                                .rounded(zp(6.))
                                .cursor_pointer()
                                .hover(|d| d.bg(theme.foreground.opacity(0.06)))
                                .text_size(zp(11.5))
                                .text_color(theme.blue)
                                .child(i18n::tr("Open Resource Monitor"))
                                .on_mouse_down(MouseButton::Left, |_, _, _| {
                                    let _ = std::process::Command::new("resmon.exe").spawn();
                                }),
                        ),
                    ),
            )
    }

    fn perf_cards(&self, theme: &gpui_kit::component::Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.perf_tab;
        v_flex()
            .w(zp(308.))
            .flex_shrink_0()
            .h_full()
            .overflow_hidden()
            .p_3()
            .gap_2()
            .bg(theme.background.opacity(0.55))
            .border_r_1()
            .border_color(theme.border.opacity(0.55))
            .children([PerfTab::Cpu, PerfTab::Memory, PerfTab::Disk, PerfTab::Gpu, PerfTab::Network].into_iter().map(|tab| {
                let active = tab == current;
                let color = match tab {
                    PerfTab::Cpu => theme.blue,
                    PerfTab::Memory => hsla(285.0 / 360.0, 0.55, 0.52, 1.0),
                    PerfTab::Disk => theme.green,
                    PerfTab::Gpu => hsla(150.0 / 360.0, 0.55, 0.42, 1.0),
                    PerfTab::Network => hsla(28.0 / 360.0, 0.65, 0.52, 1.0),
                };
                let points = self.points_for(tab);
                let (primary, secondary) = self.card_value(tab);
                let name = match tab {
                    PerfTab::Cpu => i18n::tr("CPU").to_string(),
                    PerfTab::Memory => i18n::tr("Memory").to_string(),
                    PerfTab::Disk => self.disk_title(),
                    PerfTab::Gpu => self.gpu_card_title(),
                    PerfTab::Network => self.net_title(),
                };
                let sub = match tab {
                    PerfTab::Cpu => format!("{:.2} GHz", self.snap.cpu_freq_mhz as f64 / 1000.0),
                    PerfTab::Memory => format!(
                        "{:.1}/{:.1} GB ({:.0}%)",
                        self.snap.mem_used as f64 / 1_073_741_824.0,
                        self.snap.mem_total as f64 / 1_073_741_824.0,
                        self.snap.mem_percent()
                    ),
                    PerfTab::Disk => format!(
                        "{} · {:.0}%",
                        format::bytes(self.snap.disks.iter().map(|d| d.total).sum()),
                        self.disk_busy()
                    ),
                    PerfTab::Gpu => format!(
                        "{} · {:.0}%",
                        format::bytes(self.snap.gpu_dedicated_used),
                        self.snap.gpu_util
                    ),
                    PerfTab::Network => i18n::tr_args(
                        "Receive {} · Send {}",
                        &[
                            &format::rate(self.snap.net_rx_rate()),
                            &format::rate(self.snap.net_tx_rate()),
                        ],
                    ),
                };
                h_flex()
                    .id(("perf-card", tab as usize))
                    .relative()
                    .items_center()
                    .gap_3()
                    .h(zp(64.))
                    .px_3()
                    .rounded(zp(8.))
                    .cursor_pointer()
                    .when(active, |this| {
                        this.bg(theme.tokens.table)
                            .border_1()
                            .border_color(theme.border.opacity(0.85))
                            .shadow_sm()
                    })
                    .hover(|s| s.bg(theme.foreground.opacity(0.035)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        this.perf_tab = tab;
                        cx.notify();
                    }))
                    .when(active, |this| {
                        this.child(
                            div()
                                .absolute()
                                .left(zp(0.))
                                .top(zp(18.))
                                .w(zp(3.))
                                .h(zp(28.))
                                .rounded_r(zp(2.))
                                .bg(color),
                        )
                    })
                    .child(
                        div()
                            .w(zp(62.))
                            .h(zp(38.))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .rounded(zp(5.))
                            .bg(color.opacity(0.07))
                            .child(
                                LineChart::new(points)
                                    .x(|d: &ChartPoint| d.x.clone())
                                    .y(|d: &ChartPoint| d.y)
                                    .y_domain(0f64, 100f64)
                                    .stroke(color)
                                    .x_axis(false)
                                    .y_axis(false)
                                    .grid(false),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0()
                            .child(
                                div()
                                    .text_size(zp(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(zp(11.))
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(match tab {
                                        PerfTab::Cpu => format!("{primary} {secondary}"),
                                        PerfTab::Memory => sub,
                                        PerfTab::Disk => format!("{primary} · {secondary}"),
                                        PerfTab::Gpu => format!("{primary} · {secondary}"),
                                        PerfTab::Network => sub,
                                    }),
                            ),
                    )
            }))
    }

    fn perf_stats(&self, _theme: &gpui_kit::component::Theme) -> Vec<(String, String)> {
        let label = |key: &'static str| i18n::tr(key).to_string();
        match self.perf_tab {
            PerfTab::Cpu => vec![
                (label("Utilization"), format!("{:.0}%", self.snap.cpu_total)),
                (
                    label("Speed"),
                    format!("{:.2} GHz", self.snap.cpu_freq_mhz as f64 / 1000.0),
                ),
                (label("Processes"), self.snap.procs.len().to_string()),
                (label("Threads"), self.snap.thread_count.to_string()),
                (label("Handles"), self.snap.handles_total.to_string()),
                (label("Logical processors"), self.snap.ncpus.to_string()),
                (label("Cores"), self.snap.physical_cores.to_string()),
                (label("Uptime"), format::uptime(self.snap.uptime)),
            ],
            PerfTab::Memory => vec![
                (label("In use"), format::bytes(self.snap.mem_used)),
                (label("Available"), format::bytes(self.snap.mem_available)),
                (label("Committed"), format::bytes(self.snap.commit)),
                (label("Commit limit"), format::bytes(self.snap.commit_limit)),
                (label("Cached"), format::bytes(self.snap.cache_bytes)),
                (label("Paged pool"), format::bytes(self.snap.pool_paged)),
                (label("Non-paged pool"), format::bytes(self.snap.pool_nonpaged)),
                (label("Total memory"), format::bytes(self.snap.mem_total)),
            ],
            PerfTab::Disk => vec![
                (label("Active time"), format!("{:.0}%", self.disk_busy())),
                (label("Read speed"), format::rate(self.snap.disk_read_rate())),
                (label("Write speed"), format::rate(self.snap.disk_write_rate())),
                (
                    label("Average response time"),
                    format!("{:.2} ms", self.snap.disk_latency_ms),
                ),
                (label("Disk type"), "SSD".into()),
                (
                    label("Capacity"),
                    format::bytes(self.snap.disks.iter().map(|d| d.total).sum()),
                ),
                (
                    label("Free space"),
                    format::bytes(self.snap.disks.iter().map(|d| d.available).sum()),
                ),
                (label("Disks"), self.snap.disks.len().to_string()),
            ],
            PerfTab::Gpu => vec![
                (label("Utilization"), format!("{:.0}%", self.snap.gpu_util)),
                (
                    label("Dedicated GPU memory"),
                    format!(
                        "{} / {}",
                        format::bytes(self.snap.gpu_dedicated_used),
                        format::bytes(self.snap.gpu_memory)
                    ),
                ),
                (
                    label("Shared GPU memory"),
                    format::bytes(self.snap.gpu_shared_used),
                ),
                (label("Adapter"), self.snap.gpu_name.clone()),
                (label("Driver version"), self.snap.gpu_driver.clone()),
                (label("Processes"), self.snap.procs.len().to_string()),
                (label("Uptime"), format::uptime(self.snap.uptime)),
            ],
            PerfTab::Network => vec![
                (label("Send"), format::rate(self.snap.net_tx_rate())),
                (label("Receive"), format::rate(self.snap.net_rx_rate())),
                (label("Adapter"), self.net_title()),
                (
                    label("Total sent"),
                    format::bytes(self.snap.nets.iter().map(|n| n.total_tx).sum()),
                ),
                (
                    label("Total received"),
                    format::bytes(self.snap.nets.iter().map(|n| n.total_rx).sum()),
                ),
                (
                    label("MAC"),
                    self.snap
                        .nets
                        .first()
                        .map(|n| n.mac.clone())
                        .unwrap_or_default(),
                ),
                (label("Connections"), self.connections.len().to_string()),
                (label("Utilization"), format!("{:.0}%", self.net_utilization())),
            ],
        }
    }

    pub(crate) fn disk_busy(&self) -> f64 {
        self.snap.disk_active as f64
    }

    pub(crate) fn net_utilization(&self) -> f64 {
        let rate = (self.snap.net_rx_rate() + self.snap.net_tx_rate()) as f64;
        ((rate * 8.0) / 1_000_000_000.0 * 100.0).clamp(0.0, 100.0)
    }
}
