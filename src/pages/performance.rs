//! Performance page, rebuilt to match KTaskManager: a column of resource cards
//! with sparklines on the left, a large title, an area chart in a card, and a
//! grid of labelled statistics underneath.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    chart::{AreaChart, LineChart},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::ChartPoint;
use crate::app::TaskManager;
use crate::format;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PerfTab {
    Cpu,
    Memory,
    Disk,
    Network,
}

impl PerfTab {
    pub fn label(self) -> &'static str {
        match self {
            PerfTab::Cpu => "CPU",
            PerfTab::Memory => "内存",
            PerfTab::Disk => "磁盘",
            PerfTab::Network => "网络",
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            PerfTab::Cpu => IconName::Cpu,
            PerfTab::Memory => IconName::MemoryStick,
            PerfTab::Disk => IconName::HardDrive,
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
            PerfTab::Network => self.net_utilization(),
        }
    }

    fn perf_color(&self, cx: &App) -> Hsla {
        match self.perf_tab {
            PerfTab::Cpu => cx.theme().blue,
            PerfTab::Memory => hsla(285.0 / 360.0, 0.55, 0.52, 1.0),
            PerfTab::Disk => cx.theme().green,
            PerfTab::Network => hsla(28.0 / 360.0, 0.65, 0.52, 1.0),
        }
    }

    fn history_for(&self, tab: PerfTab) -> &Vec<f32> {
        match tab {
            PerfTab::Cpu => &self.history_cpu,
            PerfTab::Memory => &self.history_mem,
            PerfTab::Disk => &self.history_disk,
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
            PerfTab::Network => (
                format!("↓ {}", format::rate(self.snap.net_rx_rate())),
                format!("↑ {}", format::rate(self.snap.net_tx_rate())),
            ),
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
            .unwrap_or_else(|| "网络".to_string())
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
        let tiles = self.perf_stats(&theme);
        let title = match tab {
            PerfTab::Cpu => "CPU".to_string(),
            PerfTab::Memory => "内存".to_string(),
            PerfTab::Disk => self.disk_title(),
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
                    .px_6()
                    .py_5()
                    .gap_5()
                    .child(
                        h_flex()
                            .items_start()
                            .gap_4()
                            .child(
                                div()
                                    .text_size(px(26.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.muted_foreground)
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        v_flex()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(theme.border)
                            .p_4()
                            .gap_3()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme.muted_foreground)
                                            .child(format!(
                                                "{} 利用率 % (60 秒)",
                                                tab.label()
                                            )),
                                    )
                                    .child(
                                        h_flex()
                                            .gap_2()
                                            .items_center()
                                            .child(
                                                div()
                                                    .size(px(8.))
                                                    .rounded_full()
                                                    .bg(color),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(theme.muted_foreground)
                                                    .child(format!("{:.0}%", self.perf_display())),
                                            ),
                                    ),
                            )
                            .child(
                                div().h(px(300.)).w_full().min_w_0().child(
                                    AreaChart::new(points)
                                        .x(|d: &ChartPoint| d.x.clone())
                                        .y(|d: &ChartPoint| d.y)
                                        .y_domain(0f64, 100f64)
                                        .stroke(color)
                                        .fill(color.opacity(0.22))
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
                            .gap_4()
                            .children(tiles.into_iter().map(|(label, value)| {
                                v_flex()
                                    .w(px(190.))
                                    .gap_1()
                                    .py_1()
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme.muted_foreground)
                                            .child(label),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(22.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(value),
                                    )
                            })),
                    ),
            )
    }

    fn perf_cards(&self, theme: &gpui_kit::component::Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.perf_tab;
        v_flex()
            .w(px(330.))
            .flex_shrink_0()
            .h_full()
            .overflow_hidden()
            .p_4()
            .gap_2()
            .children([PerfTab::Cpu, PerfTab::Memory, PerfTab::Disk, PerfTab::Network].into_iter().map(|tab| {
                let active = tab == current;
                let color = match tab {
                    PerfTab::Cpu => theme.blue,
                    PerfTab::Memory => hsla(285.0 / 360.0, 0.55, 0.52, 1.0),
                    PerfTab::Disk => theme.green,
                    PerfTab::Network => hsla(28.0 / 360.0, 0.65, 0.52, 1.0),
                };
                let points = self.points_for(tab);
                let (primary, secondary) = self.card_value(tab);
                let name = match tab {
                    PerfTab::Cpu => "CPU".to_string(),
                    PerfTab::Memory => "内存".to_string(),
                    PerfTab::Disk => self.disk_title(),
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
                    PerfTab::Network => format!(
                        "收 {} 发 {}",
                        format::rate(self.snap.net_rx_rate()),
                        format::rate(self.snap.net_tx_rate())
                    ),
                };
                h_flex()
                    .id(("perf-card", tab as usize))
                    .items_center()
                    .gap_3()
                    .px_2()
                    .py_2()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(active, |this| this.bg(theme.foreground.opacity(0.06)))
                    .hover(|s| s.bg(theme.foreground.opacity(0.035)))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                        this.perf_tab = tab;
                        cx.notify();
                    }))
                    .child(
                        div().w(px(74.)).h(px(56.)).flex_shrink_0().overflow_hidden().child(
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
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(match tab {
                                        PerfTab::Cpu => format!("{primary} {secondary}"),
                                        PerfTab::Memory => sub,
                                        PerfTab::Disk => format!("{primary} · {secondary}"),
                                        PerfTab::Network => sub,
                                    }),
                            ),
                    )
            }))
    }

    fn perf_stats(&self, _theme: &gpui_kit::component::Theme) -> Vec<(String, String)> {
        match self.perf_tab {
            PerfTab::Cpu => vec![
                ("利用率".into(), format!("{:.0}%", self.snap.cpu_total)),
                ("速度".into(), format!("{:.2} GHz", self.snap.cpu_freq_mhz as f64 / 1000.0)),
                ("进程".into(), self.snap.procs.len().to_string()),
                ("线程".into(), self.snap.thread_count.to_string()),
                ("逻辑处理器".into(), self.snap.ncpus.to_string()),
                ("内核".into(), self.snap.physical_cores.to_string()),
                ("运行时间".into(), format::uptime(self.snap.uptime)),
                ("主机".into(), format::host_label(&self.snap.host_name)),
            ],
            PerfTab::Memory => vec![
                ("使用中".into(), format::bytes(self.snap.mem_used)),
                ("可用".into(), format::bytes(self.snap.mem_available)),
                ("已提交".into(), format::bytes(self.snap.mem_used + self.snap.swap_used)),
                ("分页文件".into(), format::bytes(self.snap.swap_total)),
                ("缓存".into(), format::bytes(self.snap.mem_available.saturating_sub(0))),
                ("内存速度".into(), "-".into()),
                ("插槽".into(), "-".into()),
                ("内存总量".into(), format::bytes(self.snap.mem_total)),
            ],
            PerfTab::Disk => vec![
                ("活动时间".into(), format!("{:.0}%", self.disk_busy())),
                ("读取速度".into(), format::rate(self.snap.disk_read_rate())),
                ("写入速度".into(), format::rate(self.snap.disk_write_rate())),
                ("平均响应时间".into(), "-".into()),
                ("磁盘类型".into(), "SSD".into()),
                ("容量".into(), format::bytes(self.snap.disks.iter().map(|d| d.total).sum())),
                ("可用空间".into(), format::bytes(self.snap.disks.iter().map(|d| d.available).sum())),
                ("磁盘数".into(), self.snap.disks.len().to_string()),
            ],
            PerfTab::Network => vec![
                ("发送".into(), format::rate(self.snap.net_tx_rate())),
                ("接收".into(), format::rate(self.snap.net_rx_rate())),
                ("适配器".into(), self.net_title()),
                ("累计发送".into(), format::bytes(self.snap.nets.iter().map(|n| n.total_tx).sum())),
                ("累计接收".into(), format::bytes(self.snap.nets.iter().map(|n| n.total_rx).sum())),
                ("MAC".into(), self.snap.nets.first().map(|n| n.mac.clone()).unwrap_or_default()),
                ("连接数".into(), self.connections.len().to_string()),
                ("利用率".into(), format!("{:.0}%", self.net_utilization())),
            ],
        }
    }

    pub(crate) fn disk_busy(&self) -> f64 {
        let total: u64 = self.snap.disks.iter().map(|d| d.total).sum();
        let free: u64 = self.snap.disks.iter().map(|d| d.available).sum();
        if total == 0 {
            0.0
        } else {
            (total - free) as f64 / total as f64 * 100.0
        }
    }

    pub(crate) fn net_utilization(&self) -> f64 {
        let rate = (self.snap.net_rx_rate() + self.snap.net_tx_rate()) as f64;
        ((rate * 8.0) / 1_000_000_000.0 * 100.0).clamp(0.0, 100.0)
    }
}
