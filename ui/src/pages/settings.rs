//! Settings: appearance, language, the sampler, the elevated readings and the
//! updater. Everything here is stored with nsh's own storage and applied without
//! a restart, except the two things Windows only decides at process start.

use std::rc::Rc;
use std::time::Duration;

use nsh_base::input;
use nsh_core::prelude::*;

use crate::i18n::{available_languages, current_locale, language_name, tr, tr_args};
use crate::settings::{self, Settings};
use crate::state::act;
use crate::sys;
use crate::theme::{
    self, Ellipsis, FontWidth, MotionStyle, THEME_COLORS, Weight, animations_enabled, ui, ui_text,
};
use crate::ui::{card, glyph, hint, icon, page_heading};
use crate::updater;

fn modify(f: impl FnOnce(&mut Settings)) {
    let mut next = settings::settings().get();
    f(&mut next);
    settings::update(next);
}

fn current() -> Settings {
    settings::settings().get()
}

/* -------------------------------------------------------- elevated state */

#[derive(Clone, Copy, PartialEq, Default)]
struct ElevatedState {
    elevated: bool,
    starts: bool,
}

fn elevated_state() -> ElevatedState {
    global::<ElevatedState>().get()
}

fn refresh_elevation() {
    global::<ElevatedState>().set(ElevatedState {
        elevated: sys::is_elevated(),
        starts: sys::starts_elevated(),
    });
}

/* ----------------------------------------------------------------- pieces */

/// A row: a label, a caption and the control on the right.
fn settings_row(
    label: impl IntoReactive<SharedString>,
    caption: impl IntoReactive<SharedString>,
    control: impl IntoElement,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .min_h(px(48.0))
        .gap(px(16.0))
        .pt(px(6.0))
        .pb(px(6.0))
        .border_b_1()
        .border_color(move || ui().border)
        .child(
            view()
                .flex_1()
                .gap(px(2.0))
                .child(ui_text(label, 13.0, Weight::Body, |p| p.text))
                .child(ui_text(caption, 11.0, Weight::Body, |p| p.muted).number_of_lines(2)),
        )
        .child(view().w(px(260.0)).items_end().child(control))
}

struct SegOption<T> {
    value: T,
    label: Rc<dyn Fn() -> String>,
}

fn segmented<T: Clone + PartialEq + 'static>(
    value: impl Fn() -> T + 'static,
    options: Vec<SegOption<T>>,
    on_change: impl Fn(T) + 'static,
) -> impl IntoElement {
    let value: Rc<dyn Fn() -> T> = Rc::new(value);
    let on_change: Rc<dyn Fn(T)> = Rc::new(on_change);
    view()
        .flex_row()
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(5.0))
        .overflow_hidden()
        .children(options.into_iter().map(move |option| {
            let option_value = option.value;
            let is_active: Rc<dyn Fn() -> bool> = {
                let value = value.clone();
                let option_value = option_value.clone();
                Rc::new(move || value() == option_value)
            };
            let pressed_value = option_value.clone();
            let pressed = on_change.clone();
            let label = option.label;
            let a1 = is_active.clone();
            let a2 = is_active.clone();
            let a3 = is_active.clone();
            let a4 = is_active.clone();
            view()
                .role(AccessibilityRole::Radio)
                .accessibility_state(move || {
                    let mut state = AccessibilityState::default();
                    state.checked = Some(if a1() {
                        nsh_core::Checked::True
                    } else {
                        nsh_core::Checked::False
                    });
                    state
                })
                .on_press(move || pressed(pressed_value.clone()))
                .h(px(32.0))
                .pl(px(12.0))
                .pr(px(12.0))
                .items_center()
                .justify_center()
                .bg(move || if a2() { ui().accent } else { ui().page })
                .motion(140.0)
                .hover(move |s| {
                    let a = a3.clone();
                    s.bg(move || if a() { ui().accent } else { ui().hover })
                })
                .child(ui_text(
                    move || label(),
                    12.0,
                    Weight::Body,
                    move |p| if a4() { p.accent_text } else { p.text },
                ))
        }))
}

fn toggle(
    value: impl Fn() -> bool + 'static,
    disabled: bool,
    test_id: Option<&'static str>,
    on_change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let value: Rc<dyn Fn() -> bool> = Rc::new(value);
    let v1 = value.clone();
    let v2 = value.clone();
    let v3 = value.clone();
    let v4 = value.clone();
    let base = view()
        .role(AccessibilityRole::Switch)
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.checked = Some(if v1() {
                nsh_core::Checked::True
            } else {
                nsh_core::Checked::False
            });
            state.disabled = disabled;
            state
        })
        .on_press(move || {
            if !disabled {
                on_change(!v2());
            }
        })
        .w(px(44.0))
        .h(px(24.0))
        .rounded(px(12.0))
        .p(px(2.0))
        .flex_row()
        .items_center()
        .justify_start()
        .bg(move || if v3() { ui().accent } else { ui().border })
        .style_when(disabled, |s| s.opacity(0.5))
        .motion(180.0);
    let base = if let Some(id) = test_id {
        base.test_id(id)
    } else {
        base
    };
    base.child(
        view()
            .w(px(20.0))
            .h(px(20.0))
            .rounded(px(10.0))
            .bg(move || if v4() { ui().accent_text } else { ui().page })
            .translate_x(move || px(if value() { 20.0 } else { 0.0 }))
            .motion(180.0),
    )
}

fn settings_button(
    label: impl IntoReactive<SharedString>,
    primary: bool,
    disabled: impl IntoReactive<bool>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let disabled = disabled.into_reactive();
    let is_disabled: Rc<dyn Fn() -> bool> = Rc::new(move || disabled.get());
    let d1 = is_disabled.clone();
    let d2 = is_disabled.clone();
    let d3 = is_disabled.clone();
    let d4 = is_disabled.clone();
    let d5 = is_disabled.clone();
    let base = view()
        .role(AccessibilityRole::Button)
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.disabled = d1();
            state
        })
        .on_press(move || {
            if !d2() {
                on_press();
            }
        })
        .h(px(32.0))
        .pl(px(14.0))
        .pr(px(14.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .bg(move || {
            if primary {
                ui().accent
            } else {
                transparent_black()
            }
        })
        .style_when(move || d3(), |s| s.opacity(0.45))
        .motion(140.0);
    let base = if primary {
        base.hover(move |s| {
            let d = d4.clone();
            s.bg(move || ui().accent)
                .opacity(move || if d() { 0.45_f32 } else { 0.95_f32 })
        })
    } else {
        base.border_1()
            .border_color(move || ui().border)
            .hover(move |s| {
                let d = d5.clone();
                s.bg(move || ui().hover)
                    .opacity(move || if d() { 0.45_f32 } else { 0.95_f32 })
            })
    };
    base.child(ui_text(label, 12.0, Weight::Body, move |p| {
        if primary { p.accent_text } else { p.text }
    }))
}

/// Seven radio swatches: each draws its own accent for the current scheme.
fn theme_color_picker() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .children(THEME_COLORS.iter().map(|option| {
            let option = *option;
            let active = move || current().theme_color() == option.id;
            view()
                .role(AccessibilityRole::Radio)
                .test_id(&format!("theme-color-{}", option.slug))
                .label(tr(option.name))
                .tooltip(hint(tr(option.name)))
                .accessibility_state(move || {
                    let mut state = AccessibilityState::default();
                    state.checked = Some(if active() {
                        nsh_core::Checked::True
                    } else {
                        nsh_core::Checked::False
                    });
                    state
                })
                .on_press(move || modify(|s| s.theme_color = option.slug.to_owned()))
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(14.0))
                .items_center()
                .justify_center()
                .border_2()
                .border_color(move || {
                    if active() {
                        ui().text
                    } else {
                        transparent_black()
                    }
                })
                .motion(140.0)
                .hover(|s| s.opacity(0.8_f32))
                .child(view().w(px(18.0)).h(px(18.0)).rounded(px(9.0)).bg(move || {
                    let hex = if dark() { option.dark } else { option.light };
                    Hsla::from(rgb(hex))
                }))
        }))
}

const START_PAGES: [(&str, &str); 4] = [
    ("processes", "Processes"),
    ("performance", "Performance"),
    ("details", "Details"),
    ("apphistory", "App history"),
];

/// The 220 px combo trigger every picker in Settings draws.
/* --------------------------------------------------------------- pickers */

#[derive(Clone, PartialEq, Default)]
struct PickerOpen {
    id: String,
    x: f32,
    y: f32,
    width: f32,
}

fn picker_open() -> Signal<PickerOpen> {
    global::<PickerOpen>()
}

fn close_picker() {
    picker_open().set(PickerOpen::default());
}

/// Measures a picker's trigger and opens the dropdown directly below it. The
/// popup is rendered inside the zoom-scaled root (see `picker_layer`), so its
/// coordinates are the same layout coordinates `measure` reports.
fn open_picker(id: &'static str, anchor: ElementRef) {
    spawn(async move {
        let Some(m) = anchor.measure().await else {
            return;
        };
        let zoom = settings::zoom_scale().max(0.1);
        let viewport = nsh_core::prelude::window();
        let view_w = viewport.width.0 / zoom;
        let view_h = viewport.height.0 / zoom;
        let width = m.frame.size.width.0;
        let mut y = m.page.y.0 + m.frame.size.height.0 + 4.0;
        let rows = match id {
            "zoom" => 1 + settings::ZOOM_LEVELS.len(),
            "language" => 1 + available_languages().len(),
            "font-weight" => theme::FONT_WEIGHTS.len(),
            _ => 10,
        };
        let popup_h = (rows as f32 * 33.0 + 8.0)
            .min(348.0)
            .min((view_h - 8.0).max(40.0));
        if y + popup_h > view_h {
            y = (m.page.y.0 - popup_h - 4.0).max(4.0);
        }
        let x = m.page.x.0.min((view_w - width - 4.0).max(4.0));
        picker_open().set(PickerOpen {
            id: id.to_owned(),
            x,
            y,
            width,
        });
    });
}

fn picker_trigger(
    id: &'static str,
    test_id: &'static str,
    label: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    let anchor = element_ref();
    view()
        .role(AccessibilityRole::Combobox)
        .test_id(test_id)
        .on_press(move || open_picker(id, anchor))
        .element_ref(&anchor)
        .w(px(220.0))
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(8.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(move || ui().border)
        .bg(move || ui().page)
        .motion(140.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(
            ui_text(label, 12.0, Weight::Body, |p| p.text)
                .flex_1()
                .number_of_lines(1),
        )
        .child(icon(glyph::CHEVRON_DOWN, 10.0, |p| p.muted))
}

fn picker_row(
    test_id: String,
    selected: Rc<dyn Fn() -> bool>,
    on_press: impl Fn() + 'static,
    content: impl IntoElement,
) -> AnyElement {
    let s1 = selected;
    view()
        .test_id(&test_id)
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(10.0))
        .rounded(px(4.0))
        .bg(move || {
            if s1() {
                ui().subtle
            } else {
                transparent_black()
            }
        })
        .motion_colors(120.0)
        .hover(|s| s.bg(move || ui().hover))
        .on_press(on_press)
        .child(content)
        .into_element()
}

/// The Settings dropdown layer: a full-size click-catcher and the open list,
/// positioned with the logical coordinates measured from its trigger. It is a
/// child of the zoomed stage, so it scales and stays aligned at every zoom.
pub fn picker_layer() -> AnyElement {
    when(
        move || !picker_open().get().id.is_empty(),
        move || {
            view()
                .absolute()
                .left_0()
                .top_0()
                .right_0()
                .bottom_0()
                .child(
                    view()
                        .absolute()
                        .left_0()
                        .top_0()
                        .right_0()
                        .bottom_0()
                        .on_press(close_picker),
                )
                .child(
                    view()
                        .absolute()
                        .left(move || px(picker_open().get().x))
                        .top(move || px(picker_open().get().y))
                        .w(move || px(picker_open().get().width))
                        .bg(move || ui().page)
                        .border_1()
                        .border_color(move || ui().border)
                        .rounded(px(6.0))
                        .pt(px(4.0))
                        .pb(px(4.0))
                        .shadow([BoxShadow {
                            offset_y: px(4.0),
                            blur: px(14.0),
                            color: rgba(0x00000033u32).into(),
                            ..BoxShadow::default()
                        }])
                        .child(
                            scroll().max_h(px(340.0)).child(
                                view()
                                    .flex_col()
                                    .gap(px(1.0))
                                    .pl(px(4.0))
                                    .pr(px(4.0))
                                    .children(picker_rows()),
                            ),
                        ),
                )
        },
    )
    .into_element()
}

fn picker_rows() -> Vec<AnyElement> {
    let id = picker_open().get().id;
    match id.as_str() {
        "language" => language_rows(),
        "zoom" => zoom_rows(),
        "font" => font_rows(),
        "font-weight" => font_weight_rows(),
        _ => Vec::new(),
    }
}

fn simple_row(
    test_id: String,
    selected_value: String,
    current_value: impl Fn() -> String + 'static,
    on_choose: impl Fn(String) + 'static,
    title: String,
) -> AnyElement {
    let active: Rc<dyn Fn() -> bool> = {
        let current_value = Rc::new(current_value);
        let selected_value = selected_value.clone();
        Rc::new(move || current_value() == selected_value)
    };
    let a_bg = active.clone();
    let a_weight = active.clone();
    let a_color = active;
    let choose_value = selected_value;
    picker_row(
        test_id,
        a_bg,
        move || {
            on_choose(choose_value.clone());
            close_picker();
        },
        ui_text(title, 12.0, make_weight_dyn(a_weight), move |p| {
            if a_color() { p.rail_active } else { p.text }
        })
        .ellipsis(),
    )
}

fn language_rows() -> Vec<AnyElement> {
    let mut items = vec![("system".to_owned(), tr("Follow system"))];
    for language in available_languages() {
        items.push((language.tag.to_owned(), language.name.to_owned()));
    }
    items
        .into_iter()
        .map(|(value, title)| {
            simple_row(
                format!("language-{value}"),
                value,
                || {
                    current()
                        .language
                        .clone()
                        .unwrap_or_else(|| "system".to_owned())
                },
                move |chosen| {
                    modify(|s| {
                        s.language = if chosen == "system" {
                            None
                        } else {
                            Some(chosen)
                        }
                    });
                },
                title,
            )
        })
        .collect()
}

fn zoom_rows() -> Vec<AnyElement> {
    let mut items = vec![("system".to_owned(), tr("Follow system"))];
    for level in settings::ZOOM_LEVELS {
        items.push((level.to_owned(), format!("{level}%")));
    }
    items
        .into_iter()
        .map(|(value, title)| {
            simple_row(
                format!("zoom-{value}"),
                value,
                || current().zoom,
                move |chosen| modify(|s| s.zoom = chosen),
                title,
            )
        })
        .collect()
}

fn font_weight_rows() -> Vec<AnyElement> {
    theme::FONT_WEIGHTS
        .iter()
        .map(|&weight| {
            simple_row(
                format!("font-weight-{weight}"),
                weight.to_string(),
                || current().font_weight.to_string(),
                move |chosen| {
                    if let Ok(weight) = chosen.parse::<u16>() {
                        modify(|s| s.font_weight = weight);
                    }
                },
                tr(theme::font_weight_label(weight)),
            )
        })
        .collect()
}

fn font_rows() -> Vec<AnyElement> {
    let mut items = vec![("system".to_owned(), tr("Follow system"))];
    for family in sys::system_fonts() {
        items.push((family.clone(), family));
    }
    items
        .into_iter()
        .map(|(value, title)| {
            let active: Rc<dyn Fn() -> bool> = {
                let value = value.clone();
                Rc::new(move || {
                    let family = current().font_family;
                    let chosen = if family.is_empty() {
                        "system".to_owned()
                    } else {
                        family
                    };
                    chosen == value
                })
            };
            let a_bg = active.clone();
            let a_color = active.clone();
            let weight = make_weight_dyn(active);
            let family = if value == "system" {
                None
            } else {
                Some(SharedString::from(value.clone()))
            };
            let choose = value.clone();
            let content = text(title)
                .style_with(move |s| {
                    let mut s = s
                        .text_size(px(theme::fs(12.0)))
                        .letter_spacing(px(theme::tracking()))
                        .text_color(if a_color() {
                            ui().rail_active
                        } else {
                            ui().text
                        })
                        .flex_grow(1.0)
                        .min_w(px(0.0));
                    if let Some(family) = &family {
                        s = s.font_family(family.clone());
                    } else if let Some(family) = theme::ui_font() {
                        s = s.font_family(SharedString::from(family));
                    }
                    let w = match &weight {
                        Weight::Body => theme::body_weight().0,
                        Weight::Fixed(w) => *w,
                        Weight::Dynamic(f) => f(),
                    };
                    s.font_weight(FontWeight(w))
                })
                .number_of_lines(1);
            picker_row(
                format!("font-{value}"),
                a_bg,
                move || {
                    modify(|s| {
                        s.font_family = if choose == "system" {
                            String::new()
                        } else {
                            choose.clone()
                        }
                    });
                    close_picker();
                },
                content,
            )
        })
        .collect()
}

fn make_weight_dyn(active: Rc<dyn Fn() -> bool>) -> Weight {
    Weight::Dynamic(Rc::new(move || {
        if active() {
            600
        } else {
            theme::body_weight().0
        }
    }))
}

/// The language combobox: a styled trigger and a styled popup, since the app
/// carries no Tailwind theme tokens to fall back on.
struct StepButton {
    id: &'static str,
    glyph_text: &'static str,
    disabled: bool,
    on_press: Rc<dyn Fn()>,
}

fn step_button(props: StepButton) -> impl IntoElement {
    let on_press = props.on_press;
    view()
        .role(AccessibilityRole::Button)
        .test_id(props.id)
        .on_press(move || {
            if !props.disabled {
                on_press();
            }
        })
        .w(px(26.0))
        .h(px(26.0))
        .rounded(px(4.0))
        .items_center()
        .justify_center()
        .style_when(props.disabled, |s| s.opacity(0.35))
        .motion(120.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(icon(props.glyph_text, 10.0, |p| p.text))
}

/// Base body size, 9–28: every point size in the app scales with it.
fn font_size_stepper() -> impl IntoElement {
    let size = move || current().font_size;
    view()
        .w(px(140.0))
        .h(px(32.0))
        .flex_row()
        .items_center()
        .pl(px(10.0))
        .pr(px(3.0))
        .gap(px(2.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(move || ui().border)
        .bg(move || ui().page)
        .child(
            ui_text(move || size().to_string(), 12.0, Weight::Body, |p| p.text)
                .test_id("font-size-value")
                .flex_1(),
        )
        .child(step_button(StepButton {
            id: "font-size-down",
            glyph_text: glyph::CHEVRON_DOWN,
            disabled: size() <= theme::FONT_MIN as u32,
            on_press: Rc::new(move || {
                modify(|s| s.font_size = theme::clamp_font_size(s.font_size as f32 - 1.0) as u32);
            }),
        }))
        .child(step_button(StepButton {
            id: "font-size-up",
            glyph_text: glyph::CHEVRON_UP,
            disabled: size() >= theme::FONT_MAX as u32,
            on_press: Rc::new(move || {
                modify(|s| s.font_size = theme::clamp_font_size(s.font_size as f32 + 1.0) as u32);
            }),
        }))
}

fn settings_version() -> String {
    app_info()
        .and_then(|info| info.version)
        .unwrap_or_else(|| "—".to_owned())
}

fn is_development() -> bool {
    app_info().is_some_and(|info| info.development)
}

/// A bordered single-line text setting. The input keeps its own signal so
/// typing never re-renders the rest of Settings on every character; the value
/// reaches `on_change` shortly after the last keystroke.
fn text_setting(
    test_id: &'static str,
    value: impl Fn() -> String + 'static,
    placeholder: impl IntoReactive<String>,
    on_change: impl Fn(String) + 'static,
) -> impl IntoElement {
    let text = signal(value());
    let revision = signal(0u64);
    let commit: Rc<dyn Fn(String)> = Rc::new(on_change);
    view()
        .w_full()
        .h(px(32.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(move || ui().border)
        .bg(move || ui().page)
        .flex_row()
        .items_center()
        .pl(px(8.0))
        .pr(px(8.0))
        .focus_within(|s| s.border_color(move || ui().accent))
        .child(
            input()
                .test_id(test_id)
                .value(move || text.get())
                .placeholder(placeholder)
                .placeholder_color(move || ui().muted)
                .on_change(move |next: &str| {
                    let next = next.to_owned();
                    text.set(next.clone());
                    let mark = revision.get() + 1;
                    revision.set(mark);
                    let commit = commit.clone();
                    set_timeout(Duration::from_millis(300), move || {
                        if revision.get() == mark {
                            commit(next);
                        }
                    });
                })
                .h(px(28.0))
                .flex_1()
                .style_with(move |s| theme::apply_text_style(s, 12.0, &Weight::Body, |p| p.text)),
        )
}

pub fn settings_page() -> impl IntoElement {
    refresh_elevation();

    let appearance = card(
        Some(move || tr("Appearance")),
        vec![
            settings_row(
                move || tr("Theme"),
                move || tr("Follow Windows, or force one appearance"),
                segmented(
                    move || current().appearance,
                    vec![
                        SegOption {
                            value: "system".to_owned(),
                            label: Rc::new(move || tr("Follow system")),
                        },
                        SegOption {
                            value: "light".to_owned(),
                            label: Rc::new(move || tr("Light theme")),
                        },
                        SegOption {
                            value: "dark".to_owned(),
                            label: Rc::new(move || tr("Dark theme")),
                        },
                    ],
                    |appearance| modify(|s| s.appearance = appearance),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Theme color"),
                move || tr("Apply a color to the whole interface"),
                theme_color_picker(),
            )
            .into_element(),
            settings_row(
                move || tr("Zoom"),
                move || tr("Scale the whole interface; follows the system by default"),
                picker_trigger("zoom", "zoom-select", move || {
                    let zoom = current().zoom;
                    if zoom == "system" {
                        tr("Follow system")
                    } else {
                        format!("{zoom}%")
                    }
                }),
            )
            .into_element(),
            settings_row(
                move || tr("Animations"),
                move || tr("Animate the navigation flyout, page changes and notifications"),
                toggle(animations_enabled, false, Some("animations-toggle"), |on| {
                    theme::set_animations(on);
                    modify(|s| s.animations = on);
                }),
            )
            .into_element(),
            settings_row(
                move || tr("Language"),
                move || tr("Interface display language; follows the system by default"),
                picker_trigger("language", "language-select", move || {
                    match &current().language {
                        Some(tag) => language_name(tag),
                        None => format!(
                            "{} · {}",
                            tr("Follow system"),
                            language_name(&current_locale())
                        ),
                    }
                }),
            )
            .into_element(),
        ],
    );

    let font_card = card(
        Some(move || tr("Font")),
        vec![
            settings_row(
                move || tr("Interface font"),
                move || {
                    tr("Choose an installed system font; text without an explicit font uses it")
                },
                picker_trigger("font", "font-select", move || {
                    let family = current().font_family;
                    if family.is_empty() {
                        tr("Follow system")
                    } else {
                        family
                    }
                }),
            )
            .into_element(),
            settings_row(
                move || tr("Font size"),
                move || tr("Base text size (9-28); scales all text in the interface"),
                font_size_stepper(),
            )
            .into_element(),
            settings_row(
                move || tr("Font weight"),
                move || {
                    tr("Set the regular body weight; headings and emphasis keep their hierarchy")
                },
                picker_trigger("font-weight", "font-weight-select", move || {
                    theme::font_weight_label(current().font_weight).to_owned()
                }),
            )
            .into_element(),
            settings_row(
                move || tr("Font width"),
                move || tr("Adjust the spacing between characters"),
                segmented(
                    move || current().font_width,
                    FontWidth::ALL
                        .into_iter()
                        .map(|width| SegOption {
                            value: width.slug().to_owned(),
                            label: Rc::new(move || tr(width.label())),
                        })
                        .collect(),
                    |font_width| modify(|s| s.font_width = font_width),
                ),
            )
            .into_element(),
        ],
    );

    let behavior = card(
        Some(move || tr("Behavior")),
        vec![
            settings_row(
                move || tr("Start page"),
                move || tr("The page the window opens on"),
                segmented(
                    move || current().start_page,
                    START_PAGES
                        .iter()
                        .map(|&(id, label)| SegOption {
                            value: id.to_owned(),
                            label: Rc::new(move || tr(label)),
                        })
                        .collect(),
                    |start_page| modify(|s| s.start_page = start_page),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Refresh rate"),
                move || tr("How often the sampler takes a new sample"),
                segmented(
                    move || current().interval,
                    vec![
                        SegOption {
                            value: 1000u64,
                            label: Rc::new(|| "1 s".to_owned()),
                        },
                        SegOption {
                            value: 2000u64,
                            label: Rc::new(|| "2 s".to_owned()),
                        },
                        SegOption {
                            value: 5000u64,
                            label: Rc::new(|| "5 s".to_owned()),
                        },
                    ],
                    |interval| modify(|s| s.interval = interval),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Replace Task Manager"),
                move || tr("Point taskmgr.exe at this app (needs an elevated run)"),
                toggle(
                    move || current().replace_task_manager,
                    false,
                    None,
                    |replace| {
                        if act(sys::set_task_manager_replaced(replace), None) {
                            modify(|s| s.replace_task_manager = replace);
                        }
                    },
                ),
            )
            .into_element(),
        ],
    );

    let administrator = card(
        Some(move || tr("Administrator")),
        vec![
            settings_row(
                move || {
                    if elevated_state().elevated {
                        tr("Running elevated")
                    } else {
                        tr("Standard rights — some readings are limited")
                    }
                },
                move || {
                    if elevated_state().elevated {
                        tr("This app runs with administrator rights, so its readings include every process")
                    } else {
                        tr("Per-process network usage needs administrator rights")
                    }
                },
                settings_button(
                    move || tr("Restart elevated"),
                    false,
                    move || elevated_state().elevated,
                    || {
                        let _ = act(sys::restart_elevated(), Some(tr("Restart elevated")));
                    },
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Always start elevated"),
                move || tr("Startup impact needs administrator rights"),
                toggle(
                    move || elevated_state().starts,
                    false,
                    None,
                    |on| {
                        if act(sys::set_starts_elevated(on), None) {
                            set_timeout(Duration::from_millis(1500), refresh_elevation);
                        }
                    },
                ),
            )
            .into_element(),
        ],
    );

    let updates = card(
        Some(move || tr("Updates")),
        vec![
            settings_row(
                move || tr("Automatic updates"),
                move || tr("Check GitHub in the background, download and install new versions"),
                toggle(
                    move || current().auto_update,
                    false,
                    Some("auto-update-toggle"),
                    |on| settings::change_quiet(|s| s.auto_update = on),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Proxy server"),
                move || tr("HTTP or SOCKS proxy for updates; empty follows the system proxy"),
                text_setting(
                    "proxy-input",
                    move || current().proxy,
                    move || tr("Follow system proxy"),
                    |next| settings::change_quiet(|s| s.proxy = next),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("GitHub mirror"),
                move || tr("Optional prefix for GitHub download links, e.g. https://ghfast.top/"),
                text_setting(
                    "mirror-input",
                    move || current().github_mirror,
                    move || "https://github.com".to_owned(),
                    |next| settings::change_quiet(|s| s.github_mirror = next),
                ),
            )
            .into_element(),
        ],
    );

    let about = card(
        Some(move || tr("About RTaskManager")),
        vec![
            settings_row(
                move || tr_args("Version %{0}", std::slice::from_ref(&settings_version())),
                move || {
                    if is_development() {
                        tr("development build")
                    } else {
                        tr("release build")
                    }
                },
                settings_button(
                    move || {
                        if updater::state().phase == updater::Phase::Checking {
                            tr("Checking for updates…")
                        } else {
                            tr("Check for updates")
                        }
                    },
                    false,
                    move || {
                        matches!(
                            updater::state().phase,
                            updater::Phase::Checking | updater::Phase::Downloading
                        )
                    },
                    updater::check_now,
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Open the release page"),
                move || tr("Download page of the project"),
                settings_button(
                    move || tr("Open the release page"),
                    false,
                    false,
                    || {
                        let _ = act(
                            sys::open_url(
                                "https://github.com/sekzerd/RTaskManager/releases/latest",
                            ),
                            None,
                        );
                    },
                ),
            )
            .into_element(),
            when(
                move || updater::state().phase == updater::Phase::Current,
                move || {
                    ui_text(
                        move || {
                            tr_args(
                                "You are up to date (version %{0})",
                                std::slice::from_ref(&settings_version()),
                            )
                        },
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                },
            )
            .into_element(),
            when(
                move || updater::state().phase == updater::Phase::Available,
                move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(ui_text(
                            move || {
                                tr_args(
                                    "A new version is available: %{0} (current %{1})",
                                    &[updater::state().version, settings_version()],
                                )
                            },
                            12.0,
                            Weight::Body,
                            |p| p.text,
                        ))
                        .child(settings_button(
                            move || tr("Update now"),
                            true,
                            move || !updater::state().installable(),
                            updater::install_now,
                        ))
                },
            )
            .into_element(),
            when(
                move || updater::state().phase == updater::Phase::Downloading,
                move || {
                    ui_text(
                        move || {
                            format!(
                                "{} {}%",
                                tr("Downloading update…"),
                                updater::state().progress
                            )
                        },
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                },
            )
            .into_element(),
            when(
                move || updater::state().phase == updater::Phase::Installing,
                move || {
                    ui_text(
                        move || tr("Update installed, restarting…"),
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                },
            )
            .into_element(),
            when(
                move || updater::state().phase == updater::Phase::Error,
                move || {
                    ui_text(
                        move || {
                            tr_args(
                                "Update check failed: %{0}",
                                std::slice::from_ref(&updater::state().error),
                            )
                        },
                        12.0,
                        Weight::Body,
                        |p| p.danger,
                    )
                    .number_of_lines(3)
                },
            )
            .into_element(),
        ],
    );

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Settings"),
            None::<Rc<dyn Fn() -> String>>,
            Vec::<AnyElement>::new(),
        ))
        .child(
            scroll().flex_1().test_id("settings-scroll").child(
                view()
                    .pl(px(20.0))
                    .pr(px(20.0))
                    .pb(px(24.0))
                    .gap(px(12.0))
                    .child(appearance)
                    .child(font_card)
                    .child(behavior)
                    .child(administrator)
                    .child(updates)
                    .child(about),
            ),
        )
}
