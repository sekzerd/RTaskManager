//! Services page — KTaskManager-style table: 名称 / PID / 描述 / 状态, with a
//! start or stop action per row.

use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::win::ServiceItem;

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
        let header = crate::app::list_header(
            &theme,
            &[("名称", 300.), ("PID", 90.), ("描述", 520.), ("状态", 160.)],
        );

        v_flex()
            .size_full()
            .min_h_0()
            .child(header)
            .child(
                v_flex()
                    .id("services-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .when(services.is_empty(), |this| {
                        this.child(
                            div()
                                .p_6()
                                .text_color(theme.muted_foreground)
                                .child("无法枚举服务（可能需要管理员权限）"),
                        )
                    })
                    .children(services.into_iter().map(|service| {
                        let running = service.running;
                        let name = service.name.clone();
                        h_flex()
                            .h(px(44.))
                            .items_center()
                            .gap_2()
                            .border_b_1()
                            .border_color(theme.border.opacity(0.5))
                            .child(
                                h_flex()
                                    .w(px(300.))
                                    .flex_shrink_0()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        Icon::new(IconName::Settings2)
                                            .size(px(15.))
                                            .text_color(if running {
                                                theme.green
                                            } else {
                                                theme.muted_foreground
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .child(name.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(90.))
                                    .flex_shrink_0()
                                    .text_size(px(12.))
                                    .text_color(theme.muted_foreground)
                                    .child(if service.pid > 0 {
                                        service.pid.to_string()
                                    } else {
                                        "-".to_string()
                                    }),
                            )
                            .child(
                                div()
                                    .w(px(520.))
                                    .flex_shrink_0()
                                    .text_size(px(12.))
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(if service.display.is_empty() {
                                        service.name.clone()
                                    } else {
                                        service.display.clone()
                                    }),
                            )
                            .child(
                                h_flex()
                                    .w(px(160.))
                                    .flex_shrink_0()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(if running {
                                                theme.green
                                            } else {
                                                theme.muted_foreground
                                            })
                                            .child(service.status.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.))
                                            .text_color(theme.muted_foreground)
                                            .child(service.start_type.clone()),
                                    ),
                            )
                            .child(
                                Button::new(SharedString::from(format!("svc-{name}")))
                                    .ghost()
                                    .compact()
                                    .label(if running { "停止" } else { "启动" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.control_service(name.clone(), running, cx)
                                    })),
                            )
                    })),
            )
    }

    fn control_service(&mut self, name: String, running: bool, cx: &mut Context<Self>) {
        match crate::win::service_control(&name, !running) {
            Ok(()) => {
                self.toast(
                    format!("{} {}", if running { "正在停止" } else { "正在启动" }, name),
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
