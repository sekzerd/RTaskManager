//! Users page: interactive logon sessions with the processes they own, laid out
//! like the reference task manager (user summary row, expandable process list),
//! now with zebra-striped rows and a detail card for the selected user.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{row_bg, row_hover, TaskManager};
use crate::format;
use crate::i18n;
use crate::pages::card;
use crate::sampler::ProcRow;
use crate::win::SessionInfo;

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
        let groups = self.user_groups();
        let collapsed = self.users_collapsed.clone();
        let icons = self.icons.clone();
        let selected_user = self.selected_user.clone();
        let total: usize = groups.iter().map(|g| g.procs.len()).sum();
        let header = crate::app::list_header(
            &theme,
            [
                (i18n::tr("User"), 0.),
                (i18n::tr("Status"), 100.),
                (i18n::tr("CPU"), 70.),
                (i18n::tr("Memory"), 82.),
                (i18n::tr("Disk"), 78.),
                (i18n::tr("Network"), 68.),
            ],
        );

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
            let selected = selected_user.as_deref() == Some(key.as_str());

            rows.push(
                h_flex()
                    .id(SharedString::from(format!("user-{key}")))
                    .h(px(44.))
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .bg(row_bg(&theme, row_ix, selected))
                    .border_b_1()
                    .border_color(theme.border.opacity(0.4))
                    .hover(|d| {
                        if selected {
                            d
                        } else {
                            d.bg(row_hover(&theme))
                        }
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.selected_user = Some(key_for_click.clone());
                            cx.notify();
                        }),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .items_center()
                            .child(
                                // Only the chevron collapses the group; clicking
                                // anywhere else just selects the user, so the
                                // detail card can be read with the list open.
                                div()
                                    .id(SharedString::from(format!("user-toggle-{key}")))
                                    .size(px(16.))
                                    .flex_shrink_0()
                                    .rounded(px(3.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|d| d.bg(theme.foreground.opacity(0.08)))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if !this.users_collapsed.remove(&key.clone()) {
                                                this.users_collapsed.insert(key.clone());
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
                                        .size(px(15.))
                                        .text_color(theme.muted_foreground),
                                    ),
                            )
                            .child(
                                Icon::new(IconName::CircleUser)
                                    .size(px(20.))
                                    .text_color(theme.blue),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("{} ({})", group.user, group.procs.len())),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.))
                                    .text_color(theme.muted_foreground)
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .child(if client.is_empty() {
                                        format!("Session {session_id}")
                                    } else {
                                        format!("Session {session_id} · {client}")
                                    }),
                            ),
                    )
                    .child(cell(
                        status,
                        100.,
                        theme.muted_foreground,
                        &theme,
                    ))
                    .child(cell(
                        format::percent(group.cpu),
                        70.,
                        if group.cpu >= 15.0 {
                            theme.warning
                        } else {
                            theme.foreground
                        },
                        &theme,
                    ))
                    .child(cell(format::bytes_compact(group.mem), 82., theme.foreground, &theme))
                    .child(cell(
                        format::rate_or_zero(group.disk),
                        78.,
                        theme.muted_foreground,
                        &theme,
                    ))
                    .child(cell("—".to_string(), 68., theme.muted_foreground, &theme))
                    .into_any_element(),
            );
            row_ix += 1;

            if open {
                for proc in &group.procs {
                    rows.push(
                        self.user_proc_row(proc, &theme, &icons, row_ix)
                            .into_any_element(),
                    );
                    row_ix += 1;
                }
            }
        }

        let body = match selected_user
            .as_deref()
            .and_then(|user| groups.iter().find(|g| g.user == user))
        {
            Some(group) => {
                let status = group
                    .session
                    .as_ref()
                    .map(|s| i18n::tr_owned(&s.state))
                    .unwrap_or_else(|| i18n::tr("Active").to_string());
                let session_id = group
                    .session
                    .as_ref()
                    .map(|s| s.id.to_string())
                    .unwrap_or_else(|| "-".to_string());
                card::card_frame(&theme)
                    .child(card::card_header(
                        &theme,
                        Some(IconName::CircleUser),
                        group.user.clone(),
                        status.clone(),
                    ))
                    .child(card::field_row(&theme, i18n::tr("Status"), status))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Session"),
                        session_id,
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Client"),
                        group
                            .session
                            .as_ref()
                            .map(|s| s.client.clone())
                            .filter(|c| !c.is_empty())
                            .unwrap_or_else(|| "-".to_string()),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Domain"),
                        group
                            .session
                            .as_ref()
                            .map(|s| s.domain.clone())
                            .filter(|d| !d.is_empty())
                            .unwrap_or_else(|| "-".to_string()),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Processes"),
                        group.procs.len().to_string(),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("CPU"),
                        format::percent(group.cpu),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Memory"),
                        format::bytes(group.mem),
                    ))
                    .child(card::field_row(
                        &theme,
                        i18n::tr("Disk"),
                        format::rate_or_zero(group.disk),
                    ))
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
                    .child(
                        h_flex()
                            .px_6()
                            .pt_5()
                            .pb_3()
                            .gap_3()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(22.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(i18n::tr("Users")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.muted_foreground)
                                    .child(i18n::tr_args(
                                        "{} processes",
                                        &[&total.to_string()],
                                    )),
                            ),
                    )
                    .child(header)
                    .child(
                        v_flex()
                            .id("users-list")
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .overflow_y_scroll()
                            .bg(theme.tokens.table)
                            .px_3()
                            .when(rows.is_empty(), |this| {
                                this.child(
                                    div()
                                        .p_6()
                                        .text_color(theme.muted_foreground)
                                        .child(i18n::tr("No interactive user sessions")),
                                )
                            })
                            .children(rows),
                    ),
            )
            .child(card::side_panel(&theme, body))
    }

    fn user_proc_row(
        &self,
        proc: &ProcRow,
        theme: &gpui_kit::component::Theme,
        icons: &std::collections::HashMap<String, std::sync::Arc<RenderImage>>,
        row_ix: usize,
    ) -> impl IntoElement {
        let icon = icons
            .get(&proc.exe.to_lowercase())
            .map(|image| {
                img(ImageSource::Render(image.clone()))
                    .w(px(16.))
                    .h(px(16.))
                    .flex_shrink_0()
                    .into_any_element()
            })
            .unwrap_or_else(|| {
                div()
                    .w(px(16.))
                    .h(px(16.))
                    .flex_shrink_0()
                    .into_any_element()
            });
        h_flex()
            .h(px(32.))
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .bg(row_bg(theme, row_ix, false))
            .border_b_1()
            .border_color(theme.border.opacity(0.25))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .pl_7()
                    .gap_2()
                    .items_center()
                    .child(icon)
                    .child(
                        div()
                            .text_size(px(12.5))
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(crate::sampler::strip_exe_suffix(&proc.name)),
                    ),
            )
            .child(cell(
                if proc.efficiency {
                    i18n::tr("Efficiency mode").to_string()
                } else {
                    String::new()
                },
                100.,
                theme.muted_foreground,
                theme,
            ))
            .child(cell(format::percent(proc.cpu), 70., theme.foreground, theme))
            .child(cell(
                format::bytes_compact(proc.mem),
                82.,
                theme.foreground,
                theme,
            ))
            .child(cell(
                format::rate_or_zero(proc.disk_total()),
                78.,
                theme.muted_foreground,
                theme,
            ))
            .child(cell("—".to_string(), 68., theme.muted_foreground, theme))
    }
}

fn cell(
    text: String,
    width: f32,
    color: Hsla,
    _theme: &gpui_kit::component::Theme,
) -> impl IntoElement {
    div()
        .w(px(width))
        .flex_shrink_0()
        .pr_2()
        .text_size(px(12.))
        .text_color(color)
        .overflow_hidden()
        .text_ellipsis()
        .child(text)
}
