//! Shell theme: the font list, the light-mode palette, the window backdrop
//! material and the window size a zoom step maps to.

use gpui_kit::component::Theme;
use gpui_kit::*;

use crate::z::zp;

pub(crate) const FONTS: [&str; 4] = [
    "Microsoft YaHei UI",
    "Segoe UI",
    "Segoe UI Variable Text",
    "Noto Sans SC",
];

/// Light mode gets the shell colours Task Manager uses (#F3F3F3 chrome, hairline
/// borders). The `Theme` palette resets on every `Theme::change`, so both the
/// font and these colours have to be re-applied after a theme switch — without
/// this, dark mode kept the light chrome and its white icons disappeared.
pub(crate) fn apply_shell_theme(cx: &mut App, dark: bool, font_family: &str, font_size: f32) {
    let theme = Theme::global_mut(cx);
    theme.font_family = font_family.to_string().into();
    theme.font_size = zp(font_size);
    if !dark {
        theme.colors.background = hsla(0.0, 0.0, 0.953, 1.0);
        theme.colors.border = hsla(0.0, 0.0, 0.89, 1.0);
    }
}

/// Scale the window with the zoom, but never past the display's work area.
pub(crate) fn zoomed_window_size(
    window: &Window,
    cx: &App,
    current: Size<Pixels>,
    factor: f32,
) -> Size<Pixels> {
    let mut target = size(current.width * factor, current.height * factor);
    if let Some(display) = window.display(cx) {
        let visible = display.visible_bounds().size;
        target.width = target.width.min(visible.width);
        target.height = target.height.min(visible.height);
    }
    target
}

pub(crate) fn apply_backdrop(window: &mut Window, backdrop: u8) {
    let mode = match backdrop {
        1 => WindowBackgroundAppearance::MicaBackdrop,
        2 => WindowBackgroundAppearance::MicaAltBackdrop,
        3 => WindowBackgroundAppearance::Blurred,
        _ => WindowBackgroundAppearance::Opaque,
    };
    window.set_background_appearance(mode);
}
