//! Application shell — a Win11 Task Manager style window: custom title bar with
//! the search box, an icon-only navigation rail, pages without chrome, and the
//! background sampling loop.

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    Theme, ThemeMode,
    button::{Button, ButtonVariants as _},
    Disableable as _,
    input::{Input, InputEvent, InputState},
    searchable_list::SearchableVec,
    select::SelectEvent,
    table::{TableEvent, TableState},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Animation, AnimationExt};
use gpui_kit::*;

use crate::i18n::{self, Language};
use crate::pages::details::DetailTable;
use crate::pages::settings::{Choice, Setting, SettingSelect};
use crate::pages::performance::PerfTab;
use crate::pages::processes::ProcTable;
use crate::sampler::{Sampler, Snapshot};
use crate::settings::{self, AppSettings};
use crate::win::ConnInfo;
use crate::z::zp;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Processes,
    Performance,
    AppHistory,
    Startup,
    Services,
    Users,
    Connections,
    Details,
    Settings,
}

impl Page {
    pub(crate) const ALL: [Page; 8] = [
        Page::Processes,
        Page::Performance,
        Page::AppHistory,
        Page::Startup,
        Page::Services,
        Page::Users,
        Page::Connections,
        Page::Details,
    ];

    /// Language-independent identifier, used for persistence and lookups.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Page::Processes => "processes",
            Page::Performance => "performance",
            Page::AppHistory => "apphistory",
            Page::Startup => "startup",
            Page::Services => "services",
            Page::Users => "users",
            Page::Connections => "connections",
            Page::Details => "details",
            Page::Settings => "settings",
        }
    }

    /// English source text, used as the translation key.
    pub(crate) fn label_key(self) -> &'static str {
        match self {
            Page::Processes => "Processes",
            Page::Performance => "Performance",
            Page::AppHistory => "App history",
            Page::Startup => "Startup apps",
            Page::Services => "Services",
            Page::Users => "Users",
            Page::Connections => "Connections",
            Page::Details => "Details",
            Page::Settings => "Settings",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        i18n::tr(self.label_key())
    }

    /// Accepts either the stored id or a rail label in the current language,
    /// so settings written by an earlier version keep working.
    pub(crate) fn from_label(label: &str) -> Page {
        Page::ALL
            .into_iter()
            .find(|p| p.id() == label || p.label() == label)
            .unwrap_or(Page::Processes)
    }

    fn icon(self) -> IconName {
        match self {
            Page::Processes => IconName::LayoutDashboard,
            Page::Performance => IconName::ChartPie,
            Page::AppHistory => IconName::Calendar,
            Page::Startup => IconName::Play,
            Page::Services => IconName::Settings2,
            Page::Users => IconName::Users,
            Page::Connections => IconName::Globe,
            Page::Details => IconName::FileText,
            Page::Settings => IconName::Settings,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ChartPoint {
    pub x: String,
    pub y: f64,
}

pub struct TaskManager {
    pub snap: Snapshot,
    pub page: Page,
    /// Focus target for the window root, so `TaskManager` key bindings fire
    /// without a click first.
    pub focus: FocusHandle,
    pub paused: bool,
    pub dark: bool,
    pub search_query: String,
    pub search: Entity<InputState>,
    pub language_select: SettingSelect,
    pub font_select: SettingSelect,
    pub weight_select: SettingSelect,
    pub backdrop_select: SettingSelect,
    pub start_page_select: SettingSelect,
    pub speed_select: SettingSelect,
    pub zoom_select: SettingSelect,
    pub update_checking: bool,
    pub update_message: Option<(String, bool)>,
    pub update_available: bool,
    /// Version reported by `latest.yml`, remembered so "Update now" knows which
    /// release asset to download.
    pub update_remote: Option<String>,
    pub update_installing: bool,
    pub proc_table: Entity<TableState<ProcTable>>,
    pub detail_table: Entity<TableState<DetailTable>>,
    pub selected_pid: Option<u32>,
    /// Set while a context menu selects a row: the table's `SelectRow` event
    /// then must not toggle the section or group under the pointer.
    pub selecting_for_menu: bool,
    pub perf_tab: PerfTab,
    pub font_size: f32,
    pub start_page_label: String,
    pub rail_expanded: bool,
    pub settings: AppSettings,
    pub refresh: Arc<std::sync::atomic::AtomicU64>,
    pub history_cpu: Vec<f32>,
    pub history_mem: Vec<f32>,
    pub history_disk: Vec<f32>,
    pub history_gpu: Vec<f32>,
    pub history_net: Vec<f32>,
    pub startup: Vec<crate::win::StartupItem>,
    pub services: Vec<crate::win::ServiceItem>,
    pub connections: Vec<ConnInfo>,
    pub sessions: Vec<crate::win::SessionInfo>,
    pub users_collapsed: std::collections::HashSet<String>,
    pub app_history: Vec<crate::srum::AppEntry>,
    /// Item selected on each list page. Stored as a key rather than a row
    /// index where the list reorders on its own (connections refresh every
    /// snapshot, startup and service rows sort by state), so the detail card
    /// keeps describing the same item.
    pub selected_startup: Option<String>,
    pub selected_service: Option<String>,
    pub selected_connection: Option<String>,
    pub selected_history: Option<String>,
    pub selected_user: Option<String>,
    pub history_range: crate::srum::HistoryRange,
    pub history_loading: bool,
    pub history_rx: Option<Receiver<Vec<crate::srum::AppEntry>>>,
    pub run_dialog: Option<Entity<InputState>>,
    pub about_open: bool,
    pub toast: Option<(String, bool)>,
    pub icons: HashMap<String, Arc<RenderImage>>,
    pub icon_miss: std::collections::HashSet<String>,
    sample_rx: Option<Receiver<Snapshot>>,
    kick: Arc<AtomicBool>,
    last_toast: Instant,
}

impl TaskManager {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let loaded = settings::load();
        crate::z::set_zoom_percent(loaded.zoom);
        if loaded.zoom != 100 {
            let bounds = window.bounds();
            let target = zoomed_window_size(window, cx, bounds.size, loaded.zoom as f32 / 100.0);
            // The caller applies the window's initial bounds after this
            // constructor returns, so defer the zoom resize past that.
            window.defer(cx, move |window, _| window.resize(target));
        }
        let loaded_dark = loaded.dark;
        let tray_on_start = loaded.tray;
        i18n::set_language(Language::from_index(loaded.language as usize));
        Theme::change(
            if loaded.dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            None,
            cx,
        );
        apply_shell_theme(cx, loaded.dark, &loaded.font_family, loaded.font_size);
        apply_backdrop(window, loaded.backdrop);

        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n::tr("Type a name, publisher, or PID to search"))
        });
        cx.subscribe(&search, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                this.search_query = this.search.read(cx).value().to_string();
                this.sync_proc_rows(cx);
                this.sync_detail_rows(cx);
                cx.notify();
            }
        })
        .detach();

        let proc_table = cx.new(|cx| {
            TableState::new(ProcTable::new(), window, cx)
                .sortable(true)
                .row_selectable(true)
        });
        cx.subscribe(&proc_table, |this, _, ev: &TableEvent, cx| match ev {
            TableEvent::SelectRow(ix) => this.handle_proc_row_click(*ix, cx),
            TableEvent::DoubleClickedRow(ix) => {
                if let Some(p) = this.proc_table.read(cx).delegate().row_at(*ix).cloned() {
                    let _ = crate::win::open_file_location(&p.exe);
                }
            }
            _ => {}
        })
        .detach();

        let detail_table = cx.new(|cx| {
            TableState::new(DetailTable::new(), window, cx)
                .sortable(true)
                .row_selectable(true)
        });

        let language_select = crate::pages::settings::build_select(
            crate::pages::settings::language_choices(),
            loaded.language as usize,
            window,
            cx,
        );
        let font_select = crate::pages::settings::build_select(
            crate::pages::settings::font_choices(),
            crate::pages::settings::font_select_index(&loaded.font_family),
            window,
            cx,
        );
        let weight_select = crate::pages::settings::build_select(
            crate::pages::settings::weight_choices(),
            crate::pages::settings::weight_select_index(loaded.font_weight),
            window,
            cx,
        );
        let backdrop_select = crate::pages::settings::build_select(
            crate::pages::settings::backdrop_choices(),
            crate::pages::settings::backdrop_select_index(loaded.backdrop),
            window,
            cx,
        );
        let start_page_select = crate::pages::settings::build_select(
            crate::pages::settings::page_choices(),
            crate::pages::settings::page_select_index(Page::from_label(&loaded.start_page)),
            window,
            cx,
        );
        let speed_select = crate::pages::settings::build_select(
            crate::pages::settings::speed_choices(),
            crate::pages::settings::speed_select_index(loaded.refresh_ms),
            window,
            cx,
        );
        let zoom_select = crate::pages::settings::build_select(
            crate::pages::settings::zoom_choices(),
            crate::pages::settings::zoom_select_index(loaded.zoom),
            window,
            cx,
        );

        let mut this = Self {
            snap: Snapshot::default(),
            focus: cx.focus_handle(),
            page: match std::env::var("RTM_PAGE").ok().as_deref() {
                Some("performance") => Page::Performance,
                    Some("apphistory") => Page::AppHistory,
                    Some("startup") => Page::Startup,
                Some("services") => Page::Services,
                Some("users") => Page::Users,
                Some("connections") => Page::Connections,
                Some("details") => Page::Details,
                Some("settings") => Page::Settings,
                None => Page::from_label(&loaded.start_page),
                _ => Page::Processes,
            },
            paused: false,
            dark: loaded_dark,
            // RTM_FILTER preloads the table filter; a screenshot can then be
            // taken of one deterministic row without driving the search box.
            search_query: std::env::var("RTM_FILTER").unwrap_or_default(),
            search,
            language_select,
            font_select,
            weight_select,
            backdrop_select,
            start_page_select,
            speed_select,
            zoom_select,
            update_checking: false,
            update_message: None,
            update_available: false,
            update_remote: None,
            update_installing: false,
            proc_table,
            detail_table,
            selected_pid: None,
            selecting_for_menu: false,
            perf_tab: PerfTab::Cpu,
            font_size: 13.0,
            start_page_label: Page::from_label(&loaded.start_page).label().to_string(),
            rail_expanded: std::env::var_os("RTM_RAIL").is_some(),
            refresh: Arc::new(std::sync::atomic::AtomicU64::new(loaded.refresh_ms.max(200))),
            settings: loaded,
            history_cpu: vec![0.0; 60],
            history_mem: vec![0.0; 60],
            history_disk: vec![0.0; 60],
            history_gpu: vec![0.0; 60],
            history_net: vec![0.0; 60],
            startup: Vec::new(),
            services: Vec::new(),
            connections: Vec::new(),
            sessions: Vec::new(),
            users_collapsed: std::collections::HashSet::new(),
            app_history: Vec::new(),
            selected_startup: None,
            selected_service: None,
            selected_connection: None,
            selected_history: None,
            selected_user: None,
            history_range: crate::srum::HistoryRange::Month,
            history_loading: false,
            history_rx: None,
            run_dialog: None,
            about_open: false,
            toast: None,
            icons: HashMap::new(),
            icon_miss: std::collections::HashSet::new(),
            sample_rx: None,
            kick: Arc::new(AtomicBool::new(false)),
            last_toast: Instant::now(),
        };

        this.start_sampler(cx);
        let app = cx.entity().downgrade();
        this.proc_table
            .update(cx, |table, _| table.delegate_mut().app = Some(app));
        // One subscription per settings dropdown; the listener reports which
        // setting changed so the confirmations share one handler.
        for (setting, select) in [
            (Setting::Language, this.language_select.clone()),
            (Setting::Font, this.font_select.clone()),
            (Setting::Weight, this.weight_select.clone()),
            (Setting::Backdrop, this.backdrop_select.clone()),
            (Setting::StartPage, this.start_page_select.clone()),
            (Setting::Speed, this.speed_select.clone()),
            (Setting::Zoom, this.zoom_select.clone()),
        ] {
            cx.subscribe_in(
                &select,
                window,
                move |this, _, event: &SelectEvent<SearchableVec<Choice>>, window, cx| {
                    if let SelectEvent::Confirm(Some(value)) = event {
                        this.apply_setting(setting, value.clone(), window, cx);
                    }
                },
            )
            .detach();
        }
        if tray_on_start {
            let _ = crate::tray::set_enabled(true);
        }
        // Own the keyboard from the start so F5 / Ctrl-F / Alt-N / Delete work
        // before the user clicks into the window.
        window.focus(&this.focus, cx);
        // With the notification-area icon enabled, closing the window keeps
        // the sampler running; the tray menu can reopen or exit the app.
        window.on_window_should_close(cx, |_, _| {
            if crate::tray::is_enabled() {
                crate::tray::hide_main_window();
                false
            } else {
                true
            }
        });
        this.reload_startup(cx);
        this.reload_services(cx);
        this.reload_connections(cx);
        this.reload_sessions(cx);
        if this.page == Page::AppHistory {
            this.load_app_history(cx);
        }
        this
    }

    fn start_sampler(&mut self, cx: &mut Context<Self>) {
        let (tx, rx) = std::sync::mpsc::channel::<Snapshot>();
        self.sample_rx = Some(rx);
        let kick = self.kick.clone();
        let interval = self.refresh.clone();
        std::thread::spawn(move || {
            let mut sampler = Sampler::new();
            let mut last = Instant::now() - Duration::from_secs(5);
            loop {
                std::thread::sleep(Duration::from_millis(120));
                let kicked = kick.swap(false, std::sync::atomic::Ordering::Relaxed);
                let period = Duration::from_millis(
                    interval.load(std::sync::atomic::Ordering::Relaxed).max(200),
                );
                if !kicked && last.elapsed() < period {
                    continue;
                }
                last = Instant::now();
                if tx.send(sampler.sample()).is_err() {
                    break;
                }
            }
        });

        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            let received = this.update(cx, |this, cx| {
                let mut last = None;
                if let Some(rx) = this.sample_rx.as_ref() {
                    while let Ok(snapshot) = rx.try_recv() {
                        last = Some(snapshot);
                    }
                }
                if let Some(snapshot) = last {
                    this.on_snapshot(snapshot, cx);
                }
            });
            if received.is_err() {
                break;
            }
        })
        .detach();
    }

    pub fn on_snapshot(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        if self.paused {
            return;
        }
        let disk = snapshot.disk_percent();
        self.history_cpu.push(snapshot.cpu_total);
        self.history_mem.push(snapshot.mem_percent());
        self.history_disk.push(disk);
        self.history_gpu.push(snapshot.gpu_util);
        self.history_net.push(snapshot.net_rx_rate() as f32);
        for h in [
            &mut self.history_cpu,
            &mut self.history_mem,
            &mut self.history_disk,
            &mut self.history_gpu,
            &mut self.history_net,
        ] {
            if h.len() > 60 {
                let excess = h.len() - 60;
                h.drain(0..excess);
            }
        }
        self.snap = snapshot;
        self.sync_proc_rows(cx);
        self.sync_detail_rows(cx);
        if self.page == Page::Connections {
            self.reload_connections(cx);
        }
        cx.notify();
    }

    pub(crate) fn set_refresh_ms(&mut self, ms: u64, cx: &mut Context<Self>) {
        self.settings.refresh_ms = ms;
        self.refresh
            .store(ms, std::sync::atomic::Ordering::Relaxed);
        settings::save(&self.settings);
        self.toast(i18n::tr_args("Refresh interval: {} ms", &[&ms.to_string()]), false, cx);
    }

    pub(crate) fn set_zoom(&mut self, percent: u32, window: &mut Window, cx: &mut Context<Self>) {
        let percent = if crate::z::ZOOM_STEPS.contains(&percent) {
            percent
        } else {
            100
        };
        let old = self.settings.zoom.max(50);
        self.settings.zoom = percent;
        crate::z::set_zoom_percent(percent);
        settings::save(&self.settings);
        // Table columns are fixed logical widths, so a bigger zoom needs a
        // bigger window or the rightmost columns run off screen. Scale the
        // window by the same ratio to keep the composition identical.
        if old != percent {
            let bounds = window.bounds();
            let factor = percent as f32 / old as f32;
            window.resize(size(bounds.size.width * factor, bounds.size.height * factor));
        }
        cx.notify();
    }

    pub(crate) fn set_animations(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.animations = enabled;
        settings::save(&self.settings);
        cx.notify();
    }

    pub(crate) fn set_start_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.settings.start_page = page.id().to_string();
        self.start_page_label = page.label().to_string();
        settings::save(&self.settings);
        cx.notify();
    }

    pub(crate) fn set_font_weight(&mut self, weight: f32, cx: &mut Context<Self>) {
        self.settings.font_weight = weight;
        settings::save(&self.settings);
        cx.notify();
    }

    pub(crate) fn set_font_family(&mut self, name: String, cx: &mut Context<Self>) {
        self.settings.font_family = name.clone();
        Theme::global_mut(cx).font_family = name.into();
        settings::save(&self.settings);
        cx.notify();
    }

    pub(crate) fn set_backdrop(
        &mut self,
        backdrop: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings.backdrop = backdrop;
        apply_backdrop(window, backdrop);
        settings::save(&self.settings);
        cx.notify();
    }

    pub(crate) fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = size.clamp(9.0, 28.0);
        self.settings.font_size = size;
        self.font_size = size;
        Theme::global_mut(cx).font_size = zp(size);
        settings::save(&self.settings);
        cx.notify();
    }

    /// Switch the interface language and refresh everything that caches text:
    /// the input placeholders and the stored start-page label.
    pub(crate) fn set_language(
        &mut self,
        language: Language,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if i18n::effective(language) == i18n::language() && language.index() as u32 == self.settings.language {
            return;
        }
        i18n::set_language(language);
        self.settings.language = language.index() as u32;
        self.start_page_label = Page::from_label(&self.settings.start_page)
            .label()
            .to_string();
        let start_page = Page::from_label(&self.settings.start_page).id().to_string();
        self.settings.start_page = start_page;
        settings::save(&self.settings);

        let search_hint = i18n::tr("Type a name, publisher, or PID to search");
        self.search
            .update(cx, |input, cx| input.set_placeholder(search_hint, window, cx));
        if let Some(dialog) = self.run_dialog.clone() {
            let run_hint = i18n::tr("Enter a command, program path, or URL, then press Enter");
            dialog.update(cx, |input, cx| input.set_placeholder(run_hint, window, cx));
        }
        cx.notify();
    }

    pub(crate) fn refresh_now(&mut self, cx: &mut Context<Self>) {
        self.kick.store(true, std::sync::atomic::Ordering::Relaxed);
        cx.notify();
    }

    /// Launch the Windows Task Manager the system ships with.
    pub(crate) fn open_native_task_manager(&mut self, cx: &mut Context<Self>) {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let result = std::process::Command::new("taskmgr.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
            if let Err(error) = result {
                self.toast(
                    i18n::tr_args("Failed to launch: {}", &[&error.to_string()]),
                    true,
                    cx,
                );
            }
        }
    }

    /// Point `taskmgr.exe` at this app, or undo that.
    pub(crate) fn set_task_manager_replacement(&mut self, replace: bool, cx: &mut Context<Self>) {
        match crate::win::set_task_manager_replaced(replace) {
            Ok(()) => {
                let key = if replace {
                    "Task Manager replaced"
                } else {
                    "Task Manager restored"
                };
                self.toast(i18n::tr(key), false, cx);
            }
            Err(error) => self.toast(error, true, cx),
        }
        cx.notify();
    }

    pub(crate) fn set_tray(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.tray = enabled;
        settings::save(&self.settings);
        match crate::tray::set_enabled(enabled) {
            Ok(()) => {
                let key = if enabled {
                    "Tray icon enabled"
                } else {
                    "Tray icon disabled"
                };
                self.toast(i18n::tr(key), false, cx);
            }
            Err(error) => self.toast(error, true, cx),
        }
        cx.notify();
    }

    pub(crate) fn open_release_page(&mut self, cx: &mut Context<Self>) {
        if let Err(error) = crate::win::open_url(crate::win::RELEASES_URL) {
            self.toast(error, true, cx);
        }
    }

    /// Fetch `latest.yml` from the GitHub release and compare versions.
    pub(crate) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        self.update_message = Some((i18n::tr("Checking for updates...").to_string(), false));
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();
        std::thread::spawn(move || {
            let result = crate::win::fetch_latest_version();
            let _ = tx.send(result);
        });

        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let done = this.update(cx, |this, cx| {
                match rx.try_recv() {
                    Ok(Ok(remote)) => {
                        this.update_checking = false;
                        this.update_remote = Some(remote.clone());
                        let current = env!("CARGO_PKG_VERSION");
                        if crate::win::version_is_newer(&remote, current) {
                            this.update_available = true;
                            this.update_message = Some((
                                i18n::tr_args(
                                    "A new version is available: {} (current {})",
                                    &[&remote, current],
                                ),
                                false,
                            ));
                        } else {
                            this.update_available = false;
                            this.update_message = Some((
                                i18n::tr_args("You are up to date (version {})", &[current]),
                                false,
                            ));
                        }
                        cx.notify();
                        true
                    }
                    Ok(Err(error)) => {
                        this.update_checking = false;
                        this.update_available = false;
                        this.update_message = Some((error, true));
                        cx.notify();
                        true
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => false,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        this.update_checking = false;
                        true
                    }
                }
            });
            if done.is_err() || done.unwrap_or(true) {
                break;
            }
        })
        .detach();
    }

    /// Download and apply the pending update, then restart into it.
    pub(crate) fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.update_remote.clone() else {
            return;
        };
        if self.update_installing {
            return;
        }
        self.update_installing = true;
        self.update_message = Some((i18n::tr("Downloading update...").to_string(), false));
        cx.notify();

        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        std::thread::spawn(move || {
            let _ = tx.send(crate::win::install_update(&version));
        });

        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let done = this.update(cx, |this, cx| match rx.try_recv() {
                Ok(Ok(())) => {
                    this.update_installing = false;
                    this.update_message = Some((
                        i18n::tr("Update installed, restarting...").to_string(),
                        false,
                    ));
                    cx.notify();
                    true
                }
                Ok(Err(error)) => {
                    this.update_installing = false;
                    let text = i18n::tr_args("Update failed: {}", &[&error]);
                    this.update_message = Some((text.clone(), true));
                    this.toast(text, true, cx);
                    true
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => false,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    this.update_installing = false;
                    true
                }
            });
            if done.is_err() || done.unwrap_or(true) {
                // The replacement started a new instance; this one steps aside.
                let _ = cx.update(|cx| cx.quit());
                break;
            }
        })
        .detach();
    }

    /// Keep the table column labels in sync with the interface language.
    pub(crate) fn localize_tables(&mut self, cx: &mut Context<Self>) {
        let language = i18n::language();
        self.proc_table
            .update(cx, |table, _| table.delegate_mut().localize(language));
        self.detail_table
            .update(cx, |table, _| table.delegate_mut().localize(language));
    }

    pub(crate) fn toast(&mut self, message: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.toast = Some((message.into(), error));
        self.last_toast = Instant::now();
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(3))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.last_toast.elapsed() >= Duration::from_secs(3) {
                    this.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.dark = !self.dark;
        self.settings.dark = self.dark;
        settings::save(&self.settings);
        Theme::change(
            if self.dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            None,
            cx,
        );
        apply_shell_theme(
            cx,
            self.dark,
            &self.settings.font_family,
            self.settings.font_size,
        );
        cx.notify();
    }

    pub(crate) fn open_run_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.run_dialog.is_some() {
            return;
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(i18n::tr("Enter a command, program path, or URL, then press Enter"))
        });
        cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.run_task(cx);
            }
        })
        .detach();
        self.run_dialog = Some(input);
        cx.notify();
    }

    fn run_task(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.run_dialog.clone() else {
            return;
        };
        let command = input.read(cx).value().to_string();
        match crate::win::run_new_task(&command) {
            Ok(()) => {
                self.run_dialog = None;
                self.toast(i18n::tr_args("Started: {}", &[&command]), false, cx);
            }
            Err(e) => self.toast(e, true, cx),
        }
    }

    pub(crate) fn select_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        match page {
            Page::Startup => self.reload_startup(cx),
            Page::Services => self.reload_services(cx),
            Page::Connections => self.reload_connections(cx),
            Page::Users => self.reload_sessions(cx),
            Page::AppHistory => self.load_app_history(cx),
            _ => {}
        }
        cx.notify();
    }

    fn render_titlebar(&self, theme: &Theme, _window: &Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let right_buttons = h_flex()
            .absolute()
            .right_0()
            .top_0()
            .h(zp(52.))
            .items_center()
            .child(window_button(
                IconName::Minus,
                theme,
                false,
                move |window, _| window.minimize_window(),
            ))
            .child(window_button(
                IconName::Square,
                theme,
                false,
                move |window, _| window.zoom_window(),
            ))
            .child(window_button(IconName::Close, theme, true, move |_, cx: &mut App| {
                cx.quit()
            }));

        // Gradient tile instead of a flat swatch: the only saturated element in
        // the title bar, so the app reads as one brand mark next to the name.
        let logo = div()
            .size(zp(18.))
            .rounded(zp(5.))
            .bg(linear_gradient(
                135.0,
                linear_color_stop(hsla(0.60, 0.88, 0.55, 1.0), 0.0),
                linear_color_stop(hsla(0.51, 0.82, 0.42, 1.0), 1.0),
            ))
            .flex()
            .items_center()
            .justify_center()
            .child(
                Icon::new(IconName::LayoutDashboard)
                    .size(zp(11.))
                    .text_color(hsla(0.0, 0.0, 1.0, 1.0)),
            );

        div()
            .id("titlebar")
            .relative()
            .h(zp(52.))
            .flex_shrink_0()
            .w_full()
            .bg(theme.background.opacity(if self.settings.backdrop == 0 {
                1.0
            } else {
                0.62
            }))
            .border_b_1()
            .border_color(theme.border.opacity(0.55))
            // Windows resolves the bar as the window caption, so the OS itself
            // drags the window, snaps it (Aero Snap) and maximises it on a
            // double click. Starting the move manually in `on_mouse_down` only
            // worked while the div happened to be hit-testable.
            .window_control_area(WindowControlArea::Drag)
            .child(
                h_flex()
                    .h_full()
                    .pl_3()
                    .gap_2()
                    .items_center()
                    .child(logo)
                    .child(
                        div()
                            .text_size(zp(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme.foreground.opacity(0.88))
                            .child(i18n::tr("Task Manager")),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(zp(11.))
                    .flex()
                    .justify_center()
                    .child(
                        h_flex()
                            .w(zp(340.))
                            .h(zp(30.))
                            .pl_2()
                            .pr_2()
                            .gap_2()
                            .rounded(zp(6.))
                            .bg(theme.tokens.table)
                            .border_1()
                            .border_color(theme.border.opacity(0.8))
                            .items_center()
                            .child(
                                Icon::new(IconName::Search)
                                    .size(zp(13.))
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(Input::new(&self.search).appearance(false)),
                            ),
                    ),
            )
            .child(right_buttons)
    }

    fn render_rail(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.page;
        let nav_item = |page: Page, active: bool, cx: &mut Context<Self>| {
            div()
                .id(("rail-item", page as usize))
                .relative()
                .w(zp(52.))
                .h(zp(40.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|d| d.bg(theme.foreground.opacity(0.04)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.select_page(page, cx)),
                )
                .child(
                    div()
                        .size(zp(34.))
                        .rounded(zp(7.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(active, |d| d.bg(theme.blue.opacity(0.12)))
                        .child(
                            Icon::new(page.icon())
                                .size(zp(17.))
                                .text_color(if active {
                                    theme.blue
                                } else {
                                    theme.foreground.opacity(0.62)
                                }),
                        ),
                )
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(zp(0.))
                            .top(zp(10.))
                            .w(zp(3.))
                            .h(zp(20.))
                            .rounded_r(zp(2.))
                            .bg(theme.blue),
                    )
                })
        };

        let mut nav: Vec<AnyElement> = Vec::new();
        for page in Page::ALL {
            nav.push(nav_item(page, page == current, cx).into_any_element());
        }

        v_flex()
            .w(zp(52.))
            .flex_shrink_0()
            .h_full()
            .items_center()
            .pt_2()
            .pb_2()
            .gap_1()
            .bg(theme.background.opacity(if self.settings.backdrop == 0 {
                1.0
            } else {
                0.62
            }))
            .border_r_1()
            .border_color(theme.border.opacity(0.55))
            .child(
                div()
                    .id("rail-menu")
                    .w(zp(52.))
                    .h(zp(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.foreground.opacity(0.04)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.rail_expanded = !this.rail_expanded;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .size(zp(34.))
                            .rounded(zp(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(self.rail_expanded, |d| {
                                d.bg(theme.foreground.opacity(0.06))
                            })
                            .child(
                                Icon::new(IconName::Menu)
                                    .size(zp(17.))
                                    .text_color(theme.foreground.opacity(0.62)),
                            ),
                    ),
            )
            .child(div().h(zp(6.)))
            .children(nav)
            .child(div().flex_1())
            .child(
                div()
                    .id("rail-run")
                    .w(zp(52.))
                    .h(zp(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.foreground.opacity(0.04)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.open_run_dialog(window, cx)),
                    )
                    .child(
                        div()
                            .size(zp(34.))
                            .rounded(zp(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                Icon::new(IconName::Plus)
                                    .size(zp(17.))
                                    .text_color(theme.foreground.opacity(0.62)),
                            ),
                    ),
            )
            .child(div().h(zp(1.)).w(zp(22.)).bg(theme.border).mb_1())
            .child(
                div()
                    .id("rail-settings")
                    .relative()
                    .w(zp(52.))
                    .h(zp(40.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(theme.foreground.opacity(0.04)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.select_page(Page::Settings, cx)),
                    )
                    .child(
                        div()
                            .size(zp(34.))
                            .rounded(zp(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(current == Page::Settings, |d| {
                                d.bg(theme.blue.opacity(0.12))
                            })
                            .child(
                                Icon::new(IconName::Settings).size(zp(17.)).text_color(
                                    if current == Page::Settings {
                                        theme.blue
                                    } else {
                                        theme.foreground.opacity(0.62)
                                    },
                                ),
                            ),
                    )
                    .when(current == Page::Settings, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(zp(0.))
                                .top(zp(10.))
                                .w(zp(3.))
                                .h(zp(20.))
                                .rounded_r(zp(2.))
                                .bg(theme.blue),
                        )
                    }),
            )
    }

    fn render_toast(&self, theme: &Theme) -> Option<impl IntoElement> {
        let (message, error) = self.toast.clone()?;
        let accent = if error { theme.danger } else { theme.blue };
        Some(
            div()
                .absolute()
                .bottom(zp(26.))
                .left(zp(0.))
                .right(zp(0.))
                .flex()
                .justify_center()
                .child(
                    h_flex()
                        .id("toast")
                        .gap_2()
                        .items_center()
                        .px_4()
                        .py_2()
                        .rounded(zp(8.))
                        .border_1()
                        .border_color(accent.opacity(0.35))
                        .bg(theme.popover)
                        .shadow_lg()
                        .with_animation(
                            "toast-in",
                            Animation::new(Duration::from_millis(180))
                                .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                            |el, d| {
                                el.opacity(d)
                                    .mt(zp(6.0 * (1.0 - d)))
                                    .shadow_lg()
                            },
                        )
                        .child(
                            Icon::new(if error {
                                IconName::CircleX
                            } else {
                                IconName::Info
                            })
                            .size(zp(14.))
                            .text_color(accent),
                        )
                        .child(
                            div()
                                .text_size(zp(12.))
                                .text_color(theme.foreground)
                                .child(message),
                        ),
                ),
        )
    }

    fn render_run_dialog(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let input = self.run_dialog.clone()?;
        Some(
            div()
                .id("run-dialog-overlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0.0, 0.0, 0.0, 0.28))
                .child(
                    v_flex()
                        .w(zp(520.))
                        .gap_3()
                        .p_5()
                        .rounded(zp(10.))
                        .bg(theme.popover)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_xl()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(Icon::new(IconName::SquareTerminal).size(zp(16.)))
                                .child(
                                    div()
                                        .text_size(zp(15.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(i18n::tr("Run new task")),
                                ),
                        )
                        .child(
                            div()
                                .text_size(zp(11.))
                                .text_color(theme.muted_foreground)
                                .child(i18n::tr(
                                    "Create a new process with the current user's privileges. Supports program paths, arguments, or URLs.",
                                )),
                        )
                        .child(Input::new(&input))
                        .child(
                            h_flex()
                                .justify_end()
                                .gap_2()
                                .child(
                                    Button::new("run-cancel")
                                        .label(i18n::tr("Cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.run_dialog = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("run-confirm")
                                        .primary()
                                        .label(i18n::tr("Run"))
                                        .on_click(cx.listener(|this, _, _, cx| this.run_task(cx))),
                                ),
                        ),
                ),
        )
    }

    fn render_about(&self, theme: &Theme, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if !self.about_open {
            return None;
        }
        let version = env!("CARGO_PKG_VERSION");
        let message = self.update_message.clone();
        let checking = self.update_checking;
        Some(
            div()
                .id("about-overlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0.0, 0.0, 0.0, 0.28))
                .child(
                    v_flex()
                        .w(zp(460.))
                        .gap_3()
                        .p_5()
                        .rounded(zp(10.))
                        .bg(theme.popover)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_xl()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            h_flex()
                                .items_center()
                                .gap_3()
                                .child(
                                    div()
                                        .size(zp(36.))
                                        .rounded(zp(8.))
                                        .bg(theme.blue)
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            Icon::new(IconName::LayoutDashboard)
                                                .size(zp(20.))
                                                .text_color(hsla(0.0, 0.0, 1.0, 1.0)),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .gap_0()
                                        .child(
                                            div()
                                                .text_size(zp(18.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child("RTaskManager"),
                                        )
                                        .child(
                                            div()
                                                .text_size(zp(11.5))
                                                .text_color(theme.muted_foreground)
                                                .child(i18n::tr_args("Version {}", &[version])),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_size(zp(12.))
                                .text_color(theme.muted_foreground)
                                .child(i18n::tr(
                                    "A Windows task manager built with Rust + GPUI Kit, following the UI and interactions of KTaskManager.",
                                )),
                        )
                        .child(
                            div()
                                .text_size(zp(11.))
                                .text_color(theme.muted_foreground)
                                .child(i18n::tr_args(
                                    "Host {} · {} logical processors · {} memory",
                                    &[
                                        &self.snap.host_name,
                                        &self.snap.ncpus.to_string(),
                                        &crate::format::bytes(self.snap.mem_total),
                                    ],
                                )),
                        )
                        .child(
                            div()
                                .text_size(zp(11.5))
                                .text_color(if let Some((_, true)) = message {
                                    theme.danger
                                } else {
                                    theme.muted_foreground
                                })
                                .child(
                                    message
                                        .map(|(text, _)| text)
                                        .unwrap_or_else(|| {
                                            i18n::tr("Check GitHub for a newer release").to_string()
                                        }),
                                ),
                        )
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("about-updates")
                                        .disabled(checking)
                                        .label(if checking {
                                            i18n::tr("Checking for updates...")
                                        } else {
                                            i18n::tr("Check for updates")
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.check_for_updates(cx)
                                        })),
                                )
                                .child(
                                    h_flex()
                                        .gap_2()
                                        .when(self.update_available, |row| {
                                            row.child(
                                                Button::new("about-update")
                                                    .primary()
                                                    .disabled(self.update_installing)
                                                    .label(if self.update_installing {
                                                        i18n::tr("Downloading update...")
                                                    } else {
                                                        i18n::tr("Update now")
                                                    })
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.install_update(cx)
                                                    })),
                                            )
                                        })
                                        .child(
                                            Button::new("about-release")
                                                .label(i18n::tr("Open the release page"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.open_release_page(cx)
                                                })),
                                        )
                                        .child(
                                            Button::new("about-close")
                                                .primary()
                                                .label(i18n::tr("Close"))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.about_open = false;
                                                    cx.notify();
                                                })),
                                        ),
                                ),
                        ),
                ),
        )
    }
}

pub(crate) const FONTS: [&str; 4] = [
    "Microsoft YaHei UI",
    "Segoe UI",
    "Segoe UI Variable Text",
    "Noto Sans SC",
];

/// Light mode gets the shell colours Task Manager uses (#F3F3F3 chrome, hairline
/// borders). The `Theme` palette resets on every `Theme::change`, so both the
/// font and these colours have to be re-applied after a theme switch — without
/// this, dark mode kept the light chrome and its white icons disappeared.
fn apply_shell_theme(cx: &mut App, dark: bool, font_family: &str, font_size: f32) {
    let theme = Theme::global_mut(cx);
    theme.font_family = font_family.to_string().into();
    theme.font_size = zp(font_size);
    if !dark {
        theme.colors.background = hsla(0.0, 0.0, 0.953, 1.0);
        theme.colors.border = hsla(0.0, 0.0, 0.89, 1.0);
    }
}


/// Scale the window with the zoom, but never past the display's work area.
fn zoomed_window_size(
    window: &Window,
    cx: &App,
    current: Size<Pixels>,
    factor: f32,
) -> Size<Pixels> {
    let mut target = size(current.width * factor, current.height * factor);
    if let Some(display) = window.display(cx) {
        let visible = display.visible_bounds().size;
        target.width = target.width.min(visible.width);
        target.height = target.height.min(visible.height);
    }
    target
}

fn apply_backdrop(window: &mut Window, backdrop: u8) {
    let mode = match backdrop {
        1 => WindowBackgroundAppearance::MicaBackdrop,
        2 => WindowBackgroundAppearance::MicaAltBackdrop,
        3 => WindowBackgroundAppearance::Blurred,
        _ => WindowBackgroundAppearance::Opaque,
    };
    window.set_background_appearance(mode);
}

fn window_button(
    icon: IconName,
    theme: &Theme,
    danger: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let hover_bg = if danger {
        hsla(0.0, 0.78, 0.52, 1.0)
    } else {
        theme.foreground.opacity(0.09)
    };
    let fg = if danger {
        theme.foreground.opacity(0.85)
    } else {
        theme.foreground.opacity(0.72)
    };
    div()
        .w(zp(40.))
        .h(zp(52.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .hover(move |s| s.bg(hover_bg))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| action(window, cx))
        .child(Icon::new(icon).size(zp(12.)).text_color(fg))
}


/// The 56px heading band every page opens with: one title, one left margin
/// (20px) and one vertical rhythm, so switching pages never shifts the title.
/// Callers append a subtitle or toolbar through `.child()`.
pub(crate) fn page_heading(title: impl Into<SharedString>) -> Div {
    h_flex()
        .w_full()
        .h(zp(56.))
        .flex_shrink_0()
        .px_5()
        .gap_3()
        .items_center()
        .child(
            div()
                .text_size(zp(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
}

/// Muted counter next to a page title, e.g. "132 processes".
pub(crate) fn page_subtitle(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(zp(12.))
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// A simple column header band shared by the list pages, matching the
/// task-manager table look: left-aligned labels, thin bottom border.
///
/// A width of `0.0` lets that column absorb the remaining space, so a page
/// with a detail panel beside it never pushes the window buttons out of
/// view (trap 5 in AGENTS.md).
pub(crate) fn list_header(
    theme: &Theme,
    cols: impl IntoIterator<Item = (&'static str, f32)>,
) -> impl IntoElement {
        h_flex()
            .w_full()
            .min_w_0()
            .h(zp(34.))
            .flex_shrink_0()
            .px_3()
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .children(cols.into_iter().map(|(label, w)| {
                let column = div()
                    .flex_shrink_0()
                    .text_size(zp(11.))
                    .text_color(theme.muted_foreground)
                    .child(label.to_string());
                if w <= 0.0 {
                    column.flex_1().min_w_0()
                } else {
                    column.w(zp(w))
                }
            }))
    }

    /// Background of one list row: the same alternating tint the Details table
    /// gets from `DataTable::stripe(true)`, with a blue wash for the selected
    /// row.
pub(crate) fn row_bg(theme: &Theme, row_ix: usize, selected: bool) -> Hsla {
        if selected {
            theme.blue.opacity(0.10)
        } else if row_ix % 2 == 1 {
            theme.tokens.table_even.color
        } else {
            gpui_kit::transparent_white()
        }
    }

    /// Hover tint for a list row that is not selected.
pub(crate) fn row_hover(theme: &Theme) -> Hsla {
        theme.tokens.table_hover.color
    }


    /// Expanded navigation panel opened from the hamburger, overlaying the page
    /// the way KTaskManager's sidebar does.
    const OVERLAY_IDS: [&str; 8] = [
    "overlay-processes",
    "overlay-performance",
    "overlay-apphistory",
    "overlay-startup",
    "overlay-services",
    "overlay-users",
    "overlay-connections",
    "overlay-details",
];

fn rail_overlay(this: &TaskManager, theme: &Theme, cx: &mut Context<TaskManager>) -> Option<impl IntoElement> {
        if !this.rail_expanded {
            return None;
        }
        let current = this.page;

        let row = |id: &'static str, icon: IconName, label: &str, active: bool| {
            div()
                .id(id)
                .relative()
                .h(zp(46.))
                .w_full()
                .px_3()
                .flex()
                .items_center()
                .gap_3()
                .rounded(zp(6.))
                .cursor_pointer()
                .when(active, |d| d.bg(theme.blue.opacity(0.10)))
                .hover(|d| d.bg(theme.foreground.opacity(0.05)))
                .child(
                    Icon::new(icon)
                        .size(zp(18.))
                        .text_color(if active {
                            theme.blue
                        } else {
                            theme.foreground.opacity(0.72)
                        }),
                )
                .child(
                    div()
                        .text_size(zp(13.))
                        .when(active, |d| d.font_weight(FontWeight::MEDIUM))
                        .child(label.to_string()),
                )
                .when(active, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(zp(-8.))
                            .top(zp(12.))
                            .w(zp(3.))
                            .h(zp(22.))
                            .rounded_r(zp(2.))
                            .bg(theme.blue),
                    )
                })
        };

        let mut rows: Vec<AnyElement> = Vec::new();
        for page in Page::ALL {
            let active = page == current;
            rows.push(
                row(OVERLAY_IDS[page as usize], page.icon(), page.label(), active)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.rail_expanded = false;
                            this.select_page(page, cx);
                        }),
                    )
                    .into_any_element(),
            );
        }

        Some(
            div()
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("rail-catcher")
                        .absolute()
                        .inset_0()
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            this.rail_expanded = false;
                            cx.notify();
                        })),
                )
                .child(
                    v_flex()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(zp(300.))
                        .overflow_hidden()
                        .px_2()
                        .py_2()
                        .gap_0()
                        .bg(theme.popover)
                        .border_r_1()
                        .border_color(theme.border)
                        .shadow_lg()
                        .with_animation(
                            "rail-panel",
                            Animation::new(std::time::Duration::from_millis(180))
                                .with_easing(|t| 1.0 - (1.0 - t).powi(3)),
                            |el, delta| {
                                el.w(zp(300.0 * delta))
                                    .opacity(0.35 + 0.65 * delta)
                            },
                        )
                        .child(
                            h_flex()
                                .h(zp(44.))
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .id("overlay-toggle")
                                        .size(zp(34.))
                                        .rounded(zp(7.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|d| d.bg(theme.foreground.opacity(0.06)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.rail_expanded = false;
                                                cx.notify();
                                            }),
                                        )
                                        .child(
                                            Icon::new(IconName::Menu)
                                                .size(zp(17.))
                                                .text_color(theme.foreground.opacity(0.72)),
                                        ),
                                ),
                        )
                        .children(rows)
                        .child(div().flex_1())
                        .child(div().h(zp(1.)).mx_3().bg(theme.border))
                        .child(div().h(zp(4.)))
                        .child(
                            row("overlay-new-task", IconName::Plus, i18n::tr("Run new task"), false).on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.rail_expanded = false;
                                    this.open_run_dialog(window, cx);
                                }),
                            ),
                        )
                        .child(
                            row(
                                "overlay-settings",
                                IconName::Settings,
                                i18n::tr("Settings"),
                                current == Page::Settings,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.rail_expanded = false;
                                    this.select_page(Page::Settings, cx);
                                }),
                            ),
                        ),
                ),
        )
    }

impl Render for TaskManager {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.localize_tables(cx);
        let theme = cx.theme().clone();
        let page = match self.page {
            Page::Processes => self.render_processes(window, cx).into_any_element(),
            Page::Performance => self.render_performance(window, cx).into_any_element(),
            Page::AppHistory => self.render_app_history(window, cx).into_any_element(),
            Page::Startup => self.render_startup(window, cx).into_any_element(),
            Page::Services => self.render_services(window, cx).into_any_element(),
            Page::Users => self.render_users(window, cx).into_any_element(),
            Page::Connections => self.render_connections(window, cx).into_any_element(),
            Page::Details => self.render_details(window, cx).into_any_element(),
            Page::Settings => self.render_settings(window, cx).into_any_element(),
        };

        let root = div()
            .id("root")
            .key_context("TaskManager")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &crate::Refresh, _, cx| this.refresh_now(cx)))
            .on_action(cx.listener(|this, _: &crate::FocusSearch, window, cx| {
                let handle = this.search.read(cx).focus_handle(cx);
                window.focus(&handle, cx);
                cx.notify();
            }))
            .on_action(
                cx.listener(|this, _: &crate::NewTask, window, cx| this.open_run_dialog(window, cx)),
            )
            .on_action(cx.listener(|this, _: &crate::EndTask, window, cx| {
                eprintln!("[rtm] EndTask action fired");
                // Delete belongs to the search box while it has focus.
                if !this.search.read(cx).focus_handle(cx).is_focused(window) {
                    this.end_task(cx);
                } else {
                    eprintln!("[rtm] EndTask suppressed: search focused");
                }
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.background.opacity(if self.settings.backdrop == 0 {
                1.0
            } else {
                0.72
            }))
            .text_color(theme.foreground)
            .text_size(zp(13.))
            .font_weight(FontWeight(self.settings.font_weight))
            .child(self.render_titlebar(&theme, window, cx))
            .child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .items_stretch()
                    .child(self.render_rail(&theme, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .bg(theme.tokens.table.opacity(if self.settings.backdrop == 0 {
                                1.0
                            } else {
                                0.82
                            }))
                            .child(page),
                    )
                    .children(rail_overlay(self, &theme, cx)),
            )
            .children(self.render_toast(&theme))
            .children(self.render_run_dialog(&theme, cx))
            .children(self.render_about(&theme, cx));
        root
    }
}
