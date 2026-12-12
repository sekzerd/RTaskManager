//! Services page — name / PID / description / status, zebra-striped rows and a
//! right-click menu with the start, stop and restart actions.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _,
    button::{Button, ButtonVariants as _},
    menu::{ContextMenuExt as _, PopupMenu},
    v_flex,
};
use gpui_kit::*;

use crate::app::{Page, TaskManager};
use crate::i18n;
use crate::pages::list::{
    ListColumn, list_header, list_page, list_row, menu_item, muted_cell, name_cell, order_cells,
};
use crate::ui::page_heading;
use crate::z::zp;

pub(crate) const TABLE: &str = "services";

pub(crate) const COLUMNS: &[ListColumn] = &[
    ListColumn::new("name", "Name", 175., false),
    ListColumn::new("pid", "PID", 50., false),
    ListColumn::new("description", "Description", 0., false),
    ListColumn::new("status", "Status", 105., false),
    ListColumn::new("group", "Group", 78., false),
];

impl TaskManager {
    pub(crate) fn reload_services(&mut self, cx: &mut Context<Self>) {
        self.services = crate::win::list_services();
        cx.notify();
    }

    pub(crate) fn render_services(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let order = self.column_order(TABLE);
        let sort = self.column_sort(TABLE);
        let selected_key = self.selected_service.clone();
        let weak = cx.entity().downgrade();
        let app = Some(weak.clone());
        let header = list_header(&theme, TABLE, COLUMNS, &order, sort.clone(), &app);

        let mut services = self.services.clone();
        if let Some((key, descending)) = &sort {
            services.sort_by(|a, b| {
                let ord = match key.as_str() {
                    "pid" => a.pid.cmp(&b.pid),
                    "description" => a
                        .description
                        .to_lowercase()
                        .cmp(&b.description.to_lowercase()),
                    "status" => a.status.cmp(&b.status),
                    "group" => a.group.to_lowercase().cmp(&b.group.to_lowercase()),
                    _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                };
                if *descending { ord.reverse() } else { ord }
            });
        }

        let rows: Vec<AnyElement> = services
            .iter()
            .enumerate()
            .map(|(ix, service)| {
                let running = service.running;
                let name = service.name.clone();
                let select_key = name.clone();
                let menu_name = name.clone();
                let menu_pid = service.pid;
                let menu_app = weak.clone();
                let selected = selected_key.as_deref() == Some(name.as_str());
                let status_color = if running {
                    theme.green
                } else {
                    theme.muted_foreground
                };

                let cells: Vec<(&'static str, AnyElement)> = vec![
                    (
                        "name",
                        name_cell(
                            IconName::Settings2,
                            if running {
                                theme.green
                            } else {
                                theme.muted_foreground
                            },
                            15.,
                            175.,
                            12.5,
                            name.clone(),
                        )
                        .into_any_element(),
                    ),
                    (
                        "pid",
                        muted_cell(
                            &theme,
                            if service.pid > 0 {
                                service.pid.to_string()
                            } else {
                                "-".to_string()
                            },
                            50.,
                        )
                        .into_any_element(),
                    ),
                    (
                        "description",
                        muted_cell(
                            &theme,
                            if service.description.is_empty() {
                                service.display.clone()
                            } else {
                                service.description.clone()
                            },
                            0.,
                        )
                        .into_any_element(),
                    ),
                    (
                        "status",
                        v_flex()
                            .w(zp(105.))
                            .flex_shrink_0()
                            .gap_0()
                            .child(
                                div()
                                    .text_size(zp(12.))
                                    .text_color(status_color)
                                    .child(i18n::tr_owned(&service.status)),
                            )
                            .child(
                                div()
                                    .text_size(zp(10.5))
                                    .text_color(theme.muted_foreground)
                                    .child(i18n::tr_owned(&service.start_type)),
                            )
                            .into_any_element(),
                    ),
                    (
                        "group",
                        div()
                            .w(zp(78.))
                            .flex_shrink_0()
                            .text_size(zp(11.))
                            .text_color(theme.muted_foreground)
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(service.group.clone())
                            .into_any_element(),
                    ),
                ];

                list_row(
                    &theme,
                    SharedString::from(format!("service-row-{ix}")),
                    32.,
                    ix,
                    selected,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_service = Some(select_key.clone());
                        cx.notify();
                    }),
                )
                .context_menu(move |menu, _, _| {
                    service_menu(menu, menu_name.clone(), running, menu_pid, Some(menu_app.clone()))
                })
                .children(order_cells(&order, cells))
                .child(
                    Button::new(SharedString::from(format!("svc-{name}")))
                        .ghost()
                        .compact()
                        .label(if running {
                            i18n::tr("Stop")
                        } else {
                            i18n::tr("Start")
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.control_service(name.clone(), !running, cx)
                        })),
                )
                .into_any_element()
            })
            .collect();

        list_page(
            &theme,
            page_heading(i18n::tr("Services")),
            header,
            "services-list",
            services
                .is_empty()
                .then_some("Unable to enumerate services (administrator rights may be required)"),
            rows,
        )
    }

    /// Jump to the Details page filtered on the PID hosting a service.
    pub(crate) fn go_to_pid(&mut self, pid: u32, cx: &mut Context<Self>) {
        if pid == 0 {
            self.toast(i18n::tr("The service is not running"), true, cx);
            return;
        }
        self.page = Page::Details;
        self.search_query = pid.to_string();
        self.sync_detail_rows(cx);
        cx.notify();
    }

    /// Jump from a process row's menu to the service that process hosts.
    /// Selection is keyed by service name, so it survives the reload.
    pub(crate) fn go_to_service(&mut self, pids: &[u32], cx: &mut Context<Self>) {
        let name = self
            .services
            .iter()
            .find(|service| service.pid != 0 && pids.contains(&service.pid))
            .map(|service| service.name.clone());
        let Some(name) = name else {
            self.toast(i18n::tr("This process does not host a service"), true, cx);
            return;
        };
        self.selected_service = Some(name);
        self.select_page(Page::Services, cx);
    }

    fn restart_service(&mut self, name: String, cx: &mut Context<Self>) {
        if let Err(error) = crate::win::service_control(&name, false) {
            self.toast(error, true, cx);
            return;
        }
        self.toast(format!("{} {name}", i18n::tr("Restarting")), false, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(900))
                .await;
            let _ = crate::win::service_control(&name, true);
            let _ = this.update(cx, |this, cx| this.reload_services(cx));
        })
        .detach();
    }

    /// Start (`start == true`) or stop one service, then refresh the list.
    fn control_service(&mut self, name: String, start: bool, cx: &mut Context<Self>) {
        match crate::win::service_control(&name, start) {
            Ok(()) => {
                let key = if start { "Starting" } else { "Stopping" };
                self.toast(format!("{} {name}", i18n::tr(key)), false, cx);
                cx.spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(700))
                        .await;
                    let _ = this.update(cx, |this, cx| this.reload_services(cx));
                })
                .detach();
            }
            Err(e) => self.toast(e, true, cx),
        }
    }
}

/// Windows 11's service context menu: start/stop/restart, open the services
/// console, jump to the hosting process's details, and shell actions.
fn service_menu(
    menu: PopupMenu,
    name: String,
    running: bool,
    pid: u32,
    app: Option<WeakEntity<TaskManager>>,
) -> PopupMenu {
    let start_stop = if running {
        let name = name.clone();
        menu_item("Stop", &app, move |this, cx| {
            this.control_service(name.clone(), false, cx)
        })
    } else {
        let name = name.clone();
        menu_item("Start", &app, move |this, cx| {
            this.control_service(name.clone(), true, cx)
        })
    };

    let mut menu = menu.item(start_stop);
    if running {
        let restart = name.clone();
        menu = menu.item(menu_item("Restart", &app, move |this, cx| {
            this.restart_service(restart.clone(), cx)
        }));
    }
    let details = name.clone();
    menu.separator()
        .item(menu_item("Open Services", &app, |_, _| {
            let _ = std::process::Command::new("mmc.exe")
                .arg("services.msc")
                .spawn();
        }))
        .item(menu_item("Go to details", &app, move |this, cx| {
            this.go_to_pid(pid, cx)
        }))
        .separator()
        .item(menu_item("Search online", &app, move |_, _| {
            let _ = crate::win::search_online(&details);
        }))
        .item(crate::pages::list::copy_item("Copy name", name))
}
