//! Settings: appearance, language, the sampler, the elevated readings and the
//! updater. Everything here is stored with nsh's own storage and applied without
//! a restart, except the two things Windows only decides at process start.

use std::rc::Rc;
use std::time::Duration;

use nsh_base::{SelectEntry, SelectItem, select};
use nsh_core::element::desktop::restart;
use nsh_core::prelude::*;

use crate::i18n::{available_languages, current_locale, language_name, tr, tr_args};
use crate::settings::{self, Settings};
use crate::state::act;
use crate::sys;
use crate::theme::{
    self, Ellipsis, FontWidth, MotionStyle, THEME_COLORS, Weight, animations_enabled, ui, ui_text,
};
use crate::ui::{card, glyph, hint, icon, page_heading};

fn modify(f: impl FnOnce(&mut Settings)) {
    let mut next = settings::settings().get();
    f(&mut next);
    settings::update(next);
}

fn current() -> Settings {
    settings::settings().get()
}

/* -------------------------------------------------------- elevated state */

#[derive(Clone, Copy, PartialEq, Default)]
struct ElevatedState {
    elevated: bool,
    starts: bool,
}

fn elevated_state() -> ElevatedState {
    global::<ElevatedState>().get()
}

fn refresh_elevation() {
    global::<ElevatedState>().set(ElevatedState {
        elevated: sys::is_elevated(),
        starts: sys::starts_elevated(),
    });
}

/* ---------------------------------------------------------------- updater */

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    Current,
    Available,
    Downloading,
    Installing,
    Error,
}

#[derive(Clone, PartialEq, Default)]
struct UpdateState {
    phase: UpdatePhase,
    version: String,
    progress: u32,
    error: String,
    installable: bool,
}

fn update_state() -> UpdateState {
    global::<UpdateState>().get()
}

fn set_update(f: impl FnOnce(&mut UpdateState)) {
    global::<UpdateState>().update(f);
}

fn updater_config() -> Option<(nsh_updater::Config, Vec<u8>)> {
    let exe = std::env::current_exe().ok()?;
    let shipped = exe
        .parent()?
        .join("nsh")
        .join("assets")
        .join("nsh-updater.json");
    let bytes = match std::fs::read(&shipped) {
        Ok(bytes) => bytes,
        Err(_) => {
            // A development run has no shipped configuration: the values in
            // nsh.json describe the same release feed.
            let raw: serde_json::Value =
                serde_json::from_str(include_str!("../../nsh.json")).ok()?;
            let updater = raw.get("updater")?;
            let info = app_info();
            let version = info.and_then(|info| info.version).unwrap_or_else(|| {
                raw.get("version")
                    .and_then(|v| v.as_str())
                    .unwrap_or("0.0.0")
                    .to_owned()
            });
            let json = serde_json::json!({
                "id": raw.get("id")?,
                "version": version,
                "name": raw.get("name"),
                "github": updater.get("github"),
                "publicKey": updater.get("publicKey"),
            });
            serde_json::to_vec(&json).ok()?
        }
    };
    let config = nsh_updater::Config::parse(&bytes).ok()?;
    Some((config, bytes))
}

fn manifest_url(config: &nsh_updater::Config) -> Option<String> {
    if let Some(github) = &config.github {
        return Some(format!(
            "https://github.com/{github}/releases/latest/download/latest.json"
        ));
    }
    config.url.clone()
}

async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    let response = fetch(HttpRequest::new("GET", url)).await?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()));
    }
    Ok(response.body)
}

fn check_updates() {
    set_update(|state| {
        state.phase = UpdatePhase::Checking;
        state.error.clear();
    });
    spawn(async move {
        let result: Result<Option<(String, bool)>, String> = async {
            let (config, bytes) =
                updater_config().ok_or_else(|| "No update configuration".to_owned())?;
            let url = manifest_url(&config).ok_or_else(|| "No update source".to_owned())?;
            let manifest = fetch_bytes(&url).await?;
            let signature = fetch_bytes(&format!("{url}.sig")).await.ok();
            let platform = nsh_updater::platform();
            let found = config
                .check(&manifest, signature.as_deref(), &platform)
                .map_err(|error| error.to_string())?;
            Ok(found.map(|available| {
                let installable =
                    nsh_updater::install::Installation::current(&config.id, &bytes).is_some();
                (available.version, installable)
            }))
        }
        .await;
        match result {
            Ok(None) => set_update(|state| state.phase = UpdatePhase::Current),
            Ok(Some((version, installable))) => set_update(|state| {
                state.version = version;
                state.installable = installable;
                state.phase = UpdatePhase::Available;
            }),
            Err(error) => set_update(|state| {
                state.error = error;
                state.phase = UpdatePhase::Error;
            }),
        }
    });
}

fn install_update() {
    set_update(|state| {
        state.phase = UpdatePhase::Downloading;
        state.progress = 0;
    });
    spawn(async move {
        let result: Result<(), String> = async {
            let (config, bytes) =
                updater_config().ok_or_else(|| "No update configuration".to_owned())?;
            let url = manifest_url(&config).ok_or_else(|| "No update source".to_owned())?;
            let manifest = fetch_bytes(&url).await?;
            let signature = fetch_bytes(&format!("{url}.sig")).await.ok();
            let platform = nsh_updater::platform();
            let available = config
                .check(&manifest, signature.as_deref(), &platform)
                .map_err(|error| error.to_string())?
                .ok_or_else(|| "No update available".to_owned())?;
            let response = fetch(HttpRequest::new("GET", &available.url))
                .await
                .map_err(|error| error.to_string())?;
            if !response.ok() {
                return Err(format!("HTTP {}", response.status()));
            }
            let body = response.body;
            let total = body.len() as u64;
            let checksum = available.sha256.clone().unwrap_or_default();
            let mut download = nsh_updater::Download::new(&checksum, available.size);
            let chunk = 64 * 1024;
            for piece in body.chunks(chunk) {
                download.update(piece).map_err(|error| error.to_string())?;
                timer(Duration::from_millis(1)).await;
            }
            download.finish().map_err(|error| error.to_string())?;
            set_update(|state| state.progress = 100);
            let dir = data_dir()
                .ok_or_else(|| "No data directory".to_owned())?
                .join("updates");
            let _ = std::fs::create_dir_all(&dir);
            let archive = dir.join("update.zip");
            std::fs::write(&archive, &body).map_err(|error| error.to_string())?;
            set_update(|state| state.phase = UpdatePhase::Installing);
            let installation = nsh_updater::install::Installation::current(&config.id, &bytes)
                .ok_or_else(|| "Not an installed app".to_owned())?;
            installation
                .install(&archive)
                .map_err(|error| error.to_string())?;
            restart();
            let _ = total;
            Ok(())
        }
        .await;
        if let Err(error) = result {
            set_update(|state| {
                state.error = error;
                state.phase = UpdatePhase::Error;
            });
        }
    });
}

/* ----------------------------------------------------------------- pieces */

/// A row: a label, a caption and the control on the right.
fn settings_row(
    label: impl IntoReactive<SharedString>,
    caption: impl IntoReactive<SharedString>,
    control: impl IntoElement,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .min_h(px(48.0))
        .gap(px(16.0))
        .pt(px(6.0))
        .pb(px(6.0))
        .border_b_1()
        .border_color(move || ui().border)
        .child(
            view()
                .flex_1()
                .gap(px(2.0))
                .child(ui_text(label, 13.0, Weight::Body, |p| p.text))
                .child(ui_text(caption, 11.0, Weight::Body, |p| p.muted).number_of_lines(2)),
        )
        .child(view().w(px(260.0)).items_end().child(control))
}

struct SegOption<T> {
    value: T,
    label: Rc<dyn Fn() -> String>,
}

fn segmented<T: Clone + PartialEq + 'static>(
    value: impl Fn() -> T + 'static,
    options: Vec<SegOption<T>>,
    on_change: impl Fn(T) + 'static,
) -> impl IntoElement {
    let value: Rc<dyn Fn() -> T> = Rc::new(value);
    let on_change: Rc<dyn Fn(T)> = Rc::new(on_change);
    view()
        .flex_row()
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(5.0))
        .overflow_hidden()
        .children(options.into_iter().map(move |option| {
            let option_value = option.value;
            let is_active: Rc<dyn Fn() -> bool> = {
                let value = value.clone();
                let option_value = option_value.clone();
                Rc::new(move || value() == option_value)
            };
            let pressed_value = option_value.clone();
            let pressed = on_change.clone();
            let label = option.label;
            let a1 = is_active.clone();
            let a2 = is_active.clone();
            let a3 = is_active.clone();
            let a4 = is_active.clone();
            view()
                .role(AccessibilityRole::Radio)
                .accessibility_state(move || {
                    let mut state = AccessibilityState::default();
                    state.checked = Some(if a1() {
                        nsh_core::Checked::True
                    } else {
                        nsh_core::Checked::False
                    });
                    state
                })
                .on_press(move || pressed(pressed_value.clone()))
                .h(px(32.0))
                .pl(px(12.0))
                .pr(px(12.0))
                .items_center()
                .justify_center()
                .bg(move || if a2() { ui().accent } else { ui().page })
                .motion(140.0)
                .hover(move |s| {
                    let a = a3.clone();
                    s.bg(move || if a() { ui().accent } else { ui().hover })
                })
                .child(ui_text(
                    move || label(),
                    12.0,
                    Weight::Body,
                    move |p| if a4() { p.accent_text } else { p.text },
                ))
        }))
}

fn toggle(
    value: impl Fn() -> bool + 'static,
    disabled: bool,
    test_id: Option<&'static str>,
    on_change: impl Fn(bool) + 'static,
) -> impl IntoElement {
    let value: Rc<dyn Fn() -> bool> = Rc::new(value);
    let v1 = value.clone();
    let v2 = value.clone();
    let v3 = value.clone();
    let v4 = value.clone();
    let base = view()
        .role(AccessibilityRole::Switch)
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.checked = Some(if v1() {
                nsh_core::Checked::True
            } else {
                nsh_core::Checked::False
            });
            state.disabled = disabled;
            state
        })
        .on_press(move || {
            if !disabled {
                on_change(!v2());
            }
        })
        .w(px(44.0))
        .h(px(24.0))
        .rounded(px(12.0))
        .p(px(2.0))
        .flex_row()
        .items_center()
        .justify_start()
        .bg(move || if v3() { ui().accent } else { ui().border })
        .style_when(disabled, |s| s.opacity(0.5))
        .motion(180.0);
    let base = if let Some(id) = test_id {
        base.test_id(id)
    } else {
        base
    };
    base.child(
        view()
            .w(px(20.0))
            .h(px(20.0))
            .rounded(px(10.0))
            .bg(move || if v4() { ui().accent_text } else { ui().page })
            .translate_x(move || px(if value() { 20.0 } else { 0.0 }))
            .motion(180.0),
    )
}

fn settings_button(
    label: impl IntoReactive<SharedString>,
    primary: bool,
    disabled: impl IntoReactive<bool>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let disabled = disabled.into_reactive();
    let is_disabled: Rc<dyn Fn() -> bool> = Rc::new(move || disabled.get());
    let d1 = is_disabled.clone();
    let d2 = is_disabled.clone();
    let d3 = is_disabled.clone();
    let d4 = is_disabled.clone();
    let d5 = is_disabled.clone();
    let base = view()
        .role(AccessibilityRole::Button)
        .accessibility_state(move || {
            let mut state = AccessibilityState::default();
            state.disabled = d1();
            state
        })
        .on_press(move || {
            if !d2() {
                on_press();
            }
        })
        .h(px(32.0))
        .pl(px(14.0))
        .pr(px(14.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .bg(move || {
            if primary {
                ui().accent
            } else {
                transparent_black()
            }
        })
        .style_when(move || d3(), |s| s.opacity(0.45))
        .motion(140.0);
    let base = if primary {
        base.hover(move |s| {
            let d = d4.clone();
            s.bg(move || ui().accent)
                .opacity(move || if d() { 0.45_f32 } else { 0.95_f32 })
        })
    } else {
        base.border_1()
            .border_color(move || ui().border)
            .hover(move |s| {
                let d = d5.clone();
                s.bg(move || ui().hover)
                    .opacity(move || if d() { 0.45_f32 } else { 0.95_f32 })
            })
    };
    base.child(ui_text(label, 12.0, Weight::Body, move |p| {
        if primary { p.accent_text } else { p.text }
    }))
}

/// Seven radio swatches: each draws its own accent for the current scheme.
fn theme_color_picker() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .children(THEME_COLORS.iter().map(|option| {
            let option = *option;
            let active = move || current().theme_color() == option.id;
            view()
                .role(AccessibilityRole::Radio)
                .test_id(&format!("theme-color-{}", option.slug))
                .label(tr(option.name))
                .tooltip(hint(tr(option.name)))
                .accessibility_state(move || {
                    let mut state = AccessibilityState::default();
                    state.checked = Some(if active() {
                        nsh_core::Checked::True
                    } else {
                        nsh_core::Checked::False
                    });
                    state
                })
                .on_press(move || modify(|s| s.theme_color = option.slug.to_owned()))
                .w(px(28.0))
                .h(px(28.0))
                .rounded(px(14.0))
                .items_center()
                .justify_center()
                .border_2()
                .border_color(move || {
                    if active() {
                        ui().text
                    } else {
                        transparent_black()
                    }
                })
                .motion(140.0)
                .hover(|s| s.opacity(0.8_f32))
                .child(view().w(px(18.0)).h(px(18.0)).rounded(px(9.0)).bg(move || {
                    let hex = if dark() { option.dark } else { option.light };
                    Hsla::from(rgb(hex))
                }))
        }))
}

const START_PAGES: [(&str, &str); 4] = [
    ("processes", "Processes"),
    ("performance", "Performance"),
    ("details", "Details"),
    ("apphistory", "App history"),
];

/// The 220 px combo trigger every picker in Settings draws.
fn select_trigger(text_el: impl IntoElement) -> impl IntoElement {
    view()
        .w(px(220.0))
        .h(px(32.0))
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .pl(px(10.0))
        .pr(px(8.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(move || ui().border)
        .bg(move || ui().page)
        .motion(140.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(text_el)
        .child(icon(glyph::CHEVRON_DOWN, 10.0, |p| p.muted))
}

fn select_popup_style(s: nsh_core::element::StyleRefinement) -> nsh_core::element::StyleRefinement {
    s.bg(move || ui().page)
        .border_1()
        .border_color(move || ui().border)
        .rounded(px(6.0))
        .pt(px(4.0))
        .pb(px(4.0))
        .shadow([nsh_core::BoxShadow {
            offset_y: px(4.0),
            blur: px(14.0),
            color: rgba(0x00000033u32).into(),
            ..nsh_core::BoxShadow::default()
        }])
}

fn make_weight_dyn(active: Rc<dyn Fn() -> bool>) -> Weight {
    Weight::Dynamic(Rc::new(move || {
        if active() {
            600
        } else {
            theme::body_weight().0
        }
    }))
}

/// The language combobox: a styled trigger and a styled popup, since the app
/// carries no Tailwind theme tokens to fall back on.
fn language_picker() -> impl IntoElement {
    let chosen: Rc<dyn Fn() -> String> = Rc::new(move || {
        current()
            .language
            .clone()
            .unwrap_or_else(|| "system".to_owned())
    });
    let c_value = chosen.clone();
    let c_render = chosen.clone();
    select()
        .test_id("language-select")
        .value(move || c_value())
        .on_change(move |next: &Option<SharedString>| {
            let tag = next
                .as_ref()
                .map(|value| value.to_string())
                .filter(|value| value != "system");
            modify(|s| s.language = tag);
        })
        .items(move || {
            let mut items = vec![SelectItem::new("system", tr("Follow system"))];
            for language in available_languages() {
                items.push(SelectItem::new(language.tag, language.name));
            }
            items
        })
        .render_item(move |entry: &SelectEntry| {
            let value = entry.value.to_string();
            let active: Rc<dyn Fn() -> bool> = {
                let chosen = c_render.clone();
                let value = value.clone();
                Rc::new(move || chosen() == value)
            };
            let a1 = active.clone();
            let a2 = active.clone();
            let title = view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    ui_text(
                        entry.title.clone(),
                        12.0,
                        make_weight_dyn(a1.clone()),
                        move |p| if a1() { p.rail_active } else { p.text },
                    )
                    .flex_1()
                    .min_w(px(0.0))
                    .ellipsis(),
                )
                .when(value == "system", |v| {
                    v.child(
                        ui_text(
                            move || language_name(&current_locale()),
                            11.0,
                            Weight::Body,
                            |p| p.muted,
                        )
                        .number_of_lines(1),
                    )
                });
            view()
                .test_id(&format!("language-{value}"))
                .h(px(32.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(10.0))
                .pr(px(10.0))
                .rounded(px(4.0))
                .bg(move || {
                    if a2() {
                        ui().subtle
                    } else {
                        transparent_black()
                    }
                })
                .motion_colors(120.0)
                .hover(move |s| s.bg(move || ui().hover))
                .child(title)
        })
        .popup_style(select_popup_style)
        .list_style(|s| s.gap(px(1.0)))
        .trigger(select_trigger(
            ui_text(
                move || {
                    let settings = current();
                    match &settings.language {
                        Some(tag) => language_name(tag),
                        None => format!(
                            "{} · {}",
                            tr("Follow system"),
                            language_name(&current_locale())
                        ),
                    }
                },
                12.0,
                Weight::Body,
                |p| p.text,
            )
            .flex_1()
            .number_of_lines(1),
        ))
}

/// What the zoom select shows: `Follow system`, or `125%`.
fn zoom_label(value: &str) -> String {
    if value == "system" {
        tr("Follow system")
    } else {
        format!("{value}%")
    }
}

fn zoom_picker() -> impl IntoElement {
    let chosen: Rc<dyn Fn() -> String> = Rc::new(move || current().zoom);
    let c_value = chosen.clone();
    let c_render = chosen.clone();
    select()
        .test_id("zoom-select")
        .value(move || c_value())
        .on_change(move |next: &Option<SharedString>| {
            let value = next
                .as_ref()
                .map(|value| value.to_string())
                .filter(|value| {
                    value == "system" || settings::ZOOM_LEVELS.contains(&value.as_str())
                })
                .unwrap_or_else(|| "system".to_owned());
            modify(|s| s.zoom = value);
        })
        .items(move || {
            let mut items = vec![SelectItem::new("system", tr("Follow system"))];
            for level in settings::ZOOM_LEVELS {
                items.push(SelectItem::new(level, format!("{level}%")));
            }
            items
        })
        .render_item(move |entry: &SelectEntry| {
            let value = entry.value.to_string();
            let active: Rc<dyn Fn() -> bool> = {
                let chosen = c_render.clone();
                let value = value.clone();
                Rc::new(move || chosen() == value)
            };
            let a1 = active.clone();
            let a2 = active.clone();
            view()
                .test_id(&format!("zoom-{value}"))
                .h(px(32.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(10.0))
                .pr(px(10.0))
                .rounded(px(4.0))
                .bg(move || {
                    if a2() {
                        ui().subtle
                    } else {
                        transparent_black()
                    }
                })
                .motion_colors(120.0)
                .hover(move |s| s.bg(move || ui().hover))
                .child(
                    ui_text(
                        entry.title.clone(),
                        12.0,
                        make_weight_dyn(a1.clone()),
                        move |p| if a1() { p.rail_active } else { p.text },
                    )
                    .flex_1()
                    .min_w(px(0.0))
                    .ellipsis(),
                )
        })
        .popup_style(select_popup_style)
        .list_style(|s| s.gap(px(1.0)))
        .trigger(select_trigger(
            ui_text(
                move || zoom_label(&current().zoom),
                12.0,
                Weight::Body,
                |p| p.text,
            )
            .flex_1()
            .number_of_lines(1),
        ))
}

/// The installed system fonts, searchable; the first row keeps the app's own.
fn font_picker() -> impl IntoElement {
    let chosen: Rc<dyn Fn() -> String> = Rc::new(move || {
        let family = current().font_family;
        if family.is_empty() {
            "system".to_owned()
        } else {
            family
        }
    });
    let c_value = chosen.clone();
    let c_render = chosen;
    select()
        .test_id("font-select")
        .value(move || c_value())
        .on_change(move |next: &Option<SharedString>| {
            let family = next
                .as_ref()
                .map(|value| value.to_string())
                .filter(|value| value != "system")
                .unwrap_or_default();
            modify(|s| s.font_family = family);
        })
        .items(move || {
            let mut items = vec![SelectItem::new("system", tr("Follow system"))];
            for family in sys::system_fonts() {
                items.push(SelectItem::new(family.clone(), family));
            }
            items
        })
        .render_item(move |entry: &SelectEntry| {
            let value = entry.value.to_string();
            let active: Rc<dyn Fn() -> bool> = {
                let chosen = c_render.clone();
                let value = value.clone();
                Rc::new(move || chosen() == value)
            };
            let a1 = active.clone();
            let a2 = active.clone();
            let family: Option<SharedString> = if value == "system" {
                None
            } else {
                Some(entry.title.clone())
            };
            let weight = make_weight_dyn(active);
            view()
                .h(px(32.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(10.0))
                .pr(px(10.0))
                .rounded(px(4.0))
                .bg(move || {
                    if a1() {
                        ui().subtle
                    } else {
                        transparent_black()
                    }
                })
                .motion_colors(120.0)
                .hover(|s| s.bg(move || ui().hover))
                .child(
                    text(entry.title.clone())
                        .style_with(move |s| {
                            let mut s = s
                                .text_size(px(theme::fs(12.0)))
                                .letter_spacing(px(theme::tracking()))
                                .text_color(if a2() { ui().rail_active } else { ui().text })
                                .flex_grow(1.0)
                                .min_w(px(0.0));
                            if let Some(family) = &family {
                                s = s.font_family(family.clone());
                            } else if let Some(family) = theme::ui_font() {
                                s = s.font_family(SharedString::from(family));
                            }
                            let w = match &weight {
                                Weight::Body => theme::body_weight().0,
                                Weight::Fixed(w) => *w,
                                Weight::Dynamic(f) => f(),
                            };
                            s.font_weight(FontWeight(w))
                        })
                        .number_of_lines(1),
                )
        })
        .popup_style(select_popup_style)
        .list_style(|s| s.gap(px(1.0)))
        .trigger(select_trigger(
            ui_text(
                move || {
                    let family = current().font_family;
                    if family.is_empty() {
                        tr("Follow system")
                    } else {
                        family
                    }
                },
                12.0,
                Weight::Body,
                |p| p.text,
            )
            .flex_1()
            .number_of_lines(1),
        ))
}

/// The regular body weight; headings and emphasis keep their own weights.
fn font_weight_picker() -> impl IntoElement {
    let chosen: Rc<dyn Fn() -> String> = Rc::new(move || current().font_weight.to_string());
    let c_value = chosen.clone();
    let c_render = chosen;
    select()
        .test_id("font-weight-select")
        .value(move || c_value())
        .on_change(move |next: &Option<SharedString>| {
            let weight = next.as_ref().and_then(|value| value.parse::<u16>().ok());
            if let Some(weight) = weight
                && theme::is_font_weight(weight)
            {
                modify(|s| s.font_weight = weight);
            }
        })
        .items(|| {
            theme::FONT_WEIGHTS
                .iter()
                .map(|&weight| {
                    SelectItem::new(weight.to_string(), tr(theme::font_weight_label(weight)))
                })
                .collect::<Vec<_>>()
        })
        .render_item(move |entry: &SelectEntry| {
            let value = entry.value.to_string();
            let active: Rc<dyn Fn() -> bool> = {
                let chosen = c_render.clone();
                let value = value.clone();
                Rc::new(move || chosen() == value)
            };
            let a1 = active.clone();
            let a2 = active.clone();
            view()
                .test_id(&format!("font-weight-{value}"))
                .h(px(32.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .pl(px(10.0))
                .pr(px(10.0))
                .rounded(px(4.0))
                .bg(move || {
                    if a1() {
                        ui().subtle
                    } else {
                        transparent_black()
                    }
                })
                .motion_colors(120.0)
                .hover(|s| s.bg(move || ui().hover))
                .child(
                    ui_text(
                        entry.title.clone(),
                        12.0,
                        make_weight_dyn(active),
                        move |p| if a2() { p.rail_active } else { p.text },
                    )
                    .ellipsis(),
                )
        })
        .popup_style(select_popup_style)
        .list_style(|s| s.gap(px(1.0)))
        .trigger(select_trigger(
            ui_text(
                move || {
                    let weight = current().font_weight;
                    theme::font_weight_label(weight).to_owned()
                },
                12.0,
                Weight::Body,
                |p| p.text,
            )
            .flex_1()
            .number_of_lines(1),
        ))
}

struct StepButton {
    id: &'static str,
    glyph_text: &'static str,
    disabled: bool,
    on_press: Rc<dyn Fn()>,
}

fn step_button(props: StepButton) -> impl IntoElement {
    let on_press = props.on_press;
    view()
        .role(AccessibilityRole::Button)
        .test_id(props.id)
        .on_press(move || {
            if !props.disabled {
                on_press();
            }
        })
        .w(px(26.0))
        .h(px(26.0))
        .rounded(px(4.0))
        .items_center()
        .justify_center()
        .style_when(props.disabled, |s| s.opacity(0.35))
        .motion(120.0)
        .hover(|s| s.bg(move || ui().hover))
        .child(icon(props.glyph_text, 10.0, |p| p.text))
}

/// Base body size, 9–28: every point size in the app scales with it.
fn font_size_stepper() -> impl IntoElement {
    let size = move || current().font_size;
    view()
        .w(px(140.0))
        .h(px(32.0))
        .flex_row()
        .items_center()
        .pl(px(10.0))
        .pr(px(3.0))
        .gap(px(2.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(move || ui().border)
        .bg(move || ui().page)
        .child(
            ui_text(move || size().to_string(), 12.0, Weight::Body, |p| p.text)
                .test_id("font-size-value")
                .flex_1(),
        )
        .child(step_button(StepButton {
            id: "font-size-down",
            glyph_text: glyph::CHEVRON_DOWN,
            disabled: size() <= theme::FONT_MIN as u32,
            on_press: Rc::new(move || {
                modify(|s| s.font_size = theme::clamp_font_size(s.font_size as f32 - 1.0) as u32);
            }),
        }))
        .child(step_button(StepButton {
            id: "font-size-up",
            glyph_text: glyph::CHEVRON_UP,
            disabled: size() >= theme::FONT_MAX as u32,
            on_press: Rc::new(move || {
                modify(|s| s.font_size = theme::clamp_font_size(s.font_size as f32 + 1.0) as u32);
            }),
        }))
}

fn settings_version() -> String {
    app_info()
        .and_then(|info| info.version)
        .unwrap_or_else(|| "—".to_owned())
}

fn is_development() -> bool {
    app_info().is_some_and(|info| info.development)
}

pub fn settings_page() -> impl IntoElement {
    refresh_elevation();

    let appearance = card(
        Some(move || tr("Appearance")),
        vec![
            settings_row(
                move || tr("Theme"),
                move || tr("Follow Windows, or force one appearance"),
                segmented(
                    move || current().appearance,
                    vec![
                        SegOption {
                            value: "system".to_owned(),
                            label: Rc::new(move || tr("Follow system")),
                        },
                        SegOption {
                            value: "light".to_owned(),
                            label: Rc::new(move || tr("Light theme")),
                        },
                        SegOption {
                            value: "dark".to_owned(),
                            label: Rc::new(move || tr("Dark theme")),
                        },
                    ],
                    |appearance| modify(|s| s.appearance = appearance),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Theme color"),
                move || tr("Apply a color to the whole interface"),
                theme_color_picker(),
            )
            .into_element(),
            settings_row(
                move || tr("Zoom"),
                move || tr("Scale the whole interface; follows the system by default"),
                zoom_picker(),
            )
            .into_element(),
            settings_row(
                move || tr("Animations"),
                move || tr("Animate the navigation flyout, page changes and notifications"),
                toggle(animations_enabled, false, Some("animations-toggle"), |on| {
                    theme::set_animations(on);
                    modify(|s| s.animations = on);
                }),
            )
            .into_element(),
            settings_row(
                move || tr("Language"),
                move || tr("Interface display language; follows the system by default"),
                language_picker(),
            )
            .into_element(),
        ],
    );

    let font_card = card(
        Some(move || tr("Font")),
        vec![
            settings_row(
                move || tr("Interface font"),
                move || {
                    tr("Choose an installed system font; text without an explicit font uses it")
                },
                font_picker(),
            )
            .into_element(),
            settings_row(
                move || tr("Font size"),
                move || tr("Base text size (9-28); scales all text in the interface"),
                font_size_stepper(),
            )
            .into_element(),
            settings_row(
                move || tr("Font weight"),
                move || {
                    tr("Set the regular body weight; headings and emphasis keep their hierarchy")
                },
                font_weight_picker(),
            )
            .into_element(),
            settings_row(
                move || tr("Font width"),
                move || tr("Adjust the spacing between characters"),
                segmented(
                    move || current().font_width,
                    FontWidth::ALL
                        .into_iter()
                        .map(|width| SegOption {
                            value: width.slug().to_owned(),
                            label: Rc::new(move || tr(width.label())),
                        })
                        .collect(),
                    |font_width| modify(|s| s.font_width = font_width),
                ),
            )
            .into_element(),
        ],
    );

    let behavior = card(
        Some(move || tr("Behavior")),
        vec![
            settings_row(
                move || tr("Start page"),
                move || tr("The page the window opens on"),
                segmented(
                    move || current().start_page,
                    START_PAGES
                        .iter()
                        .map(|&(id, label)| SegOption {
                            value: id.to_owned(),
                            label: Rc::new(move || tr(label)),
                        })
                        .collect(),
                    |start_page| modify(|s| s.start_page = start_page),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Refresh rate"),
                move || tr("How often the sampler takes a new sample"),
                segmented(
                    move || current().interval,
                    vec![
                        SegOption {
                            value: 1000u64,
                            label: Rc::new(|| "1 s".to_owned()),
                        },
                        SegOption {
                            value: 2000u64,
                            label: Rc::new(|| "2 s".to_owned()),
                        },
                        SegOption {
                            value: 5000u64,
                            label: Rc::new(|| "5 s".to_owned()),
                        },
                    ],
                    |interval| modify(|s| s.interval = interval),
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Replace Task Manager"),
                move || tr("Point taskmgr.exe at this app (needs an elevated run)"),
                toggle(
                    move || current().replace_task_manager,
                    false,
                    None,
                    |replace| {
                        if act(sys::set_task_manager_replaced(replace), None) {
                            modify(|s| s.replace_task_manager = replace);
                        }
                    },
                ),
            )
            .into_element(),
        ],
    );

    let administrator = card(
        Some(move || tr("Administrator")),
        vec![
            settings_row(
                move || {
                    if elevated_state().elevated {
                        tr("Running elevated")
                    } else {
                        tr("Standard rights — some readings are limited")
                    }
                },
                move || {
                    if elevated_state().elevated {
                        tr("This app runs with administrator rights, so its readings include every process")
                    } else {
                        tr("Per-process network usage needs administrator rights")
                    }
                },
                settings_button(
                    move || tr("Restart elevated"),
                    false,
                    move || elevated_state().elevated,
                    || {
                        let _ = act(sys::restart_elevated(), Some(tr("Restart elevated")));
                    },
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Always start elevated"),
                move || tr("Startup impact needs administrator rights"),
                toggle(
                    move || elevated_state().starts,
                    false,
                    None,
                    |on| {
                        if act(sys::set_starts_elevated(on), None) {
                            set_timeout(Duration::from_millis(1500), refresh_elevation);
                        }
                    },
                ),
            )
            .into_element(),
        ],
    );

    let about = card(
        Some(move || tr("About RTaskManager")),
        vec![
            settings_row(
                move || tr_args("Version %{0}", std::slice::from_ref(&settings_version())),
                move || {
                    if is_development() {
                        tr("development build")
                    } else {
                        tr("release build")
                    }
                },
                settings_button(
                    move || {
                        if update_state().phase == UpdatePhase::Checking {
                            tr("Checking for updates…")
                        } else {
                            tr("Check for updates")
                        }
                    },
                    false,
                    move || {
                        matches!(
                            update_state().phase,
                            UpdatePhase::Checking | UpdatePhase::Downloading
                        )
                    },
                    check_updates,
                ),
            )
            .into_element(),
            settings_row(
                move || tr("Open the release page"),
                move || tr("Download page of the project"),
                settings_button(
                    move || tr("Open the release page"),
                    false,
                    false,
                    || {
                        let _ = act(
                            sys::open_url(
                                "https://github.com/sekzerd/RTaskManager/releases/latest",
                            ),
                            None,
                        );
                    },
                ),
            )
            .into_element(),
            when(
                move || update_state().phase == UpdatePhase::Current,
                move || {
                    ui_text(
                        move || {
                            tr_args(
                                "You are up to date (version %{0})",
                                std::slice::from_ref(&settings_version()),
                            )
                        },
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                },
            )
            .into_element(),
            when(
                move || update_state().phase == UpdatePhase::Available,
                move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(ui_text(
                            move || {
                                tr_args(
                                    "A new version is available: %{0} (current %{1})",
                                    &[update_state().version, settings_version()],
                                )
                            },
                            12.0,
                            Weight::Body,
                            |p| p.text,
                        ))
                        .child(settings_button(
                            move || tr("Update now"),
                            true,
                            move || !update_state().installable,
                            install_update,
                        ))
                },
            )
            .into_element(),
            when(
                move || update_state().phase == UpdatePhase::Downloading,
                move || {
                    ui_text(
                        move || {
                            format!("{} {}%", tr("Downloading update…"), update_state().progress)
                        },
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                },
            )
            .into_element(),
            when(
                move || update_state().phase == UpdatePhase::Installing,
                move || {
                    ui_text(
                        move || tr("Update installed, restarting…"),
                        12.0,
                        Weight::Body,
                        |p| p.muted,
                    )
                },
            )
            .into_element(),
            when(
                move || update_state().phase == UpdatePhase::Error,
                move || {
                    ui_text(
                        move || {
                            tr_args(
                                "Update check failed: %{0}",
                                std::slice::from_ref(&update_state().error),
                            )
                        },
                        12.0,
                        Weight::Body,
                        |p| p.danger,
                    )
                    .number_of_lines(3)
                },
            )
            .into_element(),
        ],
    );

    view()
        .flex_1()
        .flex_col()
        .child(page_heading(
            move || tr("Settings"),
            None::<Rc<dyn Fn() -> String>>,
            Vec::<AnyElement>::new(),
        ))
        .child(
            scroll().flex_1().test_id("settings-scroll").child(
                view()
                    .pl(px(20.0))
                    .pr(px(20.0))
                    .pb(px(24.0))
                    .gap(px(12.0))
                    .child(appearance)
                    .child(font_card)
                    .child(behavior)
                    .child(administrator)
                    .child(about),
            ),
        )
}
