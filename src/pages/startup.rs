//! Startup apps page — table-aligned list (name / publisher / status / command)
//! with an enable switch per entry, zebra-striped rows and a detail card for
//! the selected item, matching the Details page.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    h_flex, v_flex, ActiveTheme as _, Icon,
    menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem},
    switch::Switch,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{row_bg, row_hover, TaskManager};
use crate::i18n;
use crate::win::StartupItem;
use crate::z::zp;

fn startup_key(item: &StartupItem) -> String {
    format!("{}|{}", item.location, item.name)
}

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
        let selected_key = self.selected_startup.clone();
        let weak = cx.entity().downgrade();
        let header = crate::app::list_header(
            &theme,
            [
                (i18n::tr("Name"), 190.),
                (i18n::tr("Publisher"), 140.),
                (i18n::tr("Status"), 96.),
                (i18n::tr("Command line"), 0.),
            ],
        );

        let rows: Vec<AnyElement> = items.iter().enumerate().map(|(ix, item)| {
            let item = item.clone();
            let menu_item = item.clone();
            let menu_app = weak.clone();
            let StartupItem {
                name,
                command,
                location,
                enabled,
                ..
            } = item.clone();
            let row_key = startup_key(&item);
            let selected = selected_key.as_deref() == Some(row_key.as_str());
            h_flex()
                .id(SharedString::from(format!("startup-row-{ix}")))
                .h(zp(34.))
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
                        this.selected_startup = Some(row_key.clone());
                        cx.notify();
                    }),
                )
                .context_menu(move |menu, _, _| {
                    startup_menu(menu, menu_item.clone(), Some(menu_app.clone()))
                })
                .child(
                    h_flex()
                        .w(zp(190.))
                        .flex_shrink_0()
                        .gap_3()
                        .items_center()
                        .child(
                            Icon::new(IconName::Play)
                                .size(zp(16.))
                                .text_color(theme.blue),
                        )
                        .child(
                            div()
                                .text_size(zp(13.))
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(name.clone()),
                        ),
                )
                .child(
                    div()
                        .w(zp(140.))
                        .flex_shrink_0()
                        .text_size(zp(12.))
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
                        .w(zp(96.))
                        .flex_shrink_0()
                        .gap_2()
                        .items_center()
                        .child(
                            Switch::new(SharedString::from(format!(
                                "startup-{location}-{name}"
                            )))
                            .checked(enabled)
                            .on_click(cx.listener(move |this, value: &bool, _, cx| {
                                this.toggle_startup(item.clone(), *value, cx)
                            })),
                        )
                        .child(
                            div()
                                .text_size(zp(11.5))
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
                        .text_size(zp(11.5))
                        .text_color(theme.muted_foreground)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(command),
                )
        })
        .map(|el| el.into_any_element())
        .collect();

        v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(
                        h_flex()
                            .px_6()
                            .pt_5()
                            .pb_3()
                            .gap_3()
                            .items_center()
                            .child(
                                div()
                                    .text_size(zp(22.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(i18n::tr("Startup apps")),
                            )
                            .child(
                                div()
                                    .text_size(zp(12.))
                                    .text_color(theme.muted_foreground)
                                    .child(i18n::tr_args(
                                        "{} apps",
                                        &[&items.len().to_string()],
                                    )),
                            ),
                    )
                    .child(header)
                    .child(
                        v_flex()
                            .id("startup-list")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_y_scroll()
                            .bg(theme.tokens.table)
                            .px_3()
                            .when(items.is_empty(), |this| {
                                this.child(
                                    div()
                                        .p_6()
                                        .text_color(theme.muted_foreground)
                                        .child(i18n::tr("No startup items found")),
                                )
                            })
                            .children(rows),
                    ),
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

/// Windows 11's startup-app right-click menu: enable/disable, shell actions.
fn startup_menu(menu: PopupMenu, item: StartupItem, app: Option<WeakEntity<TaskManager>>) -> PopupMenu {
    let app_item = item.clone();
    let toggle = PopupMenuItem::new(if item.enabled {
        i18n::tr("Disable")
    } else {
        i18n::tr("Enable")
    })
    .on_click(move |_, _, cx: &mut App| {
        if let Some(app) = app.as_ref().and_then(|weak| weak.upgrade()) {
            let item = app_item.clone();
            app.update(cx, |this, cx| {
                let enabled = !item.enabled;
                this.toggle_startup(item, enabled, cx)
            });
        }
    });
    let exe = crate::win::exe_from_command(&item.command).unwrap_or_default();
    let exe_loc = exe.clone();
    let name = item.name.clone();
    let exe_props = exe.clone();
    menu.item(toggle)
        .separator()
        .item(
            PopupMenuItem::new(i18n::tr("Open file location")).on_click(move |_, _, cx: &mut App| {
                if !exe_loc.is_empty() {
                    let _ = crate::win::open_file_location(&exe_loc);
                }
                let _ = cx;
            }),
        )
        .item(
            PopupMenuItem::new(i18n::tr("Search online")).on_click(move |_, _, _| {
                let _ = crate::win::search_online(&name);
            }),
        )
        .item(
            PopupMenuItem::new(i18n::tr("Properties")).on_click(move |_, _, _| {
                if !exe_props.is_empty() {
                    let _ = crate::win::show_properties(&exe_props);
                }
            }),
        )
        .separator()
        .item(
            PopupMenuItem::new(i18n::tr("Copy name")).on_click(move |_, _, cx: &mut App| {
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                    item.name.clone(),
                ));
            }),
        )
}
