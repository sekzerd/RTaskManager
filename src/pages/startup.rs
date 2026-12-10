//! Startup apps page — table-aligned list (name / publisher / status / location)
//! with an enable switch per entry, matching KTaskManager's layout.

use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    switch::Switch,
};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;
use crate::win::StartupItem;

impl TaskManager {
    pub(crate) fn reload_startup(&mut self, cx: &mut Context<Self>) {
        self.startup = crate::win::list_startup();
        cx.notify();
    }

    pub(crate) fn render_startup(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let items = self.startup.clone();
        let header = crate::app::list_header(
            &theme,
            [
                (i18n::tr("Name"), 420.),
                (i18n::tr("Publisher"), 240.),
                (i18n::tr("Status"), 140.),
                (i18n::tr("Location"), 520.),
            ],
        );

        v_flex()
            .size_full()
            .min_h_0()
            .child(header)
            .child(
                v_flex()
                    .id("startup-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_3()
                    .when(items.is_empty(), |this| {
                        this.child(
                            div()
                                .p_6()
                                .text_color(theme.muted_foreground)
                                .child(i18n::tr("No startup items found")),
                        )
                    })
                    .children(items.into_iter().map(|item| {
                        let StartupItem {
                            name,
                            command,
                            location,
                            enabled,
                            ..
                        } = item.clone();
                        h_flex()
                            .h(px(44.))
                            .items_center()
                            .gap_2()
                            .border_b_1()
                            .border_color(theme.border.opacity(0.5))
                            .child(
                                h_flex()
                                    .w(px(420.))
                                    .flex_shrink_0()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        Icon::new(IconName::Play)
                                            .size(px(16.))
                                            .text_color(theme.blue),
                                    )
                                    .child(div().text_size(px(13.)).child(name.clone())),
                            )
                            .child(
                                div()
                                    .w(px(240.))
                                    .flex_shrink_0()
                                    .text_size(px(12.))
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(if item.publisher.is_empty() {
                                        "-".to_string()
                                    } else {
                                        item.publisher.clone()
                                    }),
                            )
                            .child(
                                h_flex()
                                    .w(px(140.))
                                    .flex_shrink_0()
                                    .gap_2()
                                    .items_center()
                                    .child(
                                        Switch::new(SharedString::from(format!("startup-{location}-{name}")))
                                            .checked(enabled)
                                            .on_click(cx.listener(move |this, value: &bool, _, cx| {
                                                this.toggle_startup(item.clone(), *value, cx)
                                            })),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(theme.muted_foreground)
                                            .child(if enabled {
                                                i18n::tr("Enabled")
                                            } else {
                                                i18n::tr("Disabled")
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(command),
                            )
                    })),
            )
    }

    fn toggle_startup(&mut self, item: StartupItem, enabled: bool, cx: &mut Context<Self>) {
        match crate::win::set_startup_enabled(&item, enabled) {
            Ok(()) => {
                self.toast(
                    format!(
                        "{} {}",
                        i18n::tr(if enabled { "Enabled" } else { "Disabled" }),
                        item.name
                    ),
                    false,
                    cx,
                );
                self.reload_startup(cx);
            }
            Err(e) => self.toast(e, true, cx),
        }
    }
}
