//! Detail cards shared by the list pages.
//!
//! The Details page introduced the look: a rounded, muted surface with the item
//! name, a muted subtitle, and a grid of label/value pairs. The same card is
//! used at the bottom of the Processes and Details tables and as the side panel
//! of the startup, service, user, connection and app-history tabs, so every
//! page speaks the same visual language.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon, Theme};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::i18n;
use crate::z::zp;

/// Width of the right-hand detail column on the list pages.
pub(crate) const SIDE_PANEL_WIDTH: f32 = 288.0;

/// Rounded surface every detail card is drawn on.
pub(crate) fn card_frame(theme: &Theme) -> Div {
    v_flex()
        .w_full()
        .gap_3()
        .p_4()
        .rounded(zp(10.))
        .bg(theme.tokens.table)
        .border_1()
        .border_color(theme.border.opacity(0.75))
        .shadow_sm()
}

/// Icon tile plus the item name and its one-line subtitle.
pub(crate) fn card_header(
    theme: &Theme,
    icon: Option<IconName>,
    title: String,
    subtitle: String,
) -> Div {
    let mut head = h_flex().gap_3().items_center().min_w_0();
    if let Some(icon) = icon {
        head = head.child(
            div()
                .size(zp(32.))
                .flex_shrink_0()
                .rounded(zp(8.))
                .bg(theme.blue.opacity(0.12))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(zp(17.)).text_color(theme.blue)),
        );
    }
    head.child(
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .text_size(zp(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(title),
            )
            .when(!subtitle.is_empty(), |this| {
                this.child(
                    div()
                        .text_size(zp(11.))
                        .text_color(theme.muted_foreground)
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(subtitle),
                )
            }),
    )
}

/// One label/value pair, stacked for the narrow side panel.
pub(crate) fn field_row(theme: &Theme, label: impl Into<String>, value: impl Into<String>) -> Div {
    v_flex()
        .w_full()
        .gap_0()
        .child(
            div()
                .text_size(zp(10.5))
                .text_color(theme.muted_foreground)
                .child(label.into()),
        )
        .child(
            div()
                .w_full()
                .text_size(zp(12.))
                .overflow_hidden()
                .text_ellipsis()
                .child(value.into()),
        )
}

/// A label/value pair whose value may wrap over several lines (paths,
/// command lines, descriptions).
pub(crate) fn field_block(theme: &Theme, label: impl Into<String>, value: impl Into<String>) -> Div {
    v_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .text_size(zp(10.5))
                .text_color(theme.muted_foreground)
                .child(label.into()),
        )
        .child(
            div()
                .w_full()
                .text_size(zp(11.5))
                .text_color(theme.foreground.opacity(0.9))
                .child(value.into()),
        )
}

/// Evenly spaced fields for the wide cards under a table.
pub(crate) fn field_grid(theme: &Theme, rows: Vec<Vec<(String, String)>>) -> Div {
    v_flex().w_full().gap_3().children(rows.into_iter().map(|row| {
        h_flex()
            .w_full()
            .gap_4()
            .items_start()
            .flex_wrap()
            .children(row.into_iter().map(|(label, value)| {
                v_flex()
                    .gap_1()
                    .flex_basis(zp(0.))
                    .flex_1()
                    .min_w(zp(140.))
                    .child(
                        div()
                            .text_size(zp(11.))
                            .text_color(theme.muted_foreground)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(zp(13.))
                            .overflow_hidden()
                            .text_ellipsis()
                            .child(value),
                    )
            }))
    }))
}

/// Placeholder shown in a side panel while no row is selected.
pub(crate) fn empty_panel(theme: &Theme) -> Div {
    v_flex()
        .w_full()
        .gap_3()
        .p_5()
        .rounded(zp(10.))
        .border_1()
        .border_color(theme.border.opacity(0.5))
        .bg(theme.background.opacity(0.5))
        .items_center()
        .justify_center()
        .child(
            div()
                .size(zp(40.))
                .rounded_full()
                .bg(theme.foreground.opacity(0.05))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::Info)
                        .size(zp(18.))
                        .text_color(theme.muted_foreground.opacity(0.8)),
                ),
        )
        .child(
            div()
                .text_size(zp(11.5))
                .text_color(theme.muted_foreground)
                .text_center()
                .child(i18n::tr("Select a row to see its details")),
        )
}

/// The right-hand column a list page puts next to its table.
pub(crate) fn side_panel(theme: &Theme, body: AnyElement) -> Div {
    v_flex()
        .w(zp(SIDE_PANEL_WIDTH))
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .p_3()
        .gap_3()
        .bg(theme.background.opacity(0.45))
        .border_l_1()
        .border_color(theme.border.opacity(0.6))
        .child(body)
}
