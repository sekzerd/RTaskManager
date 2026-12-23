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
