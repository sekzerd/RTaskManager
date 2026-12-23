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
    crate::recycle::start();
    crate::updater::start();
}

/// The application's root component: the main window and its content.
#[component]
pub fn App() -> impl IntoElement {
    boot();
    let fade = motion();
    let last_page = stored(None::<crate::nav::Page>);
    let viewport = signal((0.0_f32, 0.0_f32));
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
        let children = view()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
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
            .child(crate::pages::settings::picker_layer())
            .child(crate::recycle::recycle_layer())
            .child(crate::recycle::confirm_layer())
            .child(shell::dialog_layer())
            .child(shell::toast_layer());
        view()
            .flex_1()
            .flex_col()
            .relative()
            .overflow_hidden()
            .bg(move || ui().page)
            .on_layout(move |bounds: &Bounds<Points>| {
                let next = (bounds.size.width.0, bounds.size.height.0);
                let current = viewport.get();
                if (current.0 - next.0).abs() > 0.1 || (current.1 - next.1).abs() > 0.1 {
                    viewport.set(next);
                }
            })
            .child(
                // The interface is laid out at window size divided by the zoom
                // factor and then scaled back up, so every page, the rail and
                // the dialogs zoom together without touching their own sizes.
                view()
                    .absolute()
                    .left_0()
                    .top_0()
                    .flex_col()
                    .w(move || {
                        let zoom = settings::zoom_scale();
                        let (width, _) = viewport.get();
                        let width = if width > 0.0 {
                            width
                        } else {
                            nsh_core::prelude::window().width.0
                        };
                        px((width / zoom).max(1.0))
                    })
                    .h(move || {
                        let zoom = settings::zoom_scale();
                        let (_, height) = viewport.get();
                        let height = if height > 0.0 {
                            height
                        } else {
                            nsh_core::prelude::window().height.0
                        };
                        px((height / zoom).max(1.0))
                    })
                    .origin_top_left()
                    .scale(settings::zoom_scale)
                    .child(children),
            )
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
        .default_size(size(px(950.0), px(700.0)))
        .default_position(WindowPosition::Center)
        .attributes(attributes)
        .content(content)
}
