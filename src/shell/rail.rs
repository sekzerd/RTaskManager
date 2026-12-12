//! Icon-only navigation rail, plus the flyout panel the hamburger opens.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Theme, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_kit::{Animation, AnimationExt};

use crate::app::{Page, TaskManager};
use crate::i18n;
use crate::z::zp;

impl TaskManager {
    pub(crate) fn render_rail(&self, theme: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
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
                        .child(Icon::new(page.icon()).size(zp(17.)).text_color(if active {
                            theme.blue
                        } else {
                            theme.foreground.opacity(0.62)
                        })),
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
                            .when(self.rail_expanded, |d| d.bg(theme.foreground.opacity(0.06)))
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
                            .child(Icon::new(IconName::Settings).size(zp(17.)).text_color(
                                if current == Page::Settings {
                                    theme.blue
                                } else {
                                    theme.foreground.opacity(0.62)
                                },
                            )),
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

pub(crate) fn rail_overlay(
    this: &TaskManager,
    theme: &Theme,
    cx: &mut Context<TaskManager>,
) -> Option<impl IntoElement> {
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
            .child(Icon::new(icon).size(zp(18.)).text_color(if active {
                theme.blue
            } else {
                theme.foreground.opacity(0.72)
            }))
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
            row(
                OVERLAY_IDS[page as usize],
                page.icon(),
                page.label(),
                active,
            )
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
            .child(div().id("rail-catcher").absolute().inset_0().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.rail_expanded = false;
                    cx.notify();
                }),
            ))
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
                        |el, delta| el.w(zp(300.0 * delta)).opacity(0.35 + 0.65 * delta),
                    )
                    .child(
                        h_flex().h(zp(44.)).items_center().gap_2().child(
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
                        row(
                            "overlay-new-task",
                            IconName::Plus,
                            i18n::tr("Run new task"),
                            false,
                        )
                        .on_mouse_down(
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
