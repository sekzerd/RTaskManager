//! RTaskManager — a Windows 11 style task manager built with Rust and GPUI Kit.
//!
//! Layout mirrors KTaskManager: a left navigation rail, a shared toolbar with
//! search and "run new task", and six pages fed by a background sampler thread.

mod app;
mod format;
mod i18n;
mod pages;
mod pdh;
mod sampler;
mod settings;
mod shell;
mod srum;
mod theme;
mod tray;
mod ui;
mod win;
mod z;

use gpui_kit::*;

actions!(rtaskmanager, [Refresh, FocusSearch, NewTask, EndTask]);

fn main() {
    application().with_assets(assets::AllAssets).run(|cx| {
        init(cx);
        cx.bind_keys([
            KeyBinding::new("f5", Refresh, Some("TaskManager")),
            KeyBinding::new("ctrl-f", FocusSearch, Some("TaskManager")),
            KeyBinding::new("alt-n", NewTask, Some("TaskManager")),
            KeyBinding::new("delete", EndTask, Some("TaskManager")),
        ]);

        let options = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("RTaskManager".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            window_bounds: Some(WindowBounds::Windowed(Bounds {
                origin: point(px(120.), px(80.)),
                size: size(px(920.), px(700.)),
            })),
            window_min_size: Some(size(px(880.), px(560.))),
            ..Default::default()
        };

        open_window(options, cx, |window, cx| {
            cx.new(|cx| app::TaskManager::new(window, cx))
        })
        .detach_and_log_err(cx);
    });
}

