//! The pieces every page is built from: the Fluent icon font, the shared
//! page heading, the table header band with column drag and resize, rows
//! and cells, cards, tool buttons and the toast.

use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::prelude::*;
use nsh_core::storage::Storage;
use nsh_core::{TouchEvent, TouchPhase as NshTouchPhase};

use crate::format::tile_color;
use crate::state::exe_icon;
use crate::theme::{
    Ellipsis, FONT_ICON, MotionStyle, Palette, Weight, tracking, transition_style, ui, ui_font,
    ui_text,
};

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

/* ---------------------------------------------------------------- glyphs */

/// A Windows 11 Fluent icon glyph, drawn from the system's own icon font.
pub mod glyph {
    pub const PROCESSES: &str = "\u{E71D}";
    pub const PERFORMANCE: &str = "\u{E9D9}";
    pub const APP_HISTORY: &str = "\u{E917}";
    pub const STARTUP: &str = "\u{E74A}";
    pub const USERS: &str = "\u{E716}";
    pub const SERVICES: &str = "\u{E90F}";
    pub const CONNECTIONS: &str = "\u{E909}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const SEARCH: &str = "\u{E721}";
    pub const PLUS: &str = "\u{E710}";
    pub const MENU: &str = "\u{E700}";
    pub const INFO: &str = "\u{E946}";
    pub const CLOSE: &str = "\u{E8BB}";
    pub const CHEVRON_DOWN: &str = "\u{E70D}";
    pub const CHEVRON_UP: &str = "\u{E70E}";
    pub const CHEVRON_RIGHT: &str = "\u{E76C}";
    pub const LEAF: &str = "\u{E9CA}";
    pub const DISK: &str = "\u{E958}";
    pub const CPU: &str = "\u{E950}";
    pub const MEMORY: &str = "\u{E964}";
    pub const DISPLAY: &str = "\u{E7F4}";
    pub const UP: &str = "\u{E74A}";
    pub const DOWN: &str = "\u{E74B}";
    pub const TRASH: &str = "\u{E74D}";
}

pub fn icon(glyph: &'static str, size: f32, color: impl Fn(&Palette) -> Hsla + 'static) -> Text {
    text(glyph).style_with(move |s| {
        let s = s
            .font_family(SharedString::from(FONT_ICON))
            .text_size(px(size))
            .line_height(px(size * 1.15))
            .font_weight(FontWeight(400))
            .letter_spacing(px(0.0))
            .text_color(color(&ui()));
        transition_style(s, 160.0, true)
    })
}

/* ---------------------------------------------------------------- layout */

/// The 56 px band every page starts with, so titles never shift.
pub fn page_heading(
    title: impl IntoReactive<SharedString>,
    subtitle: Option<Rc<dyn Fn() -> String>>,
    children: impl IntoIterator<Item = impl IntoElement>,
) -> impl IntoElement {
    view()
        .h(px(56.0))
        .flex_row()
        .items_center()
        .pl(px(20.0))
        .pr(px(20.0))
        .gap(px(12.0))
        .flex_shrink(0.0)
        .child(
            view()
                .flex_1()
                .gap(px(1.0))
                .child(ui_text(title, 22.0, Weight::Fixed(600), |p| p.text).ellipsis())
                .child(subtitle.map(|subtitle| {
                    ui_text(move || subtitle(), 12.0, Weight::Body, |p| p.muted).ellipsis()
                })),
        )
        .children(children)
}

/// A bordered, pressable toolbar button with an optional glyph.
pub fn tool_button(
    label: impl IntoReactive<SharedString>,
    glyph_text: Option<&'static str>,
    primary: bool,
    disabled: impl IntoReactive<bool>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let disabled_r = disabled.into_reactive();
    let pad = 12.0;
    let disabled_for_press = disabled_r.clone();
    let disabled_for_style = disabled_r.clone();
    let base = view()
        .role(AccessibilityRole::Button)
        .h(px(32.0))
        .px(px(pad))
        .rounded(px(5.0))
        .flex_row()
        .items_center()
        .gap(px(7.0))
        .bg(move || {
            if primary {
                ui().accent
            } else {
                transparent_black()
            }
        })
        .style_when(move || disabled_for_style.get(), |s| s.opacity(0.45))
        .hover(move |s| s.bg(move || if primary { ui().accent } else { ui().hover }))
        .active(|s| s.opacity(0.7))
        .motion(140.0)
        .on_press(move || {
            if !disabled_for_press.get() {
                on_press();
            }
        });
    let base = if primary {
        base
    } else {
        base.border_1().border_color(move || ui().border)
    };
    let base = if let Some(g) = glyph_text {
        base.child(icon(
            g,
            14.0,
            move |p| if primary { p.accent_text } else { p.text },
        ))
    } else {
        base
    };
    base.child(ui_text(label, 13.0, Weight::Body, move |p| {
        if primary { p.accent_text } else { p.text }
    }))
}

/* --------------------------------------------------------------- columns */

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub key: String,
    pub label: String,
    /// Points; `0` makes the column flexible between `min_width` and `max_width`.
    pub width: f32,
    /// The least width a flexible column keeps before the table scrolls.
    pub min_width: Option<f32>,
    /// The widest a flexible column grows; longer text is ellipsized.
    pub max_width: Option<f32>,
    pub align_right: bool,
}

impl Column {
    pub fn fixed(key: &str, label: impl Into<String>, width: f32) -> Self {
        Self {
            key: key.to_owned(),
            label: label.into(),
            width,
            min_width: None,
            max_width: None,
            align_right: false,
        }
    }

    pub fn right(key: &str, label: impl Into<String>, width: f32) -> Self {
        Self {
            align_right: true,
            ..Self::fixed(key, label, width)
        }
    }

    pub fn flexible(key: &str, label: impl Into<String>, min_width: f32, max_width: f32) -> Self {
        Self {
            key: key.to_owned(),
            label: label.into(),
            width: 0.0,
            min_width: Some(min_width),
            max_width: Some(max_width),
            align_right: false,
        }
    }
}

pub const ROW_PADDING: f32 = 12.0;
pub const COLUMN_MIN_WIDTH: f32 = 48.0;
pub const COLUMN_MAX_WIDTH: f32 = 800.0;

/// Resolves flexible columns (`width: 0`) against the space `available` has
/// for columns: they start at `minWidth`, grow in proportion to their
/// `maxWidth` caps, and anything past every cap goes to the first flexible
/// column. When even the minimums do not fit, the columns keep their
/// minimums and the table becomes wider than the viewport.
pub fn resolve_columns(columns: &[Column], available: f32) -> Vec<Column> {
    let min_of = |column: &Column| column.min_width.unwrap_or(140.0);
    let max_of = |column: &Column| min_of(column).max(column.max_width.unwrap_or(420.0));
    let flex: Vec<usize> = columns
        .iter()
        .enumerate()
        .filter(|(_, column)| column.width <= 0.0)
        .map(|(index, _)| index)
        .collect();
    let fixed_total: f32 = columns
        .iter()
        .map(|column| {
            if column.width > 0.0 {
                column.width
            } else {
                0.0
            }
        })
        .sum();
    let min_total: f32 = fixed_total + flex.iter().map(|&i| min_of(&columns[i])).sum::<f32>();
    let target = available.max(min_total);
    let mut widths: Vec<Option<f32>> = columns
        .iter()
        .map(|column| (column.width > 0.0).then_some(column.width))
        .collect();
    if !flex.is_empty() {
        let mut remaining = target - min_total;
        let capacities: Vec<f32> = flex
            .iter()
            .map(|&i| max_of(&columns[i]) - min_of(&columns[i]))
            .collect();
        let capacity_total: f32 = capacities.iter().sum();
        if remaining > 0.0 && capacity_total > 0.0 {
            let share = remaining.min(capacity_total);
            for (slot, &index) in flex.iter().enumerate() {
                widths[index] =
                    Some(min_of(&columns[index]) + share * capacities[slot] / capacity_total);
            }
            remaining -= share;
        } else {
            for &index in &flex {
                widths[index] = Some(min_of(&columns[index]));
            }
        }
        if remaining > 0.0 {
            let first = flex[0];
            let current = widths[first].unwrap_or_else(|| min_of(&columns[first]));
            widths[first] = Some(current + remaining);
        }
    }
    columns
        .iter()
        .enumerate()
        .map(|(index, column)| Column {
            width: widths[index]
                .unwrap_or(if column.width > 0.0 {
                    column.width
                } else {
                    min_of(column)
                })
                .round(),
            ..column.clone()
        })
        .collect()
}

/// The whole row box: the columns plus their side padding.
pub fn table_row_width(columns: &[Column]) -> f32 {
    columns.iter().map(|column| column.width).sum::<f32>() + ROW_PADDING * 2.0
}

/// One table's column preferences: the user's column order and the widths
/// they dragged, kept in nsh Storage under `columns:<id>`.
#[derive(Clone)]
pub struct ColumnLayout {
    id: &'static str,
    columns: fn() -> Vec<Column>,
    order: Signal<Vec<String>>,
    widths: Signal<HashMap<String, f32>>,
}

impl ColumnLayout {
    pub fn new(id: &'static str, columns: fn() -> Vec<Column>) -> Self {
        let order = signal(Vec::<String>::new());
        let widths = signal(HashMap::<String, f32>::new());
        if let Some(raw) = Storage::get_item(&format!("columns:{id}"))
            && let Ok(data) = serde_json::from_str::<serde_json::Value>(&raw)
        {
            if let Some(saved_order) = data.get("order").and_then(|v| v.as_array()) {
                order.set(
                    saved_order
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect(),
                );
            }
            if let Some(saved_widths) = data.get("widths").and_then(|v| v.as_object()) {
                let mut clean = HashMap::new();
                for (key, value) in saved_widths {
                    if let Some(number) = value.as_f64()
                        && number.is_finite()
                    {
                        clean.insert(
                            key.clone(),
                            (number.round() as f32).clamp(COLUMN_MIN_WIDTH, COLUMN_MAX_WIDTH),
                        );
                    }
                }
                widths.set(clean);
            }
        }
        Self {
            id,
            columns,
            order,
            widths,
        }
    }

    fn save(&self) {
        let order = self.order.get_untracked();
        let widths = self.widths.get_untracked();
        if let Ok(json) = serde_json::to_string(&serde_json::json!({
            "order": order,
            "widths": widths,
        })) {
            let _ = Storage::set_item(format!("columns:{}", self.id), json);
        }
    }

    fn ordered(&self) -> Vec<Column> {
        let base = (self.columns)();
        let keys = self.order.get();
        if keys.is_empty() {
            return base;
        }
        let mut by_key: HashMap<String, Column> =
            base.iter().cloned().map(|c| (c.key.clone(), c)).collect();
        let mut out = Vec::with_capacity(base.len());
        for key in &keys {
            if let Some(column) = by_key.remove(key) {
                out.push(column);
            }
        }
        // Columns added to the definition later follow the saved ones.
        for column in base {
            if by_key.contains_key(&column.key) {
                out.push(column);
            }
        }
        out
    }

    pub fn layout(&self, available: f32) -> Vec<Column> {
        let overrides = self.widths.get();
        let cols: Vec<Column> = self
            .ordered()
            .into_iter()
            .map(|mut column| {
                if let Some(width) = overrides.get(&column.key) {
                    if column.width <= 0.0 {
                        // A dragged flexible column keeps absorbing the
                        // window's spare width: the drag sets its minimum,
                        // not a fixed size.
                        let min = *width;
                        column.min_width = Some(min);
                        column.max_width = Some(column.max_width.unwrap_or(420.0).max(min));
                    } else {
                        column.width = *width;
                        column.min_width = None;
                        column.max_width = None;
                    }
                }
                column
            })
            .collect();
        resolve_columns(&cols, available)
    }

    pub fn move_column(&self, key: &str, to_index: usize) {
        let mut keys: Vec<String> = self.ordered().into_iter().map(|c| c.key).collect();
        let Some(from) = keys.iter().position(|k| k == key) else {
            return;
        };
        let target = to_index.min(keys.len().saturating_sub(1));
        if from == target {
            return;
        }
        let removed = keys.remove(from);
        keys.insert(target, removed);
        self.order.set(keys);
        self.save();
    }

    pub fn resize(&self, key: &str, width: f32, commit: bool) {
        if !width.is_finite() {
            return;
        }
        let next = width.round().clamp(COLUMN_MIN_WIDTH, COLUMN_MAX_WIDTH);
        let mut widths = self.widths.get_untracked();
        widths.insert(key.to_owned(), next);
        self.widths.set(widths);
        if commit {
            self.save();
        }
    }
}

/* ------------------------------------------------------------ table head */

fn drop_index(columns: &[Column], key: &str, dx: f32) -> i32 {
    let Some(from) = columns.iter().position(|c| c.key == key) else {
        return -1;
    };
    let mut start = 0.0;
    for column in columns.iter().take(from) {
        start += column.width;
    }
    let center = start + columns[from].width / 2.0 + dx;
    let mut acc = 0.0;
    for (index, column) in columns.iter().enumerate() {
        if center < acc + column.width {
            return index as i32;
        }
        acc += column.width;
    }
    columns.len() as i32 - 1
}

fn drop_boundary(columns: &[Column], key: &str, dx: f32) -> i32 {
    let Some(from) = columns.iter().position(|c| c.key == key) else {
        return -1;
    };
    let target = drop_index(columns, key, dx);
    if target < 0 || target == from as i32 {
        return -1;
    }
    if target <= from as i32 {
        target
    } else {
        target + 1
    }
}

fn drag_from_x(columns: &[Column], key: &str) -> f32 {
    let mut x = ROW_PADDING;
    for column in columns {
        if column.key == key {
            return x;
        }
        x += column.width;
    }
    -1.0
}

/// One header band for every table in the app. Drag a title to move its
/// column; drag the column's edge to resize it.
pub fn table_head(
    columns: Memo<Vec<Column>>,
    sort: impl Fn() -> String + Copy + 'static,
    descending: impl Fn() -> bool + Copy + 'static,
    on_sort: impl Fn(&str) + 'static,
    controller: Option<ColumnLayout>,
) -> impl IntoElement {
    let drag_key = signal(String::new());
    let drag_dx = signal(0.0_f32);
    let drag_origin_x = signal(-1.0_f32);
    let drag_origin_y = signal(-1.0_f32);
    let resizing_key = signal(String::new());
    let resize_dx = signal(0.0_f32);
    let drag_press_x = signal(0.0_f32);
    let drag_press_y = signal(0.0_f32);
    let drag_dy = signal(0.0_f32);
    let resize_press_x = signal(0.0_f32);
    let suppress_sort = signal(false);

    let on_sort: Rc<dyn Fn(&str)> = Rc::new(on_sort);

    let ctrl_for_finish = controller.clone();
    let finish_drag = move || {
        let key = drag_key.get_untracked();
        if !key.is_empty() {
            let list = columns.get_untracked();
            let from = list.iter().position(|c| c.key == key);
            let target = drop_index(&list, &key, drag_dx.get_untracked());
            if let (Some(from), Some(ctrl)) = (from, ctrl_for_finish.clone())
                && target >= 0
                && target as usize != from
            {
                ctrl.move_column(&key, target as usize);
            }
        }
        drag_key.set(String::new());
        drag_dx.set(0.0);
        drag_dy.set(0.0);
        drag_origin_x.set(-1.0);
        drag_origin_y.set(-1.0);
    };
    let finish_drag = Rc::new(finish_drag);

    let reset_drag = move || {
        drag_key.set(String::new());
        drag_dx.set(0.0);
        drag_dy.set(0.0);
        drag_origin_x.set(-1.0);
        drag_origin_y.set(-1.0);
        resizing_key.set(String::new());
        resize_dx.set(0.0);
    };

    let header = view()
        .h(px(34.0))
        .flex_row()
        .items_center()
        .bg(move || ui().subtle)
        .border_b_1()
        .border_color(move || ui().border)
        .pl(px(ROW_PADDING))
        .pr(px(ROW_PADDING))
        .flex_shrink(0.0)
        .relative()
        .w(move || px(table_row_width(&columns.get())));

    // The dragged column's original box, washed in the accent.
    let mut header = header.child(when(
        move || {
            let key = drag_key.get();
            !key.is_empty() && drag_from_x(&columns.get(), &key) >= 0.0
        },
        move || {
            view()
                .pointer_events(PointerEvents::None)
                .absolute()
                .top_0()
                .bottom_0()
                .w(move || {
                    let list = columns.get();
                    let key = drag_key.get();
                    px(list
                        .iter()
                        .find(|c| c.key == key)
                        .map(|c| c.width)
                        .unwrap_or(0.0))
                })
                .left(move || px(drag_from_x(&columns.get(), &drag_key.get()).max(0.0)))
                .bg(move || ui().accent)
                .opacity(0.18)
        },
    ));

    // The cells, keyed by column key so drags reorder them in place.
    header = header.child(each(
        columns,
        |column: &Column| column.key.clone(),
        move |column, index| {
            let key = untracked(|| column.get().key);
            let align_right = untracked(|| column.get().align_right);
            let hovered = signal(false);
            let press_key = key.clone();
            let grant_key = key.clone();
            let resize_key = key.clone();
            let resize_key2 = key.clone();
            let sort_ref = on_sort.clone();
            let ctrl_for_drag = controller.clone();
            let ctrl_for_claim = controller.clone();
            let ctrl_for_resize = controller.clone();
            let ctrl_for_resize_claim = controller.clone();
            let ctrl_for_resize_release = controller.clone();
            let finish = finish_drag.clone();
            let sort_click = sort_ref.clone();
            let reset = reset_drag;

            let mut cell_view = view()
                .test_id(&format!("colhead-{key}"))
                .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
                .on_mouse_leave(move |_: &MouseEvent| hovered.set(false))
                .on_press(move || {
                    if !suppress_sort.get_untracked() {
                        sort_click(&press_key);
                    }
                })
                .on_touch(move |event: &TouchEvent| {
                    if event.phase == NshTouchPhase::Start
                        && let Some(point) = event.points.first()
                    {
                        drag_press_x.set(point.page.x.0);
                        drag_press_y.set(point.page.y.0);
                    }
                })
                .claim_touches(TouchClaim::on_move().block_native(true).ask(
                    move |request: &ClaimRequest| {
                        let delta = request.event.gesture.delta;
                        if ctrl_for_claim.is_some()
                            && delta.x.0.abs() > 5.0
                            && delta.x.0.abs() > delta.y.0.abs()
                        {
                            request.claim();
                        }
                    },
                ))
                .keep_touches(true)
                .on_responder_grant(move |event: &ResponderEvent| {
                    if ctrl_for_drag.is_some() {
                        suppress_sort.set(true);
                        drag_key.set(grant_key.clone());
                        drag_dx.set(0.0);
                        drag_dy.set(0.0);
                        drag_origin_x.set(event.page.x.0 - event.location.x.0);
                        drag_origin_y.set(event.page.y.0 - event.location.y.0);
                    }
                })
                .on_responder_move(move |event: &ResponderEvent| {
                    drag_dx.set(event.page.x.0 - drag_press_x.get_untracked());
                    drag_dy.set(event.page.y.0 - drag_press_y.get_untracked());
                })
                .on_responder_release(move |event: &ResponderEvent| {
                    drag_dx.set(event.page.x.0 - drag_press_x.get_untracked());
                    drag_dy.set(event.page.y.0 - drag_press_y.get_untracked());
                    finish();
                })
                .on_responder_terminate(move |_: &ResponderEvent| reset())
                .cursor(if controller.is_some() {
                    Cursor::Grab
                } else {
                    Cursor::Default
                })
                .w(move || px(column.get().width))
                .flex_shrink_0()
                .flex_row()
                .items_center()
                .h_full()
                .gap(px(4.0))
                .pl(px(4.0))
                .pr(px(8.0))
                .relative()
                .motion_colors(140.0)
                .hover(|s| s.opacity(0.75));

            if align_right {
                cell_view = cell_view.justify_end();
            }

            cell_view = cell_view
                .child(
                    ui_text(
                        move || column.get().label.clone(),
                        12.0,
                        Weight::Dynamic(Rc::new(move || {
                            if sort() == column.get().key {
                                600
                            } else {
                                crate::theme::body_weight().0
                            }
                        })),
                        move |p| {
                            if sort() == column.get().key {
                                p.text
                            } else {
                                p.muted
                            }
                        },
                    )
                    .ellipsis(),
                )
                .child(when(
                    move || sort() == column.get().key,
                    move || {
                        icon(
                            if descending() { glyph::DOWN } else { glyph::UP },
                            9.0,
                            |p| p.muted,
                        )
                    },
                ));

            if controller.is_some() {
                cell_view = cell_view.child(
                    view()
                        .test_id(&format!("colresize-{resize_key}"))
                        .cursor(Cursor::ColResize)
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right_0()
                        .w(px(8.0))
                        .z_index(3)
                        .on_touch(move |event: &TouchEvent| {
                            if event.phase == NshTouchPhase::Start
                                && let Some(point) = event.points.first()
                            {
                                resize_press_x.set(point.page.x.0);
                            }
                        })
                        .claim_touches(TouchClaim::on_move().block_native(true).ask(
                            move |request: &ClaimRequest| {
                                if ctrl_for_resize_claim.is_some()
                                    && request.event.gesture.delta.x.0.abs() > 1.0
                                {
                                    request.claim();
                                }
                            },
                        ))
                        .keep_touches(true)
                        .on_responder_grant(move |_: &ResponderEvent| {
                            if ctrl_for_resize.is_some() {
                                resizing_key.set(resize_key2.clone());
                                resize_dx.set(0.0);
                            }
                        })
                        .on_responder_move(move |event: &ResponderEvent| {
                            resize_dx.set(event.page.x.0 - resize_press_x.get_untracked());
                        })
                        .on_responder_release(move |event: &ResponderEvent| {
                            if let Some(ctrl) = &ctrl_for_resize_release {
                                let dx = event.page.x.0 - resize_press_x.get_untracked();
                                let width = column.get_untracked().width + dx;
                                ctrl.resize(&resize_key, width, true);
                            }
                            resizing_key.set(String::new());
                            resize_dx.set(0.0);
                        })
                        .on_responder_terminate(move |_: &ResponderEvent| {
                            resizing_key.set(String::new());
                            resize_dx.set(0.0);
                        }),
                );
            }

            cell_view = cell_view.child(when(
                move || index.get() + 1 < columns.with(Vec::len),
                move || {
                    view()
                        .test_id(&format!("col-divider-{key}"))
                        .pointer_events(PointerEvents::None)
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(1.0))
                        .bg(move || {
                            if hovered.get() {
                                ui().accent
                            } else {
                                ui().border
                            }
                        })
                        .motion(140.0)
                },
            ));

            cell_view
        },
    ));

    // The insertion line while a column is dragged over another.
    header = header.child(when(
        move || {
            let key = drag_key.get();
            !key.is_empty() && drop_boundary(&columns.get(), &key, drag_dx.get()) >= 0
        },
        move || {
            view()
                .pointer_events(PointerEvents::None)
                .absolute()
                .top_0()
                .bottom_0()
                .left(move || {
                    let list = columns.get();
                    let key = drag_key.get();
                    let boundary = drop_boundary(&list, &key, drag_dx.get());
                    if boundary < 0 {
                        return px(0.0);
                    }
                    let mut x = ROW_PADDING;
                    for column in list.iter().take(boundary as usize) {
                        x += column.width;
                    }
                    px(x - 1.0)
                })
                .w(px(2.0))
                .bg(move || ui().accent)
        },
    ));

    // The floating chip that follows the pointer while dragging.
    let ghost_key = drag_key;
    let ghost_dx = drag_dx;
    let ghost_dy_for_ghost = drag_dy;
    let ghost_ox = drag_origin_x;
    let ghost_oy = drag_origin_y;
    header = header.child(when(
        move || {
            let key = ghost_key.get();
            !key.is_empty() && ghost_ox.get() >= 0.0
        },
        move || {
            overlay().child(
                view()
                    .test_id("col-drag-ghost")
                    .pointer_events(PointerEvents::None)
                    .absolute()
                    .left(move || px(ghost_ox.get() + ghost_dx.get()))
                    .top(move || px(ghost_oy.get() + ghost_dy_for_ghost.get()))
                    .w(move || {
                        let list = columns.get();
                        let key = ghost_key.get();
                        px(list
                            .iter()
                            .find(|c| c.key == key)
                            .map(|c| c.width.max(60.0))
                            .unwrap_or(60.0))
                    })
                    .h(px(34.0))
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .pl(px(8.0))
                    .pr(px(8.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(move || ui().accent)
                    .bg(move || ui().card)
                    .opacity(0.96)
                    .shadow([BoxShadow {
                        offset_y: px(4.0),
                        blur: px(12.0),
                        color: col(0x000000).opacity(0.25).into(),
                        ..BoxShadow::default()
                    }])
                    .child(
                        ui_text(
                            move || {
                                let list = columns.get();
                                let key = ghost_key.get();
                                list.iter()
                                    .find(|c| c.key == key)
                                    .map(|c| c.label.clone())
                                    .unwrap_or_default()
                            },
                            12.0,
                            Weight::Fixed(600),
                            |p| p.text,
                        )
                        .ellipsis(),
                    )
                    .child(when(
                        move || {
                            let key = ghost_key.get();
                            !key.is_empty() && key == sort()
                        },
                        move || {
                            icon(
                                if descending() { glyph::DOWN } else { glyph::UP },
                                9.0,
                                |p| p.muted,
                            )
                        },
                    )),
            )
        },
    ));

    // The preview line while a column edge is dragged.
    header.child(when(
        move || !resizing_key.get().is_empty(),
        move || {
            view()
                .pointer_events(PointerEvents::None)
                .absolute()
                .top_0()
                .bottom_0()
                .left(move || {
                    let list = columns.get();
                    let key = resizing_key.get();
                    let Some(index) = list.iter().position(|c| c.key == key) else {
                        return px(0.0);
                    };
                    let width = (list[index].width + resize_dx.get())
                        .clamp(COLUMN_MIN_WIDTH, COLUMN_MAX_WIDTH);
                    let mut x = ROW_PADDING;
                    for column in list.iter().take(index) {
                        x += column.width;
                    }
                    px(x + width - 1.0)
                })
                .w(px(2.0))
                .bg(move || ui().accent)
        },
    ))
}

/* --------------------------------------------------------------- surface */

/// The rounded, bordered surface a table sits in, with its horizontal
/// scroller, header band and virtualized list.
#[allow(clippy::too_many_arguments)]
pub fn table_frame(
    frame_width: Signal<f32>,
    scroll_id: &'static str,
    columns: Memo<Vec<Column>>,
    controller: ColumnLayout,
    sort: impl Fn() -> String + Copy + 'static,
    descending: impl Fn() -> bool + Copy + 'static,
    on_sort: impl Fn(&str) + 'static,
    list: impl IntoElement,
) -> impl IntoElement {
    view()
        .flex_1()
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(8.0))
        .overflow_hidden()
        .bg(move || ui().page)
        .on_layout(move |bounds: &Bounds<Points>| frame_width.set(bounds.size.width.0 - 2.0))
        .child(
            scroll().horizontal().flex_1().test_id(scroll_id).child(
                view()
                    .flex_col()
                    .w(move || px(table_row_width(&columns.get())))
                    .flex_grow(1.0)
                    .child(table_head(
                        columns,
                        sort,
                        descending,
                        on_sort,
                        Some(controller),
                    ))
                    .child(list),
            ),
        )
}

/* ---------------------------------------------------------------- cells */

/// One table cell: fixed width, truncated text, optional heat background.
pub fn cell(
    width: impl Fn() -> f32 + 'static,
    text: impl IntoReactive<SharedString>,
    right: bool,
    muted: impl Fn() -> bool + 'static,
    strong: bool,
    background: impl Fn() -> Hsla + 'static,
) -> View {
    let weight = if strong {
        Weight::Fixed(600)
    } else {
        Weight::Body
    };
    let base = view()
        .w(move || px(width()))
        .flex_shrink_0()
        .h_full()
        .pl(px(4.0))
        .pr(px(4.0))
        .flex_row()
        .items_center()
        .bg(background);
    let base = if right { base.justify_end() } else { base };
    base.child(
        ui_text(
            text,
            13.0,
            weight,
            move |p| {
                if muted() { p.muted } else { p.text }
            },
        )
        .ellipsis(),
    )
}

/// A letter tile, for rows whose executable has no icon.
pub fn letter_tile(name: impl IntoReactive<SharedString>, size: f32) -> impl IntoElement {
    let name = name.into_reactive();
    let name_letter = name.clone();
    let name_bg = name.clone();
    let letter = move || {
        let value = name_letter.get();
        let trimmed = strip_exe(&value);
        trimmed
            .chars()
            .next()
            .map(|c| c.to_uppercase().collect::<String>())
            .unwrap_or_else(|| "?".to_owned())
    };
    view()
        .w(px(size))
        .h(px(size))
        .rounded(px(size * 0.22))
        .bg(move || col(tile_color(&name_bg.get())))
        .items_center()
        .justify_center()
        .child(text(letter).style_with(move |s| {
            let mut s = s
                .text_size(px(size * 0.55))
                .font_weight(FontWeight(600))
                .letter_spacing(px(tracking()))
                .text_color(col(0xFFFFFF));
            if let Some(family) = ui_font() {
                s = s.font_family(SharedString::from(family));
            }
            s
        }))
}

/// `name` without a trailing `.exe`, in any casing.
fn strip_exe(value: &str) -> &str {
    if value.len() >= 4
        && value.is_char_boundary(value.len() - 4)
        && value[value.len() - 4..].eq_ignore_ascii_case(".exe")
    {
        &value[..value.len() - 4]
    } else {
        value
    }
}

/// The 20 px process icon, with the letter tile as its fallback.
pub fn proc_icon(
    exe: impl IntoReactive<SharedString>,
    name: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    let exe = exe.into_reactive();
    let name = name.into_reactive();
    let icon_url = {
        let exe = exe.clone();
        move || exe_icon(&exe.get())
    };
    let cond_url = icon_url.clone();
    let img_url = icon_url.clone();
    let name_tile = name.clone();
    view().w(px(20.0)).h(px(20.0)).child(
        when(
            move || !cond_url().is_empty(),
            move || {
                let img_url = img_url.clone();
                image(move || SharedString::from(img_url()))
                    .w(px(20.0))
                    .h(px(20.0))
            },
        )
        .otherwise(move || letter_tile(name_tile.clone(), 20.0)),
    )
}

/// A keyframe timing as `t` with another duration.
pub fn with_duration(mut timing: KeyframeTiming, ms: f32) -> KeyframeTiming {
    timing.duration_ms = ms;
    timing
}

/// The rounded card the detail panes use.
pub fn card(
    title: Option<impl IntoReactive<SharedString>>,
    children: impl IntoIterator<Item = impl IntoElement>,
) -> impl IntoElement {
    view()
        .bg(move || ui().card)
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(8.0))
        .p(px(14.0))
        .gap(px(10.0))
        .child(title.map(|title| ui_text(title, 13.0, Weight::Fixed(600), |p| p.text)))
        .children(children)
}

/// A label-over-value pair, as the detail cards lay them out.
pub fn field(
    label: impl IntoReactive<SharedString>,
    value: impl IntoReactive<SharedString>,
) -> impl IntoElement {
    // Values truncate instead of wrapping, so a long command line cannot
    // change a card's height.
    view()
        .gap(px(2.0))
        .min_w(px(180.0))
        .flex_grow(1.0)
        .child(ui_text(label, 12.0, Weight::Body, |p| p.muted).ellipsis())
        .child(ui_text(value, 13.0, Weight::Body, |p| p.text).ellipsis())
}

pub type FieldValue = Rc<dyn Fn() -> String>;

/// One fact of the selected-row bar.
pub struct BarField {
    pub label: SharedString,
    pub value: FieldValue,
}

/// The one-line bar a page puts under its table: the selected row's facts,
/// scrolling sideways instead of growing taller.
pub fn details_bar(
    icon_el: impl IntoElement,
    title: impl IntoReactive<SharedString>,
    fields: Vec<BarField>,
) -> impl IntoElement {
    view()
        .test_id("details-bar")
        .h(px(56.0))
        .flex_shrink_0()
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(8.0))
        .bg(move || ui().card)
        .pl(px(12.0))
        .pr(px(10.0))
        .child(icon_el)
        .child(
            ui_text(title, 13.0, Weight::Fixed(600), |p| p.text)
                .flex_shrink_0()
                .ellipsis(),
        )
        .child(
            scroll().horizontal().flex_1().child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(18.0))
                    .children(fields.into_iter().map(|field| {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(5.0))
                            .child(ui_text(field.label, 11.0, Weight::Body, |p| p.muted).ellipsis())
                            .child(
                                ui_text(move || (field.value)(), 12.0, Weight::Body, |p| p.text)
                                    .ellipsis(),
                            )
                    })),
            ),
        )
}

/// The empty state a page shows before its data arrives.
pub fn empty(text: impl IntoReactive<SharedString>) -> impl IntoElement {
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .child(ui_text(text, 13.0, Weight::Body, |p| p.muted))
}

/// The hint bubble icon buttons show on hover: a real tooltip surface with
/// its own fill, border and shadow. A bare `text(..)` tooltip is drawn as
/// loose text over the page with no chrome at all.
pub fn hint(content: impl IntoReactive<SharedString>) -> AnyElement {
    let content = content.into_reactive();
    view()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(5.0))
        .bg(move || {
            if ui().dark {
                col(0x3A3A3A)
            } else {
                col(0x2B2B2B)
            }
        })
        .border_1()
        .border_color(move || ui().border)
        .shadow([BoxShadow {
            offset_y: px(2.0),
            blur: px(8.0),
            color: col(0x000000).opacity(0.28).into(),
            ..BoxShadow::default()
        }])
        .child(ui_text(
            move || content.get(),
            12.0,
            Weight::Body,
            |_| col(0xFFFFFF),
        ))
        .into_element()
}

/// A toast pinned to the bottom of the window.
pub fn toast_bubble(
    text: impl IntoReactive<SharedString>,
    error: impl IntoReactive<bool>,
) -> impl IntoElement {
    let enter = if crate::theme::animations_enabled() {
        motion().entering(
            MotionPreset::FadeInUp
                .spec()
                .timing(|t| with_duration(t, 180.0)),
        )
    } else {
        motion()
    };
    let text = text.into_reactive();
    let error = error.into_reactive();
    view()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(20.0))
        .items_center()
        .child(
            view()
                .px(px(16.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .bg(move || {
                    if ui().dark {
                        col(0x3A3A3A)
                    } else {
                        col(0x2B2B2B)
                    }
                })
                .border_1()
                .border_color(move || {
                    if error.get() {
                        ui().danger
                    } else {
                        ui().border
                    }
                })
                .bind_motion(&enter)
                .child(ui_text(
                    move || text.get(),
                    13.0,
                    Weight::Body,
                    |_| col(0xFFFFFF),
                )),
        )
}
