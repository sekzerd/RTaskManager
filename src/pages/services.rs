//! Services page — name / PID / description / status, zebra-striped rows and a
//! detail card for the selected service with its start or stop action.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    button::{Button, ButtonVariants as _},
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{row_bg, row_hover, TaskManager};
use crate::i18n;
use crate::pages::card;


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
        let selected_service = selected_key
            .as_deref()
            .and_then(|key| services.iter().find(|service| service.name == key));
        let header = crate::app::list_header(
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
            let selected = selected_key.as_deref() == Some(name.as_str());
            h_flex()
                .id(SharedString::from(format!("service-row-{ix}")))
                .h(px(32.))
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
                .child(
                    h_flex()
                        .w(px(175.))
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
                        .w(px(50.))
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
                        .flex_1()
                        .min_w_0()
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
                        .w(px(105.))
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
                        .w(px(78.))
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
        })
        .map(|el| el.into_any_element())
        .collect();

        let body = match selected_service {
            Some(service) => {
                let running = service.running;
                let name = service.name.clone();
                card::card_frame(&theme)
                    .child(card::card_header(
                        &theme,
                        Some(IconName::Settings2),
                        if service.display.is_empty() {
                            service.name.clone()
                        } else {
                            service.display.clone()
                        },
                        service.name.clone(),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Status"),
                        i18n::tr_owned(&service.status),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Startup type"),
                        i18n::tr_owned(&service.start_type),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("PID"),
                        if service.pid > 0 {
                            service.pid.to_string()
                        } else {
                            "-".to_string()
                        },
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Group"),
                        if service.group.is_empty() {
                            "-".to_string()
                        } else {
                            service.group.clone()
                        },
                    ))
                    .when(!service.description.is_empty(), |this| {
                        this.child(card::field_block(
                            &theme,
                            i18n::tr("Description"),
                            service.description.clone(),
                        ))
                    })
                    .child(
                        Button::new(SharedString::from(format!("svc-card-{name}")))
                            .label(if running {
                                i18n::tr("Stop")
                            } else {
                                i18n::tr("Start")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.control_service(name.clone(), running, cx)
                            })),
                    )
                    .into_any_element()
            }
            None => card::empty_panel(&theme).into_any_element(),
        };

        h_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            // `h_flex()` centres its children vertically; the table column and
            // the detail panel must stretch to the full height instead.
            .items_stretch()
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
            .child(card::side_panel(&theme, body))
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
