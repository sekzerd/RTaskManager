//! The shell around the pages: the Windows 11 title bar of our own, the icon
//! rail with its flyout, the Run new task dialog, the toast and the page
//! content switch.

use nsh_base::input;
use nsh_core::element::desktop::title_bar;
use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::nav::{Page, page};
use crate::state::{act, search_query, set_search_query, toast_error, toast_text};
use crate::sys;
use crate::theme::*;
use crate::ui::{glyph, hint, icon, toast_bubble, with_duration};

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

#[derive(Clone, Copy, PartialEq, Default)]
struct RailExpanded(bool);

pub fn rail_expanded() -> bool {
    global::<RailExpanded>().get().0
}

fn set_rail_expanded(open: bool) {
    global::<RailExpanded>().set(RailExpanded(open));
}

/// The rail's items in order, with the label key of each.
const NAV_ITEMS: [(&str, &str, &str); 8] = [
    ("processes", glyph::PROCESSES, "Processes"),
    ("performance", glyph::PERFORMANCE, "Performance"),
    ("apphistory", glyph::APP_HISTORY, "App history"),
    ("startup", glyph::STARTUP, "Startup apps"),
    ("users", glyph::USERS, "Users"),
    ("services", glyph::SERVICES, "Services"),
    ("connections", glyph::CONNECTIONS, "Connections"),
    ("details", glyph::INFO, "Details"),
];

fn page_of(id: &str) -> Page {
    Page::from_id(id).unwrap_or(Page::Processes)
}

fn rail_item(
    id: &'static str,
    glyph_text: &'static str,
    label_key: &'static str,
) -> impl IntoElement {
    let target = page_of(id);
    view()
        .role(AccessibilityRole::Tab)
        .test_id(&format!("rail-{id}"))
        .label(tr(label_key))
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.selected = page().get() == target;
            state
        })
        .tooltip(hint(move || tr(label_key)))
        .on_press(move || page().set(target))
        .w(px(44.0))
        .h(px(44.0))
        .rounded(px(6.0))
        .items_center()
        .justify_center()
        .bg(move || {
            if page().get() == target {
                ui().subtle
            } else {
                transparent_black()
            }
        })
        .motion(160.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(icon(glyph_text, 18.0, move |p| {
            if page().get() == target {
                p.rail_active
            } else {
                p.muted
            }
        }))
}

/// The collapsed icon rail.
pub fn rail_view() -> impl IntoElement {
    view()
        .w(px(56.0))
        .pt(px(8.0))
        .pb(px(8.0))
        .gap(px(2.0))
        .items_center()
        .bg(move || ui().shell)
        .border_r_1()
        .border_color(move || ui().border)
        .opacity(move || if rail_expanded() { 0.0_f32 } else { 1.0_f32 })
        .motion(160.0)
        .child(
            view()
                .role(AccessibilityRole::Button)
                .test_id("rail-toggle")
                .label(tr("Show"))
                .on_press(move || set_rail_expanded(!rail_expanded()))
                .w(px(44.0))
                .h(px(40.0))
                .rounded(px(6.0))
                .items_center()
                .justify_center()
                .motion(140.0)
                .hover(|s| s.bg(move || ui().hover))
                .child(icon(glyph::MENU, 18.0, |p| p.text)),
        )
        .children(
            NAV_ITEMS
                .iter()
                .map(|&(id, g, label)| rail_item(id, g, label)),
        )
        .child(view().flex_1())
        .child(rail_item("settings", glyph::SETTINGS, "Settings"))
}

/// One row of the opened rail: the rail's 44 px row, widened for its label.
fn overlay_item(
    id: &'static str,
    glyph_text: &'static str,
    label_key: &'static str,
) -> impl IntoElement {
    let target = page_of(id);
    view()
        .role(AccessibilityRole::Button)
        .test_id(&format!("overlay-{id}"))
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.selected = page().get() == target;
            state
        })
        .on_press(move || {
            page().set(target);
            set_rail_expanded(false);
        })
        .h(px(44.0))
        .ml(px(6.0))
        .mr(px(6.0))
        .rounded(px(6.0))
        .flex_row()
        .items_center()
        .bg(move || {
            if page().get() == target {
                ui().subtle
            } else {
                transparent_black()
            }
        })
        .motion(160.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(
            view()
                .w(px(44.0))
                .items_center()
                .justify_center()
                .child(icon(glyph_text, 18.0, move |p| {
                    if page().get() == target {
                        p.rail_active
                    } else {
                        p.muted
                    }
                })),
        )
        .child(ui_text(tr(label_key), 13.0, Weight::Body, |p| p.text))
}

/// The rail, opened: the same rows at the same heights and gaps, so every
/// icon keeps its y and only slides right.
fn rail_overlay() -> impl IntoElement {
    let slide = if animations_enabled() {
        motion().entering(
            MotionPreset::FadeInLeft
                .spec()
                .timing(|t| with_duration(t, 220.0)),
        )
    } else {
        motion()
    };
    view()
        .test_id("rail-overlay")
        .absolute()
        .left_0()
        .top(px(52.0))
        .bottom_0()
        .w(px(300.0))
        .pt(px(8.0))
        .pb(px(8.0))
        .gap(px(2.0))
        .bg(move || ui().shell)
        .border_r_1()
        .border_color(move || ui().border)
        .bind_motion(&slide)
        .child(
            view()
                .h(px(40.0))
                .flex_row()
                .items_center()
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .test_id("rail-close")
                        .label(tr("Close"))
                        .on_press(move || set_rail_expanded(false))
                        .w(px(44.0))
                        .h(px(40.0))
                        .ml(px(6.0))
                        .rounded(px(6.0))
                        .items_center()
                        .justify_center()
                        .motion(140.0)
                        .hover(|s| s.bg(move || ui().hover))
                        .child(icon(glyph::MENU, 18.0, |p| p.text)),
                )
                .child(ui_text("RTaskManager", 13.0, Weight::Fixed(600), |p| p.text).ml(px(10.0))),
        )
        .children(
            NAV_ITEMS
                .iter()
                .map(|&(id, g, label)| overlay_item(id, g, label)),
        )
        .child(view().flex_1())
        .child(overlay_item("settings", glyph::SETTINGS, "Settings"))
}

/// The 52 px title bar of the app's own.
pub fn title_bar_view() -> impl IntoElement {
    view()
        .h(px(52.0))
        .flex_row()
        .items_center()
        .window_drag(true)
        .pl(move || {
            let area = title_bar();
            px((area.left.0 + 12.0).max(12.0))
        })
        // Windows draws the minimize/maximize/close buttons over the right
        // end of a hidden title bar; 46 px each at 100 %. `title_bar().right`
        // is the reported width, and the fallback keeps the buttons from
        // landing on top of our own.
        .pr(move || {
            let area = title_bar();
            px(area.right.0.max(138.0) + 10.0)
        })
        .gap(px(10.0))
        .bg(move || ui().shell)
        .border_b_1()
        .border_color(move || ui().border)
        .flex_shrink(0.0)
        .child(
            view()
                .test_id("app-mark")
                .w(px(20.0))
                .h(px(20.0))
                .rounded(px(4.0))
                .bg(move || ui().accent)
                .items_center()
                .justify_center()
                .child(text("RT").style_with(move |s| {
                    s.font_family(SharedString::from(display_font()))
                        .text_size(px(fs(10.0)))
                        .font_weight(FontWeight(700))
                        .letter_spacing(px(tracking()))
                        .text_color(ui().accent_text)
                })),
        )
        .child(
            ui_text(move || tr("RTaskManager"), 12.0, Weight::Body, |p| p.text)
                .ellipsis()
                .test_id("app-title"),
        )
        .child(view().flex_1())
        .child(
            view()
                .window_drag(false)
                .w(px(320.0))
                .h(px(30.0))
                .rounded(px(5.0))
                .border_1()
                .border_color(move || ui().border)
                .bg(move || ui().page)
                .flex_row()
                .items_center()
                .pl(px(8.0))
                .gap(px(6.0))
                .motion(160.0)
                .focus_within(|s| s.border_color(move || ui().accent))
                .child(icon(glyph::SEARCH, 13.0, |p| p.muted))
                .child(
                    input()
                        .test_id("search")
                        .value(search_query)
                        .placeholder(move || tr("Search processes"))
                        .placeholder_color(move || ui().muted)
                        .on_change(move |value: &str| set_search_query(value))
                        .h(px(28.0))
                        .flex_1()
                        .style_with(move |s| apply_text_style(s, 12.0, &Weight::Body, |p| p.text)),
                ),
        )
        .child(view().flex_1())
        .child(
            view()
                .role(AccessibilityRole::Button)
                .test_id("titlebar-action")
                .tooltip(hint(move || tr("Run new task")))
                .on_press(open_run_task_dialog)
                .w(px(32.0))
                .h(px(32.0))
                .rounded(px(5.0))
                .items_center()
                .justify_center()
                .motion(140.0)
                .hover(|s| s.bg(move || ui().hover))
                .child(icon(glyph::PLUS, 16.0, |p| p.muted)),
        )
}

/* ------------------------------------------------------------ run task */

#[derive(Clone, PartialEq, Default)]
struct RunTaskOpen(bool);

fn run_task_open() -> bool {
    global::<RunTaskOpen>().get().0
}

pub fn open_run_task_dialog() {
    global::<RunTaskOpen>().set(RunTaskOpen(true));
}

#[derive(Clone, PartialEq, Default)]
struct RunTaskText(String);

fn run_task_text() -> String {
    global::<RunTaskText>().get().0
}

fn set_run_task_text(value: &str) {
    global::<RunTaskText>().set(RunTaskText(value.to_owned()));
}

fn run_task_command() {
    let command = run_task_text().trim().to_owned();
    if command.is_empty() {
        return;
    }
    if act(sys::run_task(&command), Some(tr("Task started"))) {
        set_run_task_text("");
        global::<RunTaskOpen>().set(RunTaskOpen(false));
    }
}

fn run_task_dialog() -> impl IntoElement {
    let fade = if animations_enabled() {
        motion().entering(
            MotionPreset::FadeIn
                .spec()
                .timing(|t| with_duration(t, 140.0)),
        )
    } else {
        motion()
    };
    let pop = if animations_enabled() {
        motion().entering(
            MotionPreset::ZoomIn
                .spec()
                .timing(|t| with_duration(t, 160.0)),
        )
    } else {
        motion()
    };
    view()
        .absolute()
        .left_0()
        .top_0()
        .right_0()
        .bottom_0()
        .items_center()
        .justify_center()
        .bg(move || col(0x000000).opacity(if ui().dark { 0.4 } else { 0.2 }))
        .bind_motion(&fade)
        .child(
            view()
                .w(px(460.0))
                .bg(move || ui().page)
                .rounded(px(8.0))
                .border_1()
                .border_color(move || ui().border)
                .p(px(20.0))
                .gap(px(14.0))
                .bind_motion(&pop)
                .child(ui_text(
                    move || tr("Run new task"),
                    20.0,
                    Weight::Fixed(600),
                    |p| p.text,
                ))
                .child(
                    ui_text(
                        move || {
                            tr("Create a new process with the current user's privileges — a program path, arguments or a URL")
                        },
                        13.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                    .number_of_lines(3),
                )
                .child(
                    input()
                        .value(run_task_text)
                        .placeholder(move || format!("{}:", tr("Open")))
                        .placeholder_color(move || ui().muted)
                        .on_change(move |value: &str| set_run_task_text(value))
                        .on_submit(move |_: &str| run_task_command())
                        .h(px(32.0))
                        .rounded(px(5.0))
                        .border_1()
                        .border_color(move || ui().border)
                        .pl(px(8.0))
                        .style_with(move |s| apply_text_style(s, 13.0, &Weight::Body, |p| p.text))
                        .motion(140.0)
                        .focus(|s| s.border_color(move || ui().accent)),
                )
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .on_press(move || global::<RunTaskOpen>().set(RunTaskOpen(false)))
                                .h(px(32.0))
                                .px(px(16.0))
                                .rounded(px(5.0))
                                .border_1()
                                .border_color(move || ui().border)
                                .items_center()
                                .justify_center()
                                .motion(140.0)
                                .hover(|s| s.bg(move || ui().hover))
                                .child(ui_text(move || tr("Cancel"), 13.0, Weight::Body, |p| p.text)),
                        )
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .on_press(run_task_command)
                                .h(px(32.0))
                                .px(px(16.0))
                                .rounded(px(5.0))
                                .bg(move || ui().accent)
                                .items_center()
                                .justify_center()
                                .motion(140.0)
                                .hover(|s| s.opacity(0.9_f32))
                                .child(ui_text("OK", 13.0, Weight::Body, |p| p.accent_text)),
                        ),
                ),
        )
}

/* --------------------------------------------------------------- overlays */

/// The opened rail: a backdrop beside it that collapses it, and the panel.
pub fn rail_layer() -> impl IntoElement {
    when(rail_expanded, move || {
        view()
            .absolute()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .pointer_events(PointerEvents::BoxNone)
            .child(
                view()
                    .test_id("rail-backdrop")
                    .on_press(move || set_rail_expanded(false))
                    .absolute()
                    .left(px(300.0))
                    .top(px(52.0))
                    .right_0()
                    .bottom_0(),
            )
            .child(rail_overlay())
    })
}

/// The Run new task dialog, when open.
pub fn dialog_layer() -> impl IntoElement {
    when(run_task_open, run_task_dialog)
}

/// The toast, while one is showing.
pub fn toast_layer() -> impl IntoElement {
    when(
        move || !toast_text().is_empty(),
        move || toast_bubble(toast_text, toast_error),
    )
}
