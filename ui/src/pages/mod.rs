//! The pages, one module each.

pub mod apphistory;
pub mod connections;
pub mod details;
pub mod performance;
pub mod processes;
pub mod services;
pub mod settings;
pub mod startup;
pub mod users;

use nsh_core::prelude::*;

use crate::nav::{Page, details_pid, page};

/// The page the rail selected, built as one dynamic region so a switch
/// replaces the whole page.
pub fn page_content() -> AnyElement {
    match page().get() {
        Page::Processes => processes::processes_page().into_element(),
        Page::Performance => performance::performance_page().into_element(),
        Page::Details => details::details_page(details_pid()).into_element(),
        Page::Settings => settings::settings_page().into_element(),
        Page::Services => services::services_page().into_element(),
        Page::Users => users::users_page().into_element(),
        Page::Connections => connections::connections_page().into_element(),
        Page::Startup => startup::startup_page().into_element(),
        Page::AppHistory => apphistory::app_history_page().into_element(),
    }
}
