//! RTaskManager: the app root, the window and the page switch.

use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes, WindowPosition};
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;

use crate::i18n::tr;
use crate::nav::page;
use crate::pages;
use crate::settings::{self, Settings, settings};
use crate::shell;
use crate::state;
use crate::theme::{animations_enabled, ui};

/// Loads the persisted settings, applies them and starts the sampler poll.
fn boot() {
    let loaded = Settings::load();
    settings().set(loaded.clone());
    settings::apply(&loaded);
    page().set(loaded.start_page());
    state::start_polling();
}

/// The application's root component: the main window and its content.
#[component]
pub fn App() -> impl IntoElement {
    boot();
    let fade = motion();
    let last_page = stored(None::<crate::nav::Page>);
    effect(move || {
        let current = page().get();
        let previous = last_page.with(|p| p.replace(current));
        if let Some(previous) = previous
            && previous != current
            && animations_enabled()
        {
            fade.play(
                MotionPreset::FadeIn
                    .spec()
                    .timing(|t| crate::ui::with_duration(t, 160.0)),
            );
        }
    });
    let content = move || {
        view()
            .flex_1()
            .flex_col()
            .bg(move || ui().page)
            .child(shell::title_bar_view())
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .min_w(px(0.0))
                    .child(shell::rail_view())
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .bg(move || ui().page)
                            .bind_motion(&fade)
                            .child(dynamic(pages::page_content)),
                    ),
            )
            .child(shell::rail_layer())
            .child(shell::dialog_layer())
            .child(shell::toast_layer())
    };
    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(px(52.0));
    let mut attributes = WindowAttributes::default();
    attributes.title_bar = Some(bar);
    attributes.min_size = Some(Some(size(px(780.0), px(520.0))));
    window()
        .id("main")
        .title(move || tr("RTaskManager"))
        .default_size(size(px(920.0), px(700.0)))
        .default_position(WindowPosition::Center)
        .attributes(attributes)
        .content(content)
}
