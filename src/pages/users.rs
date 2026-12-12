//! Users page: interactive logon sessions with the processes they own, laid out
//! like the reference task manager (user summary row, expandable process list).

use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Icon, h_flex,
    menu::{ContextMenuExt as _, PopupMenu},
};
use gpui_kit::*;

use crate::app::TaskManager;
use crate::format;
use crate::i18n;
use crate::pages::list::{
    ListColumn, cell, list_header, list_page, list_row, menu_item, muted_cell, order_cells,
};
use crate::sampler::ProcRow;
use crate::ui::{page_heading, page_subtitle, row_bg};
use crate::win::SessionInfo;
use crate::z::zp;

pub(crate) const TABLE: &str = "users";

pub(crate) const COLUMNS: &[ListColumn] = &[
    ListColumn::new("user", "User", 0., false),
    ListColumn::new("status", "Status", 100., false),
    ListColumn::new("cpu", "CPU", 70., true),
    ListColumn::new("memory", "Memory", 82., true),
    ListColumn::new("disk", "Disk", 78., true),
    ListColumn::new("network", "Network", 68., true),
];

/// Column widths of the user rows; the child process rows reuse them so both
/// halves of the list stay aligned.
const WIDTHS: [f32; 5] = [100., 70., 82., 78., 68.];

struct UserGroup {
    user: String,
    session: Option<SessionInfo>,
    procs: Vec<ProcRow>,
    cpu: f32,
    mem: u64,
    disk: u64,
}

impl TaskManager {
    pub(crate) fn reload_sessions(&mut self, cx: &mut Context<Self>) {
        self.sessions = crate::win::list_sessions();
        cx.notify();
    }

    fn user_groups(&self) -> Vec<UserGroup> {
        let mut groups: std::collections::HashMap<String, Vec<ProcRow>> =
            std::collections::HashMap::new();
        // Interactive sessions own a user name; session 0 (services) has none, so
        // grouping by the session user keeps system services out of this page.
        let interactive: std::collections::HashSet<String> = self
            .sessions
            .iter()
            .filter(|s| !s.user.is_empty())
            .map(|s| s.user.to_lowercase())
            .collect();
        let filter = !interactive.is_empty();
        for proc in &self.snap.procs {
            if proc.user.is_empty() {
                continue;
            }
            if filter && !interactive.contains(&proc.user.to_lowercase()) {
                continue;
            }
            groups
                .entry(proc.user.clone())
                .or_default()
                .push(proc.clone());
        }

        let mut out: Vec<UserGroup> = groups
            .into_iter()
            .map(|(user, procs)| {
                let cpu = procs.iter().map(|p| p.cpu).sum();
                let mem = procs.iter().map(|p| p.mem).sum();
                let disk = procs.iter().map(|p| p.disk_total()).sum();
                let session = self
                    .sessions
                    .iter()
                    .find(|s| s.user.eq_ignore_ascii_case(&user))
                    .cloned();
                UserGroup {
                    user,
                    session,
                    procs,
                    cpu,
                    mem,
                    disk,
                }
            })
            .collect();
        out.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        out
    }

    pub(crate) fn render_users(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme().clone();
        let order = self.column_order(TABLE);
        let sort = self.column_sort(TABLE);
        let mut groups = self.user_groups();
        let collapsed = self.users_collapsed.clone();
        let icons = self.icons.clone();
        let selected_user = self.selected_user.clone();
        let weak = cx.entity().downgrade();
        let own_session = crate::win::current_session_id();
        let total: usize = groups.iter().map(|g| g.procs.len()).sum();
        let app = Some(weak.clone());
        let header = list_header(&theme, TABLE, COLUMNS, &order, sort.clone(), &app);

        if let Some((key, descending)) = &sort {
            groups.sort_by(|a, b| {
                let ord = match key.as_str() {
                    "status" => a
                        .session
                        .as_ref()
                        .map(|s| s.state.as_str())
                        .unwrap_or("")
                        .cmp(b.session.as_ref().map(|s| s.state.as_str()).unwrap_or("")),
                    "cpu" => a.cpu.total_cmp(&b.cpu),
                    "memory" => a.mem.cmp(&b.mem),
                    "disk" => a.disk.cmp(&b.disk),
                    _ => a.user.to_lowercase().cmp(&b.user.to_lowercase()),
                };
                if *descending { ord.reverse() } else { ord }
            });
            // The child rows follow the same column, so expanding a user shows
            // its processes in the order the header promises.
            let desc = *descending;
            for group in &mut groups {
                match key.as_str() {
                    "cpu" => group.procs.sort_by(|a, b| {
                        if desc { b.cpu.total_cmp(&a.cpu) } else { a.cpu.total_cmp(&b.cpu) }
                    }),
                    "memory" => group.procs.sort_by(|a, b| {
                        if desc { b.mem.cmp(&a.mem) } else { a.mem.cmp(&b.mem) }
                    }),
                    "disk" => group.procs.sort_by(|a, b| {
                        if desc {
                            b.disk_total().cmp(&a.disk_total())
                        } else {
                            a.disk_total().cmp(&b.disk_total())
                        }
                    }),
                    "user" => group.procs.sort_by(|a, b| {
                        if desc {
                            b.name.to_lowercase().cmp(&a.name.to_lowercase())
                        } else {
                            a.name.to_lowercase().cmp(&b.name.to_lowercase())
                        }
                    }),
                    _ => {}
                }
            }
        }

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut row_ix = 0usize;
        for group in &groups {
            let key = group.user.clone();
            let open = !collapsed.contains(&key);
            let status = group
                .session
                .as_ref()
                .map(|s| i18n::tr_owned(&s.state))
                .unwrap_or_else(|| i18n::tr("Active").to_string());
            let client = group
                .session
                .as_ref()
                .map(|s| s.client.clone())
                .unwrap_or_default();
            let session_id = group
                .session
                .as_ref()
                .map(|s| s.id.to_string())
                .unwrap_or_default();
            let key_for_click = key.clone();
            let key_for_toggle = key.clone();
            let selected = selected_user.as_deref() == Some(key.as_str());
            let menu_user = group.user.clone();
            let menu_session = group.session.as_ref().map(|s| s.id).unwrap_or(0);
            let menu_app = weak.clone();
            let cpu = group.cpu;

            rows.push(
                list_row(
                    &theme,
                    SharedString::from(format!("user-{key}")),
                    36.,
                    row_ix,
                    selected,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.selected_user = Some(key_for_click.clone());
                        cx.notify();
                    }),
                )
                .context_menu(move |menu, _, _| {
                    user_menu(
                        menu,
                        menu_user.clone(),
                        menu_session,
                        own_session,
                        Some(menu_app.clone()),
                    )
                })
                .children(order_cells(
                    &order,
                    {
                        let user_cell = h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_2()
                        .items_center()
                        .child(
                            // Only the chevron collapses the group; clicking
                            // anywhere else just selects the user, so the row
                            // stays readable with the list open.
                            div()
                                .id(SharedString::from(format!("user-toggle-{key}")))
                                .size(zp(16.))
                                .flex_shrink_0()
                                .rounded(zp(3.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|d| d.bg(theme.foreground.opacity(0.08)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if !this.users_collapsed.remove(&key_for_toggle) {
                                            this.users_collapsed.insert(key_for_toggle.clone());
                                        }
                                        cx.notify();
                                    }),
                                )
                                .child(
                                    Icon::new(if open {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(zp(15.))
                                    .text_color(theme.muted_foreground),
                                ),
                        )
                        .child(
                            Icon::new(IconName::CircleUser)
                                .size(zp(20.))
                                .text_color(theme.blue),
                        )
                        .child(
                            div()
                                .text_size(zp(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{} ({})", group.user, group.procs.len())),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(zp(11.))
                                .text_color(theme.muted_foreground)
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(if client.is_empty() {
                                    format!("Session {session_id}")
                                } else {
                                    format!("Session {session_id} · {client}")
                                }),
                        )
                        .into_any_element();
                        vec![
                            ("user", user_cell),
                            ("status", muted_cell(&theme, status, WIDTHS[0]).into_any_element()),
                        (
                            "cpu",
                            cell(format::percent(cpu), WIDTHS[1])
                                .text_color(if cpu >= 15.0 {
                                    theme.warning
                                } else {
                                    theme.foreground
                                })
                                .into_any_element(),
                        ),
                        (
                            "memory",
                            cell(format::bytes_compact(group.mem), WIDTHS[2]).into_any_element(),
                        ),
                        (
                            "disk",
                            muted_cell(&theme, format::rate_or_zero(group.disk), WIDTHS[3])
                                .into_any_element(),
                        ),
                        (
                            "network",
                            muted_cell(&theme, "—", WIDTHS[4]).into_any_element(),
                        ),
                        ]
                    },
                ))
                .into_any_element(),
            );
            row_ix += 1;

            if open {
                for proc in &group.procs {
                    rows.push(
                        self.user_proc_row(proc, &theme, &icons, &order, row_ix)
                            .into_any_element(),
                    );
                    row_ix += 1;
                }
            }
        }

        list_page(
            &theme,
            page_heading(i18n::tr("Users")).child(page_subtitle(
                &theme,
                i18n::tr_args("{} processes", &[&total.to_string()]),
            )),
            header,
            "users-list",
            rows.is_empty().then_some("No interactive user sessions"),
            rows,
        )
    }

    fn user_proc_row(
        &self,
        proc: &ProcRow,
        theme: &gpui_kit::component::Theme,
        icons: &std::collections::HashMap<String, std::sync::Arc<RenderImage>>,
        order: &[String],
        row_ix: usize,
    ) -> impl IntoElement {
        let icon = icons
            .get(&proc.exe.to_lowercase())
            .map(|image| {
                img(ImageSource::Render(image.clone()))
                    .w(zp(16.))
                    .h(zp(16.))
                    .flex_shrink_0()
                    .into_any_element()
            })
            .unwrap_or_else(|| {
                div()
                    .w(zp(16.))
                    .h(zp(16.))
                    .flex_shrink_0()
                    .into_any_element()
            });
        h_flex()
            .h(zp(28.))
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .bg(row_bg(theme, row_ix, false))
            .border_b_1()
            .border_color(theme.border.opacity(0.25))
            .children(order_cells(
                order,
                vec![
                    (
                        "user",
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .pl_7()
                            .gap_2()
                            .items_center()
                            .child(icon)
                            .child(
                                div()
                                    .text_size(zp(12.5))
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(crate::sampler::strip_exe_suffix(&proc.name)),
                            )
                            .into_any_element(),
                    ),
                    (
                        "status",
                        muted_cell(
                            theme,
                            if proc.efficiency {
                                i18n::tr("Efficiency mode").to_string()
                            } else {
                                String::new()
                            },
                            WIDTHS[0],
                        )
                        .into_any_element(),
                    ),
                    (
                        "cpu",
                        cell(format::percent(proc.cpu), WIDTHS[1]).into_any_element(),
                    ),
                    (
                        "memory",
                        cell(format::bytes_compact(proc.mem), WIDTHS[2]).into_any_element(),
                    ),
                    (
                        "disk",
                        muted_cell(theme, format::rate_or_zero(proc.disk_total()), WIDTHS[3])
                            .into_any_element(),
                    ),
                    (
                        "network",
                        muted_cell(theme, "—", WIDTHS[4]).into_any_element(),
                    ),
                ],
            ))
    }
}

/// Windows 11's Users context menu: expand/collapse, disconnect, sign off,
/// copy the account name. Disconnect/logoff are disabled for the session this
/// process runs in, so the menu can never terminate the app from its own menu.
fn user_menu(
    menu: PopupMenu,
    user: String,
    session_id: u32,
    own_session: u32,
    app: Option<WeakEntity<TaskManager>>,
) -> PopupMenu {
    let is_self = session_id != 0 && session_id == own_session;
    let toggle_user = user.clone();
    let toggle = menu_item("Expand", &app, move |this, cx| {
        if !this.users_collapsed.remove(&toggle_user) {
            this.users_collapsed.insert(toggle_user.clone());
        }
        cx.notify();
    });
    let disconnect_user = user.clone();
    let disconnect = menu_item("Disconnect", &app, move |this, cx| {
        if let Err(error) = crate::win::disconnect_session(session_id) {
            this.toast(error, true, cx);
        } else {
            let text = i18n::tr_args("Disconnected {}", &[&disconnect_user]);
            this.toast(text, false, cx);
        }
    })
    .disabled(is_self || session_id == 0);
    let sign_off_user = user.clone();
    let sign_off = menu_item("Sign off", &app, move |this, cx| {
        if let Err(error) = crate::win::logoff_session(session_id) {
            this.toast(error, true, cx);
        } else {
            let text = i18n::tr_args("Signed off {}", &[&sign_off_user]);
            this.toast(text, false, cx);
        }
    })
    .danger()
    .disabled(is_self || session_id == 0);

    menu.item(toggle)
        .separator()
        .item(disconnect)
        .item(sign_off)
        .separator()
        .item(crate::pages::list::copy_item("Copy user name", user))
}
