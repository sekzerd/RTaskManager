//! Scaffolding shared by the hand-drawn list pages (services, startup apps, app
//! history, users, connections).
//!
//! Every one of them is the same shape — heading band, column headers, a
//! scrolling list of zebra-striped rows and an empty-state line — so that shell
//! lives here, together with the column header that can be dragged to reorder
//! the columns and clicked to sort the page.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Icon, Theme, menu::PopupMenuItem};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;
use crate::ui::{row_bg, row_hover};
use crate::z::zp;

/// One column of a hand-drawn list: its stable id, its label and how wide it
/// is. The id is what settings.json stores, so renaming a label never loses a
/// saved layout.
#[derive(Clone, Copy)]
pub(crate) struct ListColumn {
    pub key: &'static str,
    /// English source key, translated at paint time so a language switch
    /// relabels the header without rebuilding it.
    pub label: &'static str,
    /// Fixed width; `0.0` lets the column absorb the remaining space.
    pub width: f32,
    /// Numbers stack on the right, the way Task Manager prints metrics.
    pub right: bool,
}

impl ListColumn {
    pub(crate) const fn new(key: &'static str, label: &'static str, width: f32, right: bool) -> Self {
        Self {
            key,
            label,
            width,
            right,
        }
    }
}

/// The dragged column header: which table it came from and which column it is.
#[derive(Clone, Copy)]
pub(crate) struct HeaderDrag {
    pub table: &'static str,
    pub key: &'static str,
    pub label: &'static str,
}

/// The ghost that follows the pointer while a column header is dragged.
struct HeaderGhost {
    label: SharedString,
}

impl Render for HeaderGhost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded(zp(4.))
            .bg(cx.theme().tokens.table_head)
            .text_color(cx.theme().muted_foreground)
            .border_1()
            .border_color(cx.theme().border)
            .shadow_md()
            .child(self.label.clone())
    }
}

/// Heading band, column headers and the scrolling row list of one page.
///
/// `heading` is a `page_heading(..)` the caller may extend with a subtitle or
/// toolbar buttons. `empty` is drawn instead of the rows when the list is empty.
pub(crate) fn list_page(
    theme: &Theme,
    heading: Div,
    header: impl IntoElement,
    list_id: &'static str,
    empty: Option<&'static str>,
    rows: Vec<AnyElement>,
) -> Div {
    v_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .child(heading)
        .child(
            // The list is one framed surface, the way `DataTable` frames the
            // Details table: one hairline border, the palette's radius and the
            // header band capped into the top edge, so the header's border is
            // closed on all four sides instead of trailing off at the page edge.
            v_flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .bg(theme.tokens.table)
                .child(header)
                .child(
                    v_flex()
                        .id(list_id)
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .overflow_y_scroll()
                        .bg(theme.tokens.table)
                        .px_3()
                        .when_some(empty, |this, text| {
                            this.child(
                                div()
                                    .p_6()
                                    .text_color(theme.muted_foreground)
                                    .child(i18n::tr(text)),
                            )
                        })
                        .children(rows),
                ),
        )
}

/// The column header band of a list page.
///
/// `order` is the persisted display order, `sort` the active sort column and
/// direction, `app` the owning entity (the header outlives a rebuild, so it is
/// upgraded at click time). Clicking a label cycles ascending → descending →
/// unsorted; dragging a label onto another column moves it there.
pub(crate) fn list_header(
    theme: &Theme,
    table: &'static str,
    columns: &'static [ListColumn],
    order: &[String],
    sort: Option<(String, bool)>,
    app: &Option<WeakEntity<TaskManager>>,
) -> impl IntoElement {
    let ordered = order
        .iter()
        .filter_map(|key| columns.iter().find(|column| column.key == key.as_str()))
        .collect::<Vec<_>>();

    h_flex()
        .w_full()
        .min_w_0()
        .h(zp(34.))
        .flex_shrink_0()
        // The row shell already insets its cells by 12px, so the band insets 8px
        // and every header label gets 4px of its own: label and body text share
        // one left edge instead of drifting 4px apart.
        .px_2()
        .items_center()
        // Same tinted band the Details table gets from `DataTable`, so a list
        // header reads as a table header rather than page chrome. Its top
        // corners follow the frame's radius, as `DataTable`'s header does.
        .bg(theme.tokens.table_head)
        .rounded_tl(theme.radius)
        .rounded_tr(theme.radius)
        .border_b_1()
        .border_color(theme.tokens.table_row_border.color)
        .children(
            ordered
                .into_iter()
                .map(|column| header_cell(theme, table, column, &sort, app)),
        )
        .into_any_element()
}

/// One column-header label: the single definition of the header type every
/// table in the app shares, so the hand-drawn lists and the Details page's
/// `DataTable` cannot drift apart again.
///
/// Unsorted labels are muted; the column being sorted turns solid and semibold,
/// which reads as "this list is ordered by me" without a second accent colour.
pub(crate) fn header_label(theme: &Theme, label: impl Into<SharedString>, sorted: bool) -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .text_size(zp(12.))
        .text_color(if sorted {
            theme.foreground
        } else {
            theme.table_head_foreground
        })
        .font_weight(if sorted {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .child(label.into())
}

fn header_cell(
    theme: &Theme,
    table: &'static str,
    column: &ListColumn,
    sort: &Option<(String, bool)>,
    app: &Option<WeakEntity<TaskManager>>,
) -> AnyElement {
    let descending = sort
        .as_ref()
        .filter(|(key, _)| key == column.key)
        .map(|(_, descending)| *descending);
    let highlight = theme.blue.opacity(0.12);
    let click_app = app.clone();
    let drop_app = app.clone();
    let key = column.key;
    let label = header_label(theme, i18n::tr(column.label), descending.is_some());
    let glyph = descending.map(|descending| {
        Icon::new(if descending {
            IconName::ChevronDown
        } else {
            IconName::ChevronUp
        })
        .size(zp(12.))
        .text_color(theme.blue)
    });

    let mut inner = h_flex()
        .flex_shrink_0()
        .h_full()
        .min_w_0()
        .px_1()
        .gap_1()
        .items_center()
        .cursor_pointer()
        .when(column.right, |this| this.justify_end().pr_5());
    // A right-aligned column keeps its numbers flush with the digits below it,
    // so the sort arrow sits to the left of the label instead of pushing it in.
    inner = if column.right {
        inner.children(glyph).child(label)
    } else {
        inner.child(label).children(glyph)
    };

    let mut cell = inner
        .id(SharedString::from(format!("{table}-head-{key}")))
        .on_click(move |_, _, cx: &mut App| {
            if let Some(app) = click_app.as_ref().and_then(|weak| weak.upgrade()) {
                app.update(cx, |this, cx| this.toggle_column_sort(table, key, cx));
            }
        })
        .on_drag(
            HeaderDrag {
                table,
                key,
                label: column.label,
            },
            |drag, _, _, cx| {
                // Only the header owns the pointer once the drag starts, so the
                // row underneath does not also react to the gesture.
                cx.stop_propagation();
                cx.new(|_| HeaderGhost {
                    label: i18n::tr(drag.label).into(),
                })
            },
        )
        .drag_over::<HeaderDrag>(move |style, drag, _, _| {
            if drag.table == table && drag.key != key {
                style.bg(highlight)
            } else {
                style
            }
        })
        // A press that never moves still sorts; the drag handle and the click
        // share the cell, and gpui only starts the drag past its move threshold.
        .on_drop(move |drag: &HeaderDrag, _, cx: &mut App| {
            if drag.table == table && drag.key != key {
                if let Some(app) = drop_app.as_ref().and_then(|weak| weak.upgrade()) {
                    app.update(cx, |this, cx| this.move_column(table, drag.key, key, cx));
                }
            }
        });

    cell = if column.width <= 0.0 {
        cell.flex_1()
    } else {
        cell.w(zp(column.width))
    };
    cell.into_any_element()
}

/// The shell of one selectable row: zebra striping, hairline separator, hover
/// tint and the selected wash. Callers add the click handler, the context menu
/// and the cells.
pub(crate) fn list_row(
    theme: &Theme,
    id: SharedString,
    height: f32,
    row_ix: usize,
    selected: bool,
) -> Stateful<Div> {
    let hover = row_hover(theme);
    h_flex()
        .id(id)
        .h(zp(height))
        .flex_shrink_0()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(row_bg(theme, row_ix, selected))
        .border_b_1()
        .border_color(theme.border.opacity(0.4))
        .hover(move |this| if selected { this } else { this.bg(hover) })
}

/// Order a row's cells the way the columns are laid out, so a dragged column
/// moves its body cells with it.
///
/// `cells` carries one element per column id; ids missing from `order` keep
/// their relative place at the end.
pub(crate) fn order_cells(
    order: &[String],
    cells: Vec<(&'static str, AnyElement)>,
) -> Vec<AnyElement> {
    let mut out: Vec<(usize, AnyElement)> = Vec::with_capacity(cells.len());
    for (key, element) in cells {
        let position = order
            .iter()
            .position(|id| id == key)
            .unwrap_or(order.len());
        out.push((position, element));
    }
    out.sort_by_key(|(position, _)| *position);
    out.into_iter().map(|(_, element)| element).collect()
}

/// Fixed-width text cell; a width of `0.0` lets it absorb the remaining space.
pub(crate) fn cell(text: impl Into<SharedString>, width: f32) -> Div {
    let cell = div()
        .flex_shrink_0()
        .text_size(zp(12.))
        .overflow_hidden()
        .text_ellipsis()
        .child(text.into());
    if width <= 0.0 {
        cell.flex_1().min_w_0()
    } else {
        cell.w(zp(width))
    }
}

/// A fixed-width cell in the muted colour used for secondary columns.
pub(crate) fn muted_cell(theme: &Theme, text: impl Into<SharedString>, width: f32) -> Div {
    cell(text, width).text_color(theme.muted_foreground)
}

/// Right-aligned numeric cell, the way Task Manager prints metric columns.
pub(crate) fn num_cell(text: impl Into<SharedString>, width: f32) -> Div {
    cell(text, width).pr_4().text_right()
}

/// A coloured letter tile, used where an executable icon is not available.
pub(crate) fn letter_tile(name: &str, color: Hsla, size: f32) -> Div {
    let letter = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    div()
        .size(zp(size))
        .flex_shrink_0()
        .rounded(zp(4.))
        .bg(color.opacity(0.16))
        .flex()
        .items_center()
        .justify_center()
        .text_size(zp(size * 0.55))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color)
        .child(letter)
}

/// The leading name column: an icon, then an ellipsised label.
pub(crate) fn name_cell(
    icon: IconName,
    icon_color: Hsla,
    icon_size: f32,
    width: f32,
    text_size: f32,
    text: impl Into<SharedString>,
) -> Div {
    let label = div()
        .text_size(zp(text_size))
        .overflow_hidden()
        .text_ellipsis()
        .child(text.into());
    let cell = h_flex()
        .flex_shrink_0()
        .gap_3()
        .items_center()
        .child(Icon::new(icon).size(zp(icon_size)).text_color(icon_color))
        .child(label);
    if width <= 0.0 {
        cell.flex_1().min_w_0()
    } else {
        cell.w(zp(width))
    }
}

/// One context-menu entry that dispatches to the owning `TaskManager`.
///
/// The menu outlives the row that opened it, so the app is upgraded from its
/// weak handle at click time; entries survive a rebuild underneath them.
pub(crate) fn menu_item<F>(
    label: &'static str,
    app: &Option<WeakEntity<TaskManager>>,
    handler: F,
) -> PopupMenuItem
where
    F: Fn(&mut TaskManager, &mut Context<TaskManager>) + 'static,
{
    let app = app.clone();
    PopupMenuItem::new(i18n::tr(label)).on_click(move |_, _, cx: &mut App| {
        if let Some(app) = app.as_ref().and_then(|weak| weak.upgrade()) {
            app.update(cx, |this, cx| handler(this, cx));
        }
    })
}

/// A context-menu entry that only copies text, needing no app state.
pub(crate) fn copy_item(label: &'static str, text: String) -> PopupMenuItem {
    PopupMenuItem::new(i18n::tr(label)).on_click(move |_, _, cx: &mut App| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
    })
}
