//! Windows integration layer.
//!
//! One submodule per OS domain (services, startup entries, connections,
//! sessions, process actions, windows, icons, GPU adapters, shell actions,
//! text helpers, updating and the Task Manager replacement). The public API is
//! re-exported here, so callers keep using `crate::win::<item>`.
//!
//! Everything degrades gracefully (an empty list or an error string) so the UI
//! can surface a failure without panicking.

mod connections;
mod fileinfo;
mod gpu;
mod icon;
mod process;
mod services;
mod sessions;
mod shell;
mod startup;
mod system;
mod text;
mod update;
mod window;

pub use connections::{ConnInfo, list_connections};
pub use gpu::{GpuAdapter, gpu_adapters};
pub use icon::icon_rgba;
pub use process::{
    create_dump, efficiency_mode, is_host_process, process_extras, set_efficiency,
    terminate_process, terminate_process_tree, thread_counts,
};
pub use services::{ServiceItem, list_services, service_control};
pub use sessions::{
    SessionInfo, current_session_id, disconnect_session, list_sessions, logoff_session,
};
pub use shell::{open_file_location, open_url, run_new_task, search_online, show_properties};
pub use startup::{StartupItem, list_startup, set_startup_enabled};
pub use system::{set_task_manager_replaced, task_manager_replaced};
pub use text::{exe_from_command, nt_path_to_win};
pub use update::{RELEASES_URL, fetch_latest_version, install_update, version_is_newer};
pub use window::{main_window, set_window_topmost, window_is_topmost, window_owners};
