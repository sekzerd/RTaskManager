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

use crate::format;
use crate::i18n;
use crate::sampler::ProcRow;
use crate::z::zp;

/// The one card surface: rounded, hairline border, the table's white, and a
/// soft shadow. Cards that lay out their own rows (the Settings groups) take
/// this shell and add their own padding; [`card_frame`] is the padded one.
pub(crate) fn card_shell(theme: &Theme) -> Div {
    v_flex()
        .w_full()
        .rounded(zp(10.))
        .bg(theme.tokens.table)
        .border_1()
        .border_color(theme.border.opacity(0.75))
        .shadow_sm()
}

/// Rounded surface every detail card is drawn on.
pub(crate) fn card_frame(theme: &Theme) -> Div {
    card_shell(theme).gap_3().p_4()
}

/// A card's own caption: one step quieter than the card title, so a card can
/// carry a section label without shouting over the name in its header.
pub(crate) fn card_caption(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(zp(12.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// The hairline between two blocks of one card.
pub(crate) fn card_divider(theme: &Theme) -> Div {
    div()
        .w_full()
        .h(zp(1.))
        .flex_shrink_0()
        .bg(theme.border.opacity(0.6))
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

/// Evenly spaced fields for the wide cards: one muted label over one value per
/// column, equal columns that wrap, and gutters wide enough that two adjacent
/// values never read as one string.
pub(crate) fn field_grid(theme: &Theme, rows: Vec<Vec<(String, String)>>) -> Div {
    v_flex().w_full().gap_4().children(rows.into_iter().map(|row| {
        h_flex()
            .w_full()
            .gap_6()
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

/// Even tiles for a card's headline numbers. Same grid geometry and label type
/// as [`field_grid`], but the value takes one step up, because the number is
/// what the tile exists for.
pub(crate) fn stat_grid(theme: &Theme, tiles: Vec<(String, String)>) -> Div {
    h_flex()
        .w_full()
        .gap_2()
        .flex_wrap()
        .children(tiles.into_iter().map(|(label, value)| stat_tile(theme, label, value)))
}

pub(crate) fn stat_tile(theme: &Theme, label: String, value: String) -> Div {
    v_flex()
        .gap_1()
        .p_3()
        .rounded(zp(8.))
        .bg(theme.background.opacity(0.5))
        .border_1()
        .border_color(theme.border.opacity(0.6))
        .flex_basis(zp(0.))
        .flex_1()
        .min_w(zp(128.))
        .child(
            div()
                .text_size(zp(11.))
                .text_color(theme.muted_foreground)
                .overflow_hidden()
                .text_ellipsis()
                .child(label),
        )
        .child(
            div()
                .text_size(zp(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .overflow_hidden()
                .text_ellipsis()
                .child(value),
        )
}

/// The card under a process table: header plus the fields Task Manager shows
/// for a selected process. `compact` drops the Details page's extra columns
/// (virtual memory, parent PID) for the shorter card on the Processes page.
pub(crate) fn proc_card(theme: &Theme, p: &ProcRow, compact: bool) -> Div {
    let title = if compact {
        crate::sampler::strip_exe_suffix(&p.name)
    } else {
        p.name.clone()
    };
    let first = vec![
        (i18n::tr("Command line").to_string(), p.cmd.clone()),
        (
            i18n::tr("Start time").to_string(),
            format::start_time(p.start_time),
        ),
        (
            i18n::tr("Uptime").to_string(),
            format::duration(p.run_secs),
        ),
    ];
    let second = if compact {
        vec![
            (i18n::tr("Memory").to_string(), format::bytes(p.mem)),
            (
                i18n::tr("Disk").to_string(),
                format::rate_or_zero(p.disk_total()),
            ),
            (i18n::tr("Threads").to_string(), p.threads.to_string()),
        ]
    } else {
        vec![
            (
                i18n::tr("Virtual memory").to_string(),
                format::bytes(p.virt),
            ),
            (i18n::tr("Threads").to_string(), p.threads.to_string()),
            (
                i18n::tr("Parent PID").to_string(),
                p.parent.map(|x| x.to_string()).unwrap_or_else(|| "-".into()),
            ),
        ]
    };

    card_frame(theme)
        .child(card_header(
            theme,
            Some(IconName::FileText),
            title,
            format!("PID {}", p.pid),
        ))
        .child(field_grid(theme, vec![first, second]))
}
