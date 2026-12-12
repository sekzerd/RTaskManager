//! Shared page chrome: the heading band, list column headers and the row tints
//! every page draws, so switching pages never shifts the title or the striping.

use gpui_kit::component::{Theme, h_flex};
use gpui_kit::*;

use crate::z::zp;

/// The 56px heading band every page opens with: one title, one left margin
/// (20px) and one vertical rhythm, so switching pages never shifts the title.
/// Callers append a subtitle or toolbar through `.child()`.
pub(crate) fn page_heading(title: impl Into<SharedString>) -> Div {
    h_flex()
        .w_full()
        .h(zp(56.))
        .flex_shrink_0()
        .px_5()
        .gap_3()
        .items_center()
        .child(
            div()
                .text_size(zp(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.into()),
        )
}

/// Muted counter next to a page title, e.g. "132 processes".
pub(crate) fn page_subtitle(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(zp(12.))
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// Background of one list row: the same alternating tint the Details table
/// gets from `DataTable::stripe(true)`, with a blue wash for the selected
/// row.
pub(crate) fn row_bg(theme: &Theme, row_ix: usize, selected: bool) -> Hsla {
    if selected {
        theme.blue.opacity(0.10)
    } else if row_ix % 2 == 1 {
        theme.tokens.table_even.color
    } else {
        gpui_kit::transparent_white()
    }
}

/// Hover tint for a list row that is not selected.
pub(crate) fn row_hover(theme: &Theme) -> Hsla {
    theme.tokens.table_hover.color
}
