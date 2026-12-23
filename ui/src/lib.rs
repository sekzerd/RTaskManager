//! RTaskManager: a Windows 11-style Task Manager in Rust on Native Shell.
//!
//! The UI is Rust in this crate: the window, layout and interaction are built
//! from `nsh_core`'s elements and `nsh_base`'s behaviors, and everything that
//! touches the system is in [`sys`].

// `AccessibilityState` and friends are `#[non_exhaustive]`: building them
// means `Default::default()` then assigning the fields the UI sets.
#![allow(clippy::field_reassign_with_default)]

mod app;
mod format;
mod i18n;
mod nav;
mod pages;
mod recycle;
mod settings;
mod shell;
mod state;
mod sys;
mod theme;
mod ui;
mod updater;

use nsh_core::prelude::*;

/// This crate's UI set (`nsh.json` `"rust"`): the root component the test
/// runner and package describe.
#[native_module("rtaskmanager/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

pub use app::App;

/// The helper the services recycle bin starts elevated:
/// `--restore-service <name> <backup> <result>`. It opens no window and
/// prints nothing; a failure is written to `<result>` as JSON so the window
/// that is waiting can translate it.
pub fn service_helper() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    let start = args.iter().position(|arg| arg == "--restore-service")?;
    let name = args.get(start + 1)?;
    let backup = args.get(start + 2)?;
    let result = args.get(start + 3)?;
    match sys::restore_service_now(name, std::path::Path::new(backup)) {
        Ok(()) => Some(0),
        Err(failure) => {
            if let Ok(json) = serde_json::to_string(&failure) {
                let _ = std::fs::write(result, json);
            }
            Some(1)
        }
    }
}
