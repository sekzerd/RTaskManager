//! Startup apps page — table-aligned list (name / publisher / status / command)
//! with an enable switch per entry and the Windows 11 context menu.

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, h_flex,
    menu::{ContextMenuExt as _, PopupMenu},
    switch::Switch,
};
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;
use crate::pages::list::{
    ListColumn, copy_item, list_header, list_page, list_row, menu_item, name_cell, order_cells,
};
use crate::ui::{page_heading, page_subtitle};
use crate::win::StartupItem;
use crate::z::zp;

fn startup_key(item: &StartupItem) -> String {
    format!("{}|{}", item.location, item.name)
}

pub(crate) const TABLE: &str = "startup";

pub(crate) const COLUMNS: &[ListColumn] = &[
    ListColumn::new("name", "Name", 190., false),
    ListColumn::new("publisher", "Publisher", 140., false),
    ListColumn::new("status", "Status", 96., false),
    ListColumn::new("command", "Command line", 0., false),
];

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
        let order = self.column_order(TABLE);
        let sort = self.column_sort(TABLE);
        let mut items = self.startup.clone();
        let selected_key = self.selected_startup.clone();
        let weak = cx.entity().downgrade();
        let app = Some(weak.clone());
        let header = list_header(&theme, TABLE, COLUMNS, &order, sort.clone(), &app);

        if let Some((key, descending)) = &sort {
            items.sort_by(|a, b| {
                let ord = match key.as_str() {
                    "publisher" => a.publisher.to_lowercase().cmp(&b.publisher.to_lowercase()),
                    "status" => a.enabled.cmp(&b.enabled),
                    "command" => a.command.to_lowercase().cmp(&b.command.to_lowercase()),
                    _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                };
                if *descending { ord.reverse() } else { ord }
            });
        }

        let rows: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let item = item.clone();
                let menu_item_target = item.clone();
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

                list_row(
                    &theme,
                    SharedString::from(format!("startup-row-{ix}")),
                    34.,
                    ix,
                    selected,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_startup = Some(row_key.clone());
                        cx.notify();
                    }),
                )
                .context_menu(move |menu, _, _| {
                    startup_menu(menu, menu_item_target.clone(), Some(menu_app.clone()))
                })
                .children(order_cells(
                    &order,
                    vec![
                        (
                            "name",
                            name_cell(
                                IconName::Play,
                                theme.blue,
                                16.,
                                190.,
                                13.,
                                name.clone(),
                            )
                            .into_any_element(),
                        ),
                        (
                            "publisher",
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
                                })
                                .into_any_element(),
                        ),
                        (
                            "status",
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
                                )
                                .into_any_element(),
                        ),
                        (
                            "command",
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(zp(11.5))
                                .text_color(theme.muted_foreground)
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(command)
                                .into_any_element(),
                        ),
                    ],
                ))
                .into_any_element()
            })
            .collect();

        list_page(
            &theme,
            page_heading(i18n::tr("Startup apps")).child(page_subtitle(
                &theme,
                i18n::tr_args("{} apps", &[&items.len().to_string()]),
            )),
            header,
            "startup-list",
            items.is_empty().then_some("No startup items found"),
            rows,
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
fn startup_menu(
    menu: PopupMenu,
    item: StartupItem,
    app: Option<WeakEntity<TaskManager>>,
) -> PopupMenu {
    let toggle_item = item.clone();
    let toggle = menu_item(
        if item.enabled { "Disable" } else { "Enable" },
        &app,
        move |this, cx| {
            let enabled = !toggle_item.enabled;
            this.toggle_startup(toggle_item.clone(), enabled, cx)
        },
    );
    let exe = crate::win::exe_from_command(&item.command).unwrap_or_default();
    let exe_loc = exe.clone();
    let exe_props = exe.clone();
    let name = item.name.clone();

    menu.item(toggle)
        .separator()
        .item(menu_item("Open file location", &app, move |_, _| {
            if !exe_loc.is_empty() {
                let _ = crate::win::open_file_location(&exe_loc);
            }
        }))
        .item(menu_item("Search online", &app, move |_, _| {
            let _ = crate::win::search_online(&name);
        }))
        .item(menu_item("Properties", &app, move |_, _| {
            if !exe_props.is_empty() {
                let _ = crate::win::show_properties(&exe_props);
            }
        }))
        .separator()
        .item(copy_item("Copy name", item.name.clone()))
}
