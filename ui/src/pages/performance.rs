//! Performance: one resource at a time, the way Task Manager lays it out —
//! the resource list down the left, the big number and its chart to the right.

use std::rc::Rc;
use std::sync::OnceLock;

use nsh_core::element::desktop::{MenuItem, popup_menu_at};
use nsh_core::prelude::*;
use rtm_types::{CpuTopology, DiskInfo, NetInfo, Snapshot};

use crate::format::{bytes, cache_size, duration, mhz, percent};
use crate::i18n::{tr, tr_args};
use crate::state::{
    core_series, cpu_series, disk_series, gpu_3d_series, gpu_copy_series, gpu_dedicated_series,
    gpu_series, gpu_shared_series, gpu_video_decode_series, gpu_video_encode_series, hardware,
    mem_series, net_series, snapshot,
};
use crate::sys;
use crate::theme::{Ellipsis, MotionStyle, Palette, Weight, ui, ui_text};
use crate::ui::{card, field, glyph, icon, page_heading};

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Resource {
    #[default]
    Cpu,
    Memory,
    Disk,
    Network,
    Gpu,
}

impl Resource {
    const ALL: [Resource; 5] = [
        Resource::Cpu,
        Resource::Memory,
        Resource::Disk,
        Resource::Network,
        Resource::Gpu,
    ];

    /// The English key the locale tables carry.
    fn key(self) -> &'static str {
        match self {
            Resource::Cpu => "CPU",
            Resource::Memory => "Memory",
            Resource::Disk => "Disk",
            Resource::Network => "Network",
            Resource::Gpu => "GPU",
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Resource::Cpu => glyph::CPU,
            Resource::Memory => glyph::MEMORY,
            Resource::Disk => glyph::DISK,
            Resource::Network => glyph::CONNECTIONS,
            Resource::Gpu => glyph::DISPLAY,
        }
    }

    fn tint(self, palette: &Palette) -> Hsla {
        match self {
            Resource::Cpu => palette.accent,
            Resource::Memory => col(0x8764B8),
            Resource::Disk => col(0x038387),
            Resource::Network => col(0xC239B3),
            Resource::Gpu => col(0xCA5010),
        }
    }
}

#[derive(Clone, PartialEq, Default)]
struct PerfUi {
    selected: Resource,
    per_core: bool,
}

fn perf_ui() -> Signal<PerfUi> {
    global::<PerfUi>()
}

fn selected_resource() -> Resource {
    perf_ui().get().selected
}

fn per_core_enabled() -> bool {
    perf_ui().get().per_core
}

/// The CPU's hardware shape, read once: it does not change while we run.
fn topology() -> &'static CpuTopology {
    static TOPOLOGY: OnceLock<CpuTopology> = OnceLock::new();
    TOPOLOGY.get_or_init(sys::cpu_topology)
}

struct Info {
    value: f64,
    unit: &'static str,
    caption: String,
    max: f64,
}

fn current(resource: Resource) -> Info {
    let snap = snapshot().get();
    match resource {
        Resource::Cpu => Info {
            value: snap.cpu_total as f64,
            unit: "%",
            caption: format!(
                "{} · {} × {}",
                if snap.cpu_brand.is_empty() {
                    tr("CPU")
                } else {
                    snap.cpu_brand.clone()
                },
                snap.ncpus,
                tr("Logical processors")
            ),
            max: 100.0,
        },
        Resource::Memory => Info {
            value: if snap.mem_total > 0 {
                (snap.mem_used as f64 / snap.mem_total as f64) * 100.0
            } else {
                0.0
            },
            unit: "%",
            caption: format!("{} / {}", bytes(snap.mem_used), bytes(snap.mem_total)),
            max: 100.0,
        },
        Resource::Disk => Info {
            value: snap.disk_active as f64,
            unit: "%",
            caption: format!(
                "{:.1} ms · {}",
                snap.disk_latency_ms,
                tr("Average response time")
            ),
            max: 100.0,
        },
        Resource::Network => {
            let rate: u64 = snap.nets.iter().map(|n| n.rx_rate + n.tx_rate).sum();
            let peak = net_series()
                .into_iter()
                .fold(10.0_f64, |acc, v| acc.max(v as f64));
            Info {
                value: rate as f64 * 8.0 / 1_000_000.0,
                unit: "Mbps",
                caption: format!("{} × {}", snap.nets.len(), tr("Adapters")),
                max: peak * 1.3,
            }
        }
        Resource::Gpu => Info {
            value: snap.gpu_util as f64,
            unit: "%",
            caption: if snap.gpu_name.is_empty() {
                "GPU".to_owned()
            } else {
                snap.gpu_name.clone()
            },
            max: 100.0,
        },
    }
}

fn series_of(resource: Resource) -> impl Fn() -> Vec<f32> + Copy + 'static {
    match resource {
        Resource::Cpu => cpu_series,
        Resource::Memory => mem_series,
        Resource::Disk => disk_series,
        Resource::Network => net_series,
        Resource::Gpu => gpu_series,
    }
}

/// The area chart: grid lines and a filled series, drawn natively.
fn chart(
    series: impl Fn() -> Vec<f32> + Copy + 'static,
    max: impl Fn() -> f64 + Copy + 'static,
    color: impl Fn(&Palette) -> Hsla + Copy + 'static,
    height: f32,
) -> impl IntoElement {
    let area = signal((0.0_f32, 0.0_f32));
    canvas(move || {
        let (w, h) = area.get();
        let mut painter = Painter::new();
        if w <= 0.5 || h <= 0.5 {
            return painter;
        }
        let palette = ui();
        painter = painter.stroke_color(palette.border).line_width(1.0);
        for row in 1..4 {
            let y = (h / 4.0) * row as f32;
            painter = painter.begin_path().move_to(0.0, y).line_to(w, y).stroke();
        }
        let values = series();
        if values.len() < 2 {
            return painter;
        }
        let limit = max().max(1.0);
        let step = w / (values.len() as f32 - 1.0).max(1.0);
        let point = |index: usize| -> (f32, f32) {
            let value = (values[index] as f64).min(limit) as f32;
            (index as f32 * step, h - (value / limit as f32) * h)
        };
        painter = painter.begin_path().move_to(0.0, h);
        for index in 0..values.len() {
            let (x, y) = point(index);
            painter = painter.line_to(x, y);
        }
        painter = painter
            .line_to(w, h)
            .close_path()
            .global_alpha(0.28)
            .fill_color(color(&palette))
            .fill()
            .global_alpha(1.0)
            .begin_path();
        for index in 0..values.len() {
            let (x, y) = point(index);
            painter = if index == 0 {
                painter.move_to(x, y)
            } else {
                painter.line_to(x, y)
            };
        }
        painter
            .stroke_color(color(&palette))
            .line_width(2.0)
            .stroke()
    })
    .h(px(height))
    .w_full()
    .on_layout(move |bounds: &Bounds<Points>| {
        area.set((bounds.size.width.0, bounds.size.height.0));
    })
}

/// The six GPU metric charts under the overall utilisation plot: the four
/// engine types and the two memory pools.
fn gpu_charts(color: impl Fn(&Palette) -> Hsla + Copy + 'static) -> impl IntoElement {
    let dedicated_max = move || {
        let peak = gpu_dedicated_series().into_iter().fold(0.0_f32, f32::max) as f64;
        let total = snapshot().with(|s| s.gpu_memory) as f64;
        total.max(peak * 1.15).max(1.0)
    };
    let shared_max = move || {
        let peak = gpu_shared_series().into_iter().fold(0.0_f32, f32::max) as f64;
        (peak * 1.15).max(1024.0 * 1024.0)
    };
    view()
        .flex_row()
        .flex_wrap()
        .gap(px(8.0))
        .child(gpu_chart(
            move || tr("3D"),
            move || format!("{:.0}%", snapshot().get().gpu_3d),
            gpu_3d_series,
            || 100.0,
            color,
        ))
        .child(gpu_chart(
            move || tr("Copy"),
            move || format!("{:.0}%", snapshot().get().gpu_copy),
            gpu_copy_series,
            || 100.0,
            color,
        ))
        .child(gpu_chart(
            move || tr("Video Encode"),
            move || format!("{:.0}%", snapshot().get().gpu_video_encode),
            gpu_video_encode_series,
            || 100.0,
            color,
        ))
        .child(gpu_chart(
            move || tr("Video Decode"),
            move || format!("{:.0}%", snapshot().get().gpu_video_decode),
            gpu_video_decode_series,
            || 100.0,
            color,
        ))
        .child(gpu_chart(
            move || tr("Dedicated GPU memory"),
            move || bytes(snapshot().get().gpu_dedicated_used),
            gpu_dedicated_series,
            dedicated_max,
            color,
        ))
        .child(gpu_chart(
            move || tr("Shared GPU memory"),
            move || bytes(snapshot().get().gpu_shared_used),
            gpu_shared_series,
            shared_max,
            color,
        ))
}

fn gpu_chart(
    title: impl IntoReactive<SharedString>,
    value: impl Fn() -> String + 'static,
    series: impl Fn() -> Vec<f32> + Copy + 'static,
    max: impl Fn() -> f64 + Copy + 'static,
    color: impl Fn(&Palette) -> Hsla + Copy + 'static,
) -> impl IntoElement {
    view()
        .min_w(px(150.0))
        .flex_grow(1.0)
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(6.0))
        .p(px(8.0))
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    ui_text(title, 11.0, Weight::Body, |p| p.text)
                        .ellipsis()
                        .number_of_lines(1),
                )
                .child(ui_text(value, 11.0, Weight::Fixed(600), |p| p.text).number_of_lines(1)),
        )
        .child(chart(series, max, color, 56.0))
}

/// The short model label shown beside a resource's percentage in the list:
/// CPU brand, memory type and speed, drive model, adapter name or GPU name.
fn model_of(resource: Resource) -> String {
    let snap = snapshot().get();
    match resource {
        Resource::Cpu => snap.cpu_brand,
        Resource::Memory => {
            let hw = hardware().get();
            if hw.memory_type.is_empty() {
                if snap.mem_total > 0 {
                    bytes(snap.mem_total)
                } else {
                    String::new()
                }
            } else if hw.memory_speed > 0 {
                format!("{} · {} MT/s", hw.memory_type, hw.memory_speed)
            } else {
                hw.memory_type
            }
        }
        Resource::Disk => {
            let disks = hardware().get().physical_disks;
            disks
                .first()
                .cloned()
                .or_else(|| snap.disks.first().map(|disk| disk.name.clone()))
                .unwrap_or_default()
        }
        Resource::Network => hardware()
            .get()
            .adapters
            .into_iter()
            .map(|adapter| adapter.name)
            .find(|name| !name.is_empty())
            .or_else(|| snap.nets.first().map(|net| net.name.clone()))
            .unwrap_or_default(),
        Resource::Gpu => snap.gpu_name.clone(),
    }
}

fn resource_row(resource: Resource) -> impl IntoElement {
    let selected = move || perf_ui().get().selected == resource;
    view()
        .role(AccessibilityRole::Tab)
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.selected = selected();
            state
        })
        .on_press(move || perf_ui().update(|state| state.selected = resource))
        .h(px(72.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .pl(px(10.0))
        .pr(px(10.0))
        .rounded(px(5.0))
        .bg(move || {
            if selected() {
                ui().selected
            } else {
                transparent_black()
            }
        })
        .border_l(px(3.0))
        .border_l_color(move || {
            if selected() {
                ui().rail_active
            } else {
                transparent_black()
            }
        })
        .motion_colors(160.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(icon(resource.glyph(), 16.0, move |p| {
            if selected() { p.rail_active } else { p.muted }
        }))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(ui_text(resource.key(), 13.0, Weight::Body, |p| p.text))
                .child(
                    ui_text(move || model_of(resource), 10.0, Weight::Body, |p| p.muted)
                        .ellipsis()
                        .number_of_lines(1),
                )
                .child(
                    ui_text(
                        move || percent(current(resource).value as f32, 1),
                        11.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                    .number_of_lines(1),
                )
                .when(resource == Resource::Gpu, |row| {
                    row.child(
                        ui_text(
                            move || {
                                let temp = snapshot().with(|s| s.gpu_temperature);
                                if temp > 0.0 {
                                    format!("{temp:.0} °C")
                                } else {
                                    String::new()
                                }
                            },
                            11.0,
                            Weight::Fixed(600),
                            |p| p.muted,
                        )
                        .number_of_lines(1),
                    )
                }),
        )
}

/* ------------------------------------------------------------- details */

#[derive(Clone, PartialEq, Default)]
struct VolumeView {
    mount: String,
    label: String,
    file_system: String,
    total: u64,
    free: u64,
}

fn volumes() -> Vec<VolumeView> {
    let hw = hardware().get();
    if !hw.volumes.is_empty() {
        hw.volumes
            .into_iter()
            .map(|v| VolumeView {
                mount: v.mount,
                label: v.label,
                file_system: v.file_system,
                total: v.total,
                free: v.free,
            })
            .collect()
    } else {
        snapshot()
            .get()
            .disks
            .into_iter()
            .map(|disk: DiskInfo| VolumeView {
                mount: disk.mount,
                label: disk.name,
                file_system: String::new(),
                total: disk.total,
                free: disk.available,
            })
            .collect()
    }
}

/// One memory module, with the memo's equality.
#[derive(Clone)]
struct MemModule(rtm_types::MemoryModule);

impl PartialEq for MemModule {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.0, &other.0);
        a.locator == b.locator
            && a.manufacturer == b.manufacturer
            && a.capacity == b.capacity
            && a.speed == b.speed
    }
}

/// One network adapter, with the memo's equality.
#[derive(Clone)]
struct AdapterItem(rtm_types::Adapter);

impl PartialEq for AdapterItem {
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (&self.0, &other.0);
        a.name == b.name
            && a.mac == b.mac
            && a.ips == b.ips
            && a.dhcp == b.dhcp
            && a.gateway == b.gateway
    }
}

fn net_for(snap: &Snapshot, adapter: &rtm_types::Adapter) -> Option<NetInfo> {
    snap.nets
        .iter()
        .find(|net| {
            net.name == adapter.name
                || adapter.name.contains(&net.name)
                || net
                    .name
                    .contains(adapter.name.split(' ').next().unwrap_or(&adapter.name))
        })
        .cloned()
}

fn cpu_details() -> Vec<AnyElement> {
    let topo = topology();
    let mut out: Vec<AnyElement> = Vec::new();
    out.push(
        field(
            move || tr("Physical cores"),
            move || {
                let snap = snapshot().get();
                let cores = if topo.physical_cores > 0 {
                    topo.physical_cores
                } else if snap.physical_cores > 0 {
                    snap.physical_cores
                } else {
                    snap.ncpus
                };
                cores.to_string()
            },
        )
        .into_element(),
    );
    if topo.hybrid {
        let performance = topo.performance_cores;
        let efficiency = topo.efficiency_cores;
        out.push(
            field(
                move || tr("Performance cores"),
                move || performance.to_string(),
            )
            .into_element(),
        );
        out.push(
            field(
                move || tr("Efficiency cores"),
                move || efficiency.to_string(),
            )
            .into_element(),
        );
    }
    out.push(
        field(
            move || tr("Logical processors"),
            move || snapshot().get().ncpus.to_string(),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("L1 cache"),
            move || cache_size(topo.l1_bytes, topo.l1_caches),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("L2 cache"),
            move || cache_size(topo.l2_bytes, topo.l2_caches),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("L3 cache"),
            move || cache_size(topo.l3_bytes, topo.l3_caches),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("Speed"),
            move || mhz(snapshot().get().cpu_freq_mhz),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("Processes"),
            move || snapshot().with(|s| s.procs.len()).to_string(),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("Threads"),
            move || snapshot().get().thread_count.to_string(),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("Handles"),
            move || snapshot().get().handles_total.to_string(),
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("Uptime"),
            move || duration(snapshot().get().uptime as f64),
        )
        .into_element(),
    );
    out
}

fn memory_details() -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = Vec::new();
    out.push(
        field(
            move || tr("Memory type"),
            move || {
                let hw = hardware().get();
                if hw.memory_type.is_empty() {
                    "—".to_owned()
                } else if hw.memory_speed > 0 {
                    format!("{} · {} MT/s", hw.memory_type, hw.memory_speed)
                } else {
                    hw.memory_type.clone()
                }
            },
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("Slots"),
            move || {
                let hw = hardware().get();
                format!(
                    "{} / {}",
                    hw.memory.len(),
                    if hw.memory_slots > 0 {
                        hw.memory_slots
                    } else {
                        hw.memory.len()
                    }
                )
            },
        )
        .into_element(),
    );
    out.push(
        field(
            move || tr("In use"),
            move || bytes(snapshot().get().mem_used),
        )
        .into_element(),
    );
    out.push(field("Total", move || bytes(snapshot().get().mem_total)).into_element());
    out.push(field("Available", move || bytes(snapshot().get().mem_available)).into_element());
    out.push(
        field("Committed", move || {
            let snap = snapshot().get();
            format!("{} / {}", bytes(snap.commit), bytes(snap.commit_limit))
        })
        .into_element(),
    );
    out.push(field("Cached", move || bytes(snapshot().get().cache_bytes)).into_element());
    out.push(field("Paged pool", move || bytes(snapshot().get().pool_paged)).into_element());
    out.push(
        field("Non-paged pool", move || {
            bytes(snapshot().get().pool_nonpaged)
        })
        .into_element(),
    );

    // The modules table: manufacturer, capacity, speed.
    let modules = computed(move || {
        hardware()
            .get()
            .memory
            .into_iter()
            .map(MemModule)
            .collect::<Vec<_>>()
    });
    let header = view()
        .flex_row()
        .gap(px(8.0))
        .pt(px(6.0))
        .pb(px(6.0))
        .border_b_1()
        .border_color(move || ui().border)
        .child(
            ui_text(move || tr("Manufacturer"), 11.0, Weight::Body, |p| p.muted)
                .flex_grow(2.0)
                .min_w(px(0.0)),
        )
        .child(
            ui_text(move || tr("Capacity"), 11.0, Weight::Body, |p| p.muted)
                .w(px(84.0))
                .text_right(),
        )
        .child(ui_text(move || tr("Speed"), 11.0, Weight::Body, |p| p.muted).w(px(84.0)));
    let rows = each(
        modules,
        |module: &MemModule| format!("{}:{}", module.0.locator, module.0.manufacturer),
        move |module, _| {
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .h(px(30.0))
                .border_b_1()
                .border_color(move || ui().border)
                .child(
                    ui_text(
                        move || {
                            let maker = module.with(|m| m.0.manufacturer.clone());
                            if maker.is_empty() {
                                "—".to_owned()
                            } else {
                                maker
                            }
                        },
                        12.0,
                        Weight::Body,
                        |p| p.text,
                    )
                    .flex_grow(2.0)
                    .min_w(px(0.0))
                    .ellipsis(),
                )
                .child(
                    ui_text(
                        move || bytes(module.with(|m| m.0.capacity)),
                        12.0,
                        Weight::Body,
                        |p| p.text,
                    )
                    .w(px(84.0))
                    .text_right()
                    .number_of_lines(1),
                )
                .child(
                    ui_text(
                        move || {
                            let speed = module.with(|m| m.0.speed);
                            if speed > 0 {
                                format!("{speed} MT/s")
                            } else {
                                "—".to_owned()
                            }
                        },
                        12.0,
                        Weight::Body,
                        |p| p.text,
                    )
                    .w(px(84.0))
                    .number_of_lines(1),
                )
        },
    );
    out.push(
        view()
            .min_w(px(320.0))
            .flex_grow(1.0)
            .child(header)
            .child(rows)
            .into_element(),
    );
    out
}

fn disk_details() -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = Vec::new();
    out.push(
        field(
            move || tr("Model"),
            move || {
                let disks = hardware().get().physical_disks;
                if disks.is_empty() {
                    "—".to_owned()
                } else {
                    disks.join(" · ")
                }
            },
        )
        .into_element(),
    );
    out.push(
        field("Active time", move || {
            percent(snapshot().get().disk_active, 1)
        })
        .into_element(),
    );
    out.push(
        field("Average response time", move || {
            format!("{:.1} ms", snapshot().get().disk_latency_ms)
        })
        .into_element(),
    );
    let header = view()
        .w_full()
        .flex_row()
        .gap(px(8.0))
        .pb(px(4.0))
        .border_b_1()
        .border_color(move || ui().border)
        .child(ui_text(move || tr("Volumes"), 11.0, Weight::Body, |p| p.muted).flex_grow(1.0))
        .child(ui_text(move || tr("File system"), 11.0, Weight::Body, |p| p.muted).w(px(90.0)))
        .child(
            ui_text(move || tr("Used space"), 11.0, Weight::Body, |p| p.muted)
                .w(px(190.0))
                .text_right(),
        );
    let volumes = computed(volumes);
    let rows = each(
        volumes,
        |volume: &VolumeView| volume.mount.clone(),
        move |volume, _| {
            view()
                .min_w(px(280.0))
                .flex_grow(1.0)
                .gap(px(5.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            ui_text(
                                move || {
                                    let v = volume.get();
                                    if v.label.is_empty() {
                                        v.mount
                                    } else {
                                        format!("{} · {}", v.mount, v.label)
                                    }
                                },
                                13.0,
                                Weight::Fixed(600),
                                |p| p.text,
                            )
                            .number_of_lines(1),
                        )
                        .child(ui_text(
                            move || {
                                let fs = volume.with(|v| v.file_system.clone());
                                if fs.is_empty() { "—".to_owned() } else { fs }
                            },
                            11.0,
                            Weight::Body,
                            |p| p.muted,
                        ))
                        .child(view().flex_1())
                        .child(ui_text(
                            move || {
                                let v = volume.get();
                                let used = v.total.saturating_sub(v.free);
                                let ratio = if v.total > 0 {
                                    used as f32 / v.total as f32
                                } else {
                                    0.0
                                };
                                format!(
                                    "{} / {} · {}",
                                    bytes(used),
                                    bytes(v.total),
                                    percent(ratio * 100.0, 0)
                                )
                            },
                            11.0,
                            Weight::Body,
                            |p| p.muted,
                        )),
                )
                .child(bar_reactive(move || {
                    volume.with(|v| {
                        let used = v.total.saturating_sub(v.free);
                        if v.total > 0 {
                            used as f32 / v.total as f32
                        } else {
                            0.0
                        }
                    })
                }))
        },
    );
    out.push(
        view()
            .w_full()
            .gap(px(8.0))
            .child(header)
            .child(rows)
            .into_element(),
    );
    out
}

/// A usage bar whose ratio is read reactively from a closure.
fn bar_reactive(ratio: impl Fn() -> f32 + Copy + 'static) -> impl IntoElement {
    view()
        .h(px(6.0))
        .w_full()
        .rounded(px(3.0))
        .bg(move || ui().border)
        .overflow_hidden()
        .child(
            view()
                .h(px(6.0))
                .w(move || relative(ratio().clamp(0.0, 1.0).max(0.02)))
                .rounded(px(3.0))
                .bg(move || {
                    if ratio() > 0.9 {
                        ui().danger
                    } else {
                        ui().accent
                    }
                }),
        )
}

fn network_details() -> Vec<AnyElement> {
    let mut out: Vec<AnyElement> = Vec::new();
    let adapters = computed(move || {
        hardware()
            .get()
            .adapters
            .into_iter()
            .map(AdapterItem)
            .collect::<Vec<_>>()
    });
    let rows = each(
        adapters,
        |adapter: &AdapterItem| format!("{}:{}", adapter.0.name, adapter.0.mac),
        move |adapter, _| {
            let name = move || adapter.with(|a| a.0.name.clone());
            view()
                .min_w(px(300.0))
                .flex_grow(1.0)
                .gap(px(4.0))
                .child(ui_text(name, 13.0, Weight::Fixed(600), |p| p.text).ellipsis())
                .child(field(
                    move || tr("IP address"),
                    move || {
                        let ips = adapter.with(|a| a.0.ips.clone());
                        if ips.is_empty() {
                            "—".to_owned()
                        } else {
                            ips.join(" · ")
                        }
                    },
                ))
                .child(field("MAC", move || {
                    let mac = adapter.with(|a| a.0.mac.clone());
                    if mac.is_empty() {
                        "—".to_owned()
                    } else {
                        mac
                    }
                }))
                .child(field(
                    move || tr("DHCP"),
                    move || {
                        if adapter.with(|a| a.0.dhcp) {
                            tr("Enabled")
                        } else {
                            tr("Disabled")
                        }
                    },
                ))
                .child(field(
                    move || tr("Gateway"),
                    move || {
                        let gateway = adapter.with(|a| a.0.gateway.clone());
                        if gateway.is_empty() {
                            "—".to_owned()
                        } else {
                            gateway
                        }
                    },
                ))
                .child(field(
                    move || tr("Receive"),
                    move || {
                        let snap = snapshot().get();
                        let a = adapter.get();
                        match net_for(&snap, &a.0) {
                            Some(net) => format!("{:.0} KB/s", net.rx_rate as f64 / 1024.0),
                            None => "—".to_owned(),
                        }
                    },
                ))
                .child(field(
                    move || tr("Send"),
                    move || {
                        let snap = snapshot().get();
                        let a = adapter.get();
                        match net_for(&snap, &a.0) {
                            Some(net) => format!("{:.0} KB/s", net.tx_rate as f64 / 1024.0),
                            None => "—".to_owned(),
                        }
                    },
                ))
        },
    );
    out.push(rows.into_element());
    out.push(
        field(
            move || tr("Adapters"),
            move || hardware().get().adapters.len().to_string(),
        )
        .into_element(),
    );
    out
}

fn gpu_details() -> Vec<AnyElement> {
    vec![
        field(
            move || tr("Adapter"),
            move || {
                let name = snapshot().get().gpu_name;
                if name.is_empty() {
                    "—".to_owned()
                } else {
                    name
                }
            },
        )
        .into_element(),
        field(
            move || tr("Temperature"),
            move || {
                let temp = snapshot().get().gpu_temperature;
                if temp > 0.0 {
                    format!("{temp:.0} °C")
                } else {
                    "—".to_owned()
                }
            },
        )
        .into_element(),
        field(
            move || tr("Driver version"),
            move || {
                let driver = snapshot().get().gpu_driver;
                if driver.is_empty() {
                    "—".to_owned()
                } else {
                    driver
                }
            },
        )
        .into_element(),
        field(
            move || tr("Dedicated GPU memory"),
            move || bytes(snapshot().get().gpu_memory),
        )
        .into_element(),
        field(
            move || tr("In use"),
            move || bytes(snapshot().get().gpu_dedicated_used),
        )
        .into_element(),
        field(
            move || tr("Shared GPU memory"),
            move || bytes(snapshot().get().gpu_shared_used),
        )
        .into_element(),
    ]
}

/// The right-hand column for one resource: the big number, the chart panel
/// and the details card. Built again only when the resource or the CPU view
/// changes; every value inside follows the sampler through bindings.
fn detail_column(res: Resource) -> AnyElement {
    let info_row = view()
        .flex_row()
        .items_end()
        .gap(px(10.0))
        .child(ui_text(
            move || {
                let info = current(res);
                if res == Resource::Network {
                    format!("{:.1}", info.value)
                } else {
                    format!("{:.0}", info.value)
                }
            },
            34.0,
            Weight::Fixed(600),
            |p| p.text,
        ))
        .child(ui_text(move || current(res).unit, 14.0, Weight::Body, |p| p.muted).pb(px(6.0)))
        .child(view().flex_1())
        .child(
            ui_text(
                move || current(res).caption,
                12.0,
                Weight::Body,
                |p| p.muted,
            )
            .pb(px(8.0))
            .number_of_lines(1)
            .ellipsis(),
        );

    let color = move |p: &Palette| res.tint(p);
    let per_core = res == Resource::Cpu && per_core_enabled();

    let chart_body = if per_core {
        let core_count = untracked(|| snapshot().get().cores.len());
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(10.0))
            .children((0..core_count).map(move |index| {
                view()
                    .min_w(px(96.0))
                    .flex_grow(1.0)
                    .gap(px(2.0))
                    .child(
                        view()
                            .flex_row()
                            .justify_between()
                            .child(ui_text(format!("CPU {index}"), 10.0, Weight::Body, |p| {
                                p.muted
                            }))
                            .child(ui_text(
                                move || {
                                    let usage = snapshot()
                                        .with(|s| s.cores.get(index).copied().unwrap_or(0.0));
                                    percent(usage, 0)
                                },
                                10.0,
                                Weight::Body,
                                |p| p.text,
                            )),
                    )
                    .child(chart(
                        move || core_series().get(index).cloned().unwrap_or_default(),
                        || 100.0,
                        color,
                        44.0,
                    ))
            }))
    } else {
        view().child(chart(
            series_of(res),
            move || current(res).max,
            color,
            200.0,
        ))
    };

    let title = view().child(ui_text(
        move || format!("{} {}", tr(res.key()), tr("Utilization")),
        13.0,
        Weight::Fixed(600),
        |p| p.text,
    ));
    let mut panel = view()
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(8.0))
        .p(px(12.0))
        .gap(px(8.0))
        .child(title)
        .child(chart_body);
    if res == Resource::Gpu {
        panel = panel.child(gpu_charts(color));
    }
    panel = panel.child(ui_text(
        move || tr_args("%{0} utilization % (60s)", &[tr(res.key())]),
        11.0,
        Weight::Body,
        |p| p.muted,
    ));
    if res == Resource::Cpu {
        panel = panel.on_context_menu(move |event: &ContextMenuEvent| {
            let menu = vec![
                MenuItem::new(tr("Overall utilization"))
                    .checked(!per_core_enabled())
                    .on_select(move || perf_ui().update(|state| state.per_core = false)),
                MenuItem::new(tr("Logical processors"))
                    .checked(per_core_enabled())
                    .on_select(move || perf_ui().update(|state| state.per_core = true)),
            ];
            drop(popup_menu_at(menu, event.page_position));
        });
    }

    let details: Vec<AnyElement> = match res {
        Resource::Cpu => cpu_details(),
        Resource::Memory => memory_details(),
        Resource::Disk => disk_details(),
        Resource::Network => network_details(),
        Resource::Gpu => gpu_details(),
    };
    view()
        .gap(px(14.0))
        .child(info_row)
        .child(panel)
        .child(card(
            Some(move || tr_args("%{0} details", &[tr(res.key())])),
            vec![
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(16.0))
                    .children(details)
                    .into_element(),
            ],
        ))
        .into_element()
}

pub fn performance_page() -> impl IntoElement {
    let list = view()
        .w(px(248.0))
        .flex_shrink_0()
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(8.0))
        .p(px(6.0))
        .bg(move || ui().page)
        .child(
            scroll().flex_1().child(
                view().gap(px(2.0)).children(
                    Resource::ALL
                        .into_iter()
                        .map(|resource| resource_row(resource).into_element()),
                ),
            ),
        );

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Performance"),
            Some(Rc::new(move || selected_resource().key().to_owned())),
            Vec::<AnyElement>::new(),
        ))
        .child(
            view()
                .flex_1()
                .flex_row()
                .pl(px(20.0))
                .pr(px(20.0))
                .pb(px(16.0))
                .gap(px(16.0))
                .child(list)
                .child(
                    scroll().flex_1().test_id("performance-details").child(
                        view()
                            .gap(px(14.0))
                            .pb(px(8.0))
                            .pr(px(4.0))
                            .child(dynamic(move || {
                                let res = selected_resource();
                                // `per_core` decides the chart's shape; read it
                                // here so switching the view rebuilds this column.
                                let _ = per_core_enabled();
                                detail_column(res)
                            })),
                    ),
                ),
        )
}
