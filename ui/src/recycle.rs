//! The services recycle bin. Deleting a service exports its configuration key
//! to a `.reg` file first, so the service can be put back exactly as it was
//! configured; the list survives a restart in nsh's Storage, and a permanent
//! delete drops the export.
//!
//! Removing a service needs administrator rights, which may mean a UAC prompt
//! and a wait for `sc.exe`/`reg.exe`, so every action runs on a worker thread
//! and reports back over a channel the app's timer loop drains — the same
//! pattern the updater uses.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use nsh_core::prelude::*;
use nsh_core::storage::Storage;
use rtm_types::{DeletedService, Failure, Result as RtmResult};

use crate::format::start_moment;
use crate::i18n::{tr, tr_args};
use crate::state::toast;
use crate::sys;
use crate::theme::*;
use crate::ui::{glyph, hint, icon, tool_button, with_duration};

/// Where the deleted services live in nsh's Storage, as a JSON array.
const STORAGE_KEY: &str = "deletedServices";

fn col(hex: u32) -> Hsla {
    rgb(hex).into()
}

/* ------------------------------------------------------------------ state */

#[derive(Clone, PartialEq, Default)]
struct DeletedServices(Vec<DeletedService>);

/// The services in the recycle bin, newest last.
fn deleted() -> Vec<DeletedService> {
    global::<DeletedServices>().get().0
}

fn set_deleted(list: Vec<DeletedService>) {
    save(&list);
    global::<DeletedServices>().set(DeletedServices(list));
}

#[derive(Clone, PartialEq, Default)]
struct RecycleOpen(bool);

fn recycle_open() -> bool {
    global::<RecycleOpen>().get().0
}

/// The service the confirmation dialog asks about; an empty name closes it.
#[derive(Clone, PartialEq, Default)]
struct ConfirmDelete {
    name: String,
    display: String,
}

fn confirming() -> ConfirmDelete {
    global::<ConfirmDelete>().get()
}

/// One action at a time: a second delete while the UAC prompt is up would
/// fight the first.
#[derive(Clone, PartialEq, Default)]
struct Working(bool);

fn working() -> bool {
    global::<Working>().get().0
}

fn set_working(value: bool) {
    global::<Working>().set(Working(value));
}

/* ------------------------------------------------------------ public API */

/// Opens the recycle bin dialog.
pub fn open() {
    global::<RecycleOpen>().set(RecycleOpen(true));
}

fn close() {
    global::<RecycleOpen>().set(RecycleOpen(false));
}

/// Asks before removing a service from the system.
pub fn ask_delete(name: &str, display: &str) {
    global::<ConfirmDelete>().set(ConfirmDelete {
        name: name.to_owned(),
        display: display.to_owned(),
    });
}

fn cancel_delete() {
    global::<ConfirmDelete>().set(ConfirmDelete::default());
}

fn confirm_delete() {
    let target = confirming();
    cancel_delete();
    if !target.name.is_empty() {
        delete(&target.name, &target.display);
    }
}

/// Loads the persisted list and starts the worker's event pump. Called from
/// the root component so the tasks belong to the app.
pub fn start() {
    let _ = channel_pair();
    set_deleted(load());
    spawn(async move {
        loop {
            timer(Duration::from_millis(120)).await;
            for event in drain() {
                handle(event);
            }
        }
    });
}

/* --------------------------------------------------------------- workers */

enum Event {
    Deleted(RtmResult<DeletedService>),
    Restored {
        result: RtmResult<()>,
        entry: DeletedService,
    },
    Purged {
        result: RtmResult<()>,
        entry: DeletedService,
    },
    Emptied {
        failed: Vec<DeletedService>,
        error: Option<Failure>,
    },
}

type Channel = (Sender<Event>, Mutex<Receiver<Event>>);

fn channel_pair() -> &'static Channel {
    static CHANNEL: OnceLock<Channel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (tx, rx) = channel();
        (tx, Mutex::new(rx))
    })
}

fn send(event: Event) {
    let _ = channel_pair().0.send(event);
}

fn drain() -> Vec<Event> {
    let (_, rx) = channel_pair();
    let Ok(rx) = rx.lock() else {
        return Vec::new();
    };
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn delete(name: &str, display: &str) {
    let (name, display) = (name.to_owned(), display.to_owned());
    let dir = backup_dir();
    set_working(true);
    std::thread::spawn(move || {
        send(Event::Deleted(sys::delete_service(&name, &display, &dir)));
    });
}

fn restore(entry: DeletedService) {
    set_working(true);
    std::thread::spawn(move || {
        let result = sys::restore_service(&entry.name, Path::new(&entry.backup));
        send(Event::Restored { result, entry });
    });
}

fn purge(entry: DeletedService) {
    set_working(true);
    std::thread::spawn(move || {
        let result = sys::purge_service_backup(Path::new(&entry.backup));
        send(Event::Purged { result, entry });
    });
}

fn empty_bin() {
    let list = deleted();
    if list.is_empty() {
        return;
    }
    set_working(true);
    std::thread::spawn(move || {
        let mut failed = Vec::new();
        let mut error = None;
        for entry in &list {
            if let Err(failure) = sys::purge_service_backup(Path::new(&entry.backup)) {
                failed.push(entry.clone());
                error = Some(failure);
            }
        }
        send(Event::Emptied { failed, error });
    });
}

fn handle(event: Event) {
    set_working(false);
    match event {
        Event::Deleted(Ok(entry)) => {
            let message = tr_args("%{0} deleted", &[label(&entry)]);
            let mut list = deleted();
            list.push(entry);
            set_deleted(list);
            toast(message, false);
            // The services table reads the sampler's cache; ask it to refresh.
            sys::refresh_lists();
        }
        Event::Deleted(Err(failure)) => report(failure),
        Event::Restored { result, entry } => match result {
            Ok(()) => {
                let message = tr_args("Restored %{0}", &[label(&entry)]);
                remove_from_bin(&entry);
                toast(message, false);
                sys::refresh_lists();
            }
            Err(failure) => report(failure),
        },
        Event::Purged { result, entry } => match result {
            Ok(()) => {
                let message = tr_args("Permanently deleted %{0}", &[label(&entry)]);
                remove_from_bin(&entry);
                toast(message, false);
            }
            Err(failure) => report(failure),
        },
        Event::Emptied { failed, error } => {
            set_deleted(failed);
            match error {
                None => toast(tr("Recycle bin emptied"), false),
                Some(failure) => report(failure),
            }
        }
    }
}

fn remove_from_bin(entry: &DeletedService) {
    let mut list = deleted();
    list.retain(|item| item.backup != entry.backup);
    set_deleted(list);
}

fn report(failure: Failure) {
    toast(tr_args(&failure.key, &failure.args), true);
}

fn label(entry: &DeletedService) -> String {
    if entry.display.is_empty() {
        entry.name.clone()
    } else {
        entry.display.clone()
    }
}

/* ------------------------------------------------------------ persistence */

fn load() -> Vec<DeletedService> {
    let mut list: Vec<DeletedService> = Storage::get_item(STORAGE_KEY)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    // A backup removed by hand leaves nothing to restore, so drop the entry.
    list.retain(|entry| Path::new(&entry.backup).is_file());
    list
}

fn save(list: &[DeletedService]) {
    if let Ok(json) = serde_json::to_string(list) {
        let _ = Storage::set_item(STORAGE_KEY, json);
    }
}

/// Where the exported service keys are kept, beside the app's own data.
fn backup_dir() -> PathBuf {
    data_dir()
        .unwrap_or_else(|| std::env::temp_dir().join("RTaskManager"))
        .join("services")
}

/* --------------------------------------------------------------- overlays */

/// The confirmation dialog a "Delete service" menu item opens.
pub fn confirm_layer() -> AnyElement {
    when(move || !confirming().name.is_empty(), confirm_dialog).into_element()
}

/// The recycle bin dialog, when open.
pub fn recycle_layer() -> AnyElement {
    when(recycle_open, recycle_dialog).into_element()
}

fn confirm_dialog() -> impl IntoElement {
    let fade = if animations_enabled() {
        motion().entering(
            MotionPreset::FadeIn
                .spec()
                .timing(|t| with_duration(t, 140.0)),
        )
    } else {
        motion()
    };
    let pop = if animations_enabled() {
        motion().entering(
            MotionPreset::ZoomIn
                .spec()
                .timing(|t| with_duration(t, 160.0)),
        )
    } else {
        motion()
    };
    let target = move || {
        let target = confirming();
        if target.display.is_empty() {
            target.name
        } else {
            target.display
        }
    };
    let backdrop = move || col(0x000000).opacity(if ui().dark { 0.4 } else { 0.2 });
    view()
        .absolute()
        .left_0()
        .top_0()
        .right_0()
        .bottom_0()
        .items_center()
        .justify_center()
        .bind_motion(&fade)
        .child(
            view()
                .test_id("delete-service-backdrop")
                .absolute()
                .left_0()
                .top_0()
                .right_0()
                .bottom_0()
                .bg(backdrop)
                .on_press(cancel_delete),
        )
        .child(
            view()
                .test_id("delete-service-dialog")
                .w(px(440.0))
                .bg(move || ui().page)
                .rounded(px(8.0))
                .border_1()
                .border_color(move || ui().border)
                .p(px(20.0))
                .gap(px(14.0))
                .bind_motion(&pop)
                .child(ui_text(
                    move || tr("Delete service"),
                    20.0,
                    Weight::Fixed(600),
                    |p| p.text,
                ))
                .child(
                    ui_text(
                        move || {
                            tr_args(
                                "Remove %{0} from this computer? It can be restored from the recycle bin.",
                                &[target()],
                            )
                        },
                        13.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                    .number_of_lines(3),
                )
                .child(
                    view()
                        .flex_row()
                        .justify_end()
                        .gap(px(8.0))
                        .child(dialog_button(
                            move || tr("Cancel"),
                            false,
                            cancel_delete,
                        ))
                        .child(dialog_button(
                            move || tr("Delete"),
                            true,
                            confirm_delete,
                        )),
                ),
        )
}

fn recycle_dialog() -> impl IntoElement {
    let fade = if animations_enabled() {
        motion().entering(
            MotionPreset::FadeIn
                .spec()
                .timing(|t| with_duration(t, 140.0)),
        )
    } else {
        motion()
    };
    let pop = if animations_enabled() {
        motion().entering(
            MotionPreset::ZoomIn
                .spec()
                .timing(|t| with_duration(t, 160.0)),
        )
    } else {
        motion()
    };
    let backdrop = move || col(0x000000).opacity(if ui().dark { 0.4 } else { 0.2 });
    view()
        .absolute()
        .left_0()
        .top_0()
        .right_0()
        .bottom_0()
        .items_center()
        .justify_center()
        .bind_motion(&fade)
        .child(
            view()
                .test_id("recycle-backdrop")
                .absolute()
                .left_0()
                .top_0()
                .right_0()
                .bottom_0()
                .bg(backdrop)
                .on_press(close),
        )
        .child(
            view()
                .test_id("recycle-dialog")
                .w(px(620.0))
                .max_h(move || px((window().height.0 - 120.0).max(200.0)))
                .bg(move || ui().page)
                .rounded(px(8.0))
                .border_1()
                .border_color(move || ui().border)
                .p(px(20.0))
                .gap(px(12.0))
                .bind_motion(&pop)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            ui_text(
                                move || tr("Deleted services"),
                                18.0,
                                Weight::Fixed(600),
                                |p| p.text,
                            )
                            .flex_1()
                            .ellipsis(),
                        )
                        .child(tool_button(
                            move || tr("Empty recycle bin"),
                            Some(glyph::TRASH),
                            false,
                            move || working() || deleted().is_empty(),
                            empty_bin,
                        ))
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .test_id("recycle-close")
                                .tooltip(hint(move || tr("Close")))
                                .on_press(close)
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(5.0))
                                .items_center()
                                .justify_center()
                                .motion(140.0)
                                .hover(|s| s.bg(move || ui().hover))
                                .child(icon(glyph::CLOSE, 12.0, |p| p.muted)),
                        ),
                )
                .child(
                    ui_text(
                        move || {
                            tr("Services removed from this computer. Restore one to put it back, or delete it permanently.")
                        },
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                    .number_of_lines(2),
                )
                .child(bin_body()),
        )
}

fn bin_body() -> impl IntoElement {
    when(
        move || deleted().is_empty(),
        move || {
            view().h(px(120.0)).items_center().justify_center().child(
                ui_text(
                    move || tr("The recycle bin is empty"),
                    13.0,
                    Weight::Body,
                    |p| p.muted,
                )
                .test_id("recycle-empty"),
            )
        },
    )
    .otherwise(|| {
        scroll()
            .max_h(move || px((window().height.0 - 300.0).max(120.0)))
            .child(view().flex_col().child(each(
                deleted,
                |entry: &DeletedService| entry.backup.clone(),
                |entry, _| bin_row(entry),
            )))
    })
}

fn bin_row(entry: ReadSignal<DeletedService>) -> AnyElement {
    let item = Rc::new(entry.get());
    let title_item = item.clone();
    let subtitle_item = item.clone();
    let restore_item = item.clone();
    let purge_item = item;
    view()
        .test_id("recycle-row")
        .h(px(54.0))
        .flex_shrink(0.0)
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .border_b_1()
        .border_color(move || ui().border)
        .child(icon(glyph::TRASH, 14.0, |p| p.muted))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(1.0))
                .child(
                    ui_text(move || label(&title_item), 13.0, Weight::Body, |p| p.text).ellipsis(),
                )
                .child(
                    ui_text(
                        move || {
                            format!(
                                "{} · {}",
                                subtitle_item.name,
                                tr_args("Deleted %{0}", &[start_moment(subtitle_item.deleted_at)])
                            )
                        },
                        11.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                    .ellipsis(),
                ),
        )
        .child(row_action(
            move || tr("Restore"),
            false,
            move || restore(restore_item.as_ref().clone()),
        ))
        .child(row_action(
            move || tr("Delete permanently"),
            true,
            move || purge(purge_item.as_ref().clone()),
        ))
        .into_element()
}

/// A plain action inside a dialog row (no border, colored text).
fn row_action(
    label: impl IntoReactive<SharedString>,
    danger: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .motion(140.0)
        .style_when(working, |s| s.opacity(0.4))
        .hover(|s| s.bg(move || ui().hover))
        .on_press(move || {
            if !working() {
                on_press();
            }
        })
        .child(ui_text(label, 12.0, Weight::Body, move |p| {
            if danger { p.danger } else { p.rail_active }
        }))
}

/// A dialog's Cancel/Delete style button.
fn dialog_button(
    label: impl IntoReactive<SharedString>,
    primary: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let base = view()
        .role(AccessibilityRole::Button)
        .h(px(32.0))
        .px(px(16.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .motion(140.0)
        .style_when(working, |s| s.opacity(0.45))
        .on_press(move || {
            if !working() {
                on_press();
            }
        });
    let base = if primary {
        base.bg(move || ui().accent).hover(|s| s.opacity(0.9_f32))
    } else {
        base.border_1()
            .border_color(move || ui().border)
            .hover(|s| s.bg(move || ui().hover))
    };
    base.child(ui_text(label, 13.0, Weight::Body, move |p| {
        if primary { p.accent_text } else { p.text }
    }))
}
