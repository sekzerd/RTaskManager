//! Services page — KTaskManager-style table: name / PID / description / status,
//! with a start or stop action per row.

use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;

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
            [
                (i18n::tr("Name"), 240.),
                (i18n::tr("PID"), 70.),
                (i18n::tr("Description"), 360.),
                (i18n::tr("Status"), 140.),
                (i18n::tr("Group"), 130.),
            ],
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
                                .child(i18n::tr(
                                    "Unable to enumerate services (administrator rights may be required)",
                                )),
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
                                    .w(px(240.))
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
                                    .w(px(70.))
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
                                    .w(px(360.))
                                    .flex_shrink_0()
                                    .text_size(px(12.))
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
                                    .w(px(140.))
                                    .flex_shrink_0()
                                    .gap_0()
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(if running {
                                                theme.green
                                            } else {
                                                theme.muted_foreground
                                            })
                                            .child(i18n::tr_owned(&service.status)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .text_color(theme.muted_foreground)
                                            .child(i18n::tr_owned(&service.start_type)),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(130.))
                                    .flex_shrink_0()
                                    .text_size(px(11.))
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
                    })),
            )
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
