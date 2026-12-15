//! Navigation is shared state, so a row menu on any page can open another
//! page (Connections → Details, Processes → Details) without importing the
//! shell.

use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Processes,
    Performance,
    AppHistory,
    Startup,
    Users,
    Services,
    Connections,
    Details,
    Settings,
}

impl Page {
    pub fn from_id(id: &str) -> Option<Page> {
        Some(match id {
            "processes" => Page::Processes,
            "performance" => Page::Performance,
            "apphistory" => Page::AppHistory,
            "startup" => Page::Startup,
            "users" => Page::Users,
            "services" => Page::Services,
            "connections" => Page::Connections,
            "details" => Page::Details,
            "settings" => Page::Settings,
            _ => return None,
        })
    }
}

pub fn page() -> Signal<Page> {
    global::<Page>()
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct DetailsPid(pub u32);

/// The process the Details page opens on.
pub fn details_pid() -> u32 {
    global::<DetailsPid>().get().0
}

pub fn set_details_pid(pid: u32) {
    global::<DetailsPid>().set(DetailsPid(pid));
}

/// Opens the Details page on `pid`.
pub fn open_details(pid: u32) {
    set_details_pid(pid);
    page().set(Page::Details);
}
