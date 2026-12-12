//! Scaffolding shared by the hand-drawn list pages (services, startup apps, app
//! history, users, connections).
//!
//! Every one of them is the same shape — heading band, column headers, a
//! scrolling list of zebra-striped rows and an empty-state line — so that shell
//! lives here and the pages only supply their cells and their context menu.

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Theme, h_flex, menu::PopupMenuItem, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::TaskManager;
use crate::i18n;
use crate::ui::{row_bg, row_hover};
use crate::z::zp;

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
            v_flex().flex_1().min_w_0().min_h_0().child(header).child(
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
