//! Services page — name / PID / description / status, zebra-striped rows and a
//! detail card for the selected service with its start or stop action.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    button::{Button, ButtonVariants as _},
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{Page, TaskManager};
use crate::ui::{list_header, page_heading, row_bg, row_hover};
use crate::i18n;
use crate::z::zp;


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
        let services = self.services.clone();
        let selected_key = self.selected_service.clone();
        let weak = cx.entity().downgrade();
        let header = list_header(
            &theme,
            [
                (i18n::tr("Name"), 175.),
                (i18n::tr("PID"), 50.),
                (i18n::tr("Description"), 0.),
                (i18n::tr("Status"), 105.),
                (i18n::tr("Group"), 78.),
            ],
        );

        let rows: Vec<AnyElement> = services.iter().enumerate().map(|(ix, service)| {
            let running = service.running;
            let name = service.name.clone();
            let select_key = name.clone();
            let menu_name = name.clone();
            let menu_pid = service.pid;
            let menu_app = weak.clone();
            let selected = selected_key.as_deref() == Some(name.as_str());
            h_flex()
                .id(SharedString::from(format!("service-row-{ix}")))
                .h(zp(32.))
                .flex_shrink_0()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .bg(row_bg(&theme, ix, selected))
                .border_b_1()
                .border_color(theme.border.opacity(0.4))
                .hover(|this| {
                    if selected {
                        this
                    } else {
                        this.bg(row_hover(&theme))
                    }
                })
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
                .child(
                    h_flex()
                        .w(zp(175.))
                        .flex_shrink_0()
                        .gap_3()
                        .items_center()
                        .child(
                            Icon::new(IconName::Settings2)
                                .size(zp(15.))
                                .text_color(if running {
                                    theme.green
                                } else {
                                    theme.muted_foreground
                                }),
                        )
                        .child(
                            div()
                                .text_size(zp(12.5))
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(name.clone()),
                        ),
                )
                .child(
                    div()
                        .w(zp(50.))
                        .flex_shrink_0()
                        .text_size(zp(12.))
                        .text_color(theme.muted_foreground)
                        .child(if service.pid > 0 {
                            service.pid.to_string()
                        } else {
                            "-".to_string()
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(zp(12.))
                        .text_color(theme.muted_foreground)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(if service.description.is_empty() {
                            service.display.clone()
                        } else {
                            service.description.clone()
                        }),
                )
                .child(
                    v_flex()
                        .w(zp(105.))
                        .flex_shrink_0()
                        .gap_0()
                        .child(
                            div()
                                .text_size(zp(12.))
                                .text_color(if running {
                                    theme.green
                                } else {
                                    theme.muted_foreground
                                })
                                .child(i18n::tr_owned(&service.status)),
                        )
                        .child(
                            div()
                                .text_size(zp(10.5))
                                .text_color(theme.muted_foreground)
                                .child(i18n::tr_owned(&service.start_type)),
                        ),
                )
                .child(
                    div()
                        .w(zp(78.))
                        .flex_shrink_0()
                        .text_size(zp(11.))
                        .text_color(theme.muted_foreground)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(service.group.clone()),
                )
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
                            this.control_service(name.clone(), running, cx)
                        })),
                )
        })
        .map(|el| el.into_any_element())
        .collect();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(page_heading(i18n::tr("Services")))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(header)
                    .child(
                        v_flex()
                            .id("services-list")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_y_scroll()
                            .bg(theme.tokens.table)
                            .px_3()
                            .when(services.is_empty(), |this| {
                                this.child(
                                    div()
                                        .p_6()
                                        .text_color(theme.muted_foreground)
                                        .child(i18n::tr(
                                            "Unable to enumerate services (administrator rights may be required)",
                                        )),
                                )
                            })
                            .children(rows),
                    ),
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
            self.toast(
                i18n::tr("This process does not host a service"),
                true,
                cx,
            );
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
        self.toast(
            format!("{} {name}", i18n::tr("Restarting")),
            false,
            cx,
        );
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(900))
                .await;
            let _ = crate::win::service_control(&name, true);
            let _ = this.update(cx, |this, cx| this.reload_services(cx));
        })
        .detach();
    }

    fn control_service(&mut self, name: String, running: bool, cx: &mut Context<Self>) {
        match crate::win::service_control(&name, !running) {
            Ok(()) => {
                self.toast(
                    format!(
                        "{} {name}",
                        i18n::tr(if running { "Stopping" } else { "Starting" })
                    ),
                    false,
                    cx,
                );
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
#[derive(Clone, Copy)]
enum ServiceAction {
    Start,
    Stop,
    Restart,
    OpenConsole,
    GoToDetails,
    SearchOnline,
    CopyName,
}

fn service_menu(
    menu: PopupMenu,
    name: String,
    running: bool,
    pid: u32,
    app: Option<WeakEntity<TaskManager>>,
) -> PopupMenu {
    let item = |key: &'static str, action: ServiceAction| {
        let name = name.clone();
        let app = app.clone();
        PopupMenuItem::new(i18n::tr(key)).on_click(move |_, _, cx: &mut App| {
            if let Some(app) = app.as_ref().and_then(|weak| weak.upgrade()) {
                let name = name.clone();
                app.update(cx, |this, cx| match action {
                    ServiceAction::Start => {
                        let running = false;
                        this.control_service(name.clone(), running, cx)
                    }
                    ServiceAction::Stop => {
                        let running = true;
                        this.control_service(name.clone(), running, cx)
                    }
                    ServiceAction::Restart => this.restart_service(name.clone(), cx),
                    ServiceAction::OpenConsole => {
                        let _ = std::process::Command::new("mmc.exe")
                            .arg("services.msc")
                            .spawn();
                    }
                    ServiceAction::GoToDetails => this.go_to_pid(pid, cx),
                    ServiceAction::SearchOnline => {
                        let _ = crate::win::search_online(&name);
                    }
                    ServiceAction::CopyName => {
                        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(name.clone()))
                    }
                });
            }
        })
    };

    let stop = if running { "Stop" } else { "Start" };
    let mut menu = menu.item(item(stop, if running { ServiceAction::Stop } else { ServiceAction::Start }));
    if running {
        menu = menu.item(item("Restart", ServiceAction::Restart));
    }
    menu.separator()
        .item(item("Open Services", ServiceAction::OpenConsole))
        .item(item("Go to details", ServiceAction::GoToDetails))
        .separator()
        .item(item("Search online", ServiceAction::SearchOnline))
        .item(item("Copy name", ServiceAction::CopyName))
}
