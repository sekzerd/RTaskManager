//! Overlays: the toast, the "Run new task" dialog and the About dialog with
//! its update check.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, Theme,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::Input,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_kit::{Animation, AnimationExt};

use crate::app::TaskManager;
use crate::i18n;
use crate::z::zp;

impl TaskManager {
    pub(crate) fn render_toast(&self, theme: &Theme) -> Option<impl IntoElement> {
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
                            |el, d| el.opacity(d).mt(zp(6.0 * (1.0 - d))).shadow_lg(),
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

    pub(crate) fn render_run_dialog(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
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

    pub(crate) fn render_confirm(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let dialog = self.confirm.as_ref()?;
        Some(
            div()
                .id("confirm-overlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(hsla(0.0, 0.0, 0.0, 0.32))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    v_flex()
                        .w(zp(430.))
                        .gap_4()
                        .p_5()
                        .rounded(zp(10.))
                        .bg(theme.popover)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_xl()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(Icon::new(IconName::CircleX).size(zp(16.)).text_color(theme.danger))
                                .child(
                                    div()
                                        .text_size(zp(14.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(dialog.message.clone()),
                                ),
                        )
                        .child(
                            h_flex()
                                .justify_end()
                                .gap_2()
                                .child(
                                    Button::new("confirm-cancel")
                                        .label(i18n::tr("Cancel"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new("confirm-accept")
                                        .danger()
                                        .label(i18n::tr(dialog.accept))
                                        .on_click(cx.listener(|this, _, _, cx| this.accept_confirm(cx))),
                                ),
                        ),
                ),
        )
    }

    /// Run the action of the open confirmation and close it.
    pub(crate) fn accept_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.confirm.take() else {
            return;
        };
        match dialog.action {
            crate::app::ConfirmAction::EndProcessTree { pid } => self.end_process_tree(pid, cx),
        }
        cx.notify();
    }

    pub(crate) fn render_about(
        &self,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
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
