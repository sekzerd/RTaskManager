//! Windows integration layer.
//!
//! One submodule per OS domain (services, startup entries, connections,
//! sessions, process actions, windows, icons, GPU adapters, shell actions,
//! text helpers, updating and the Task Manager replacement).
//!
//! This crate is linked **only** into `rtm-agent`. Nothing here may be called
//! from the UI process, which is why the UI depends on `rtm-types` alone: the
//! separation is enforced by the dependency graph, not by convention.
//!
//! Everything degrades gracefully (an empty list or a translatable failure) so
//! the UI can surface a problem without the agent panicking.

mod connections;
mod cpu;
mod elevate;
mod fileinfo;
mod fonts;
mod gpu;
mod icon;
mod process;
mod services;
mod sessions;
mod shell;
mod startup;
mod startup_impact;
mod system;
mod text;
mod update;
mod window;

pub use connections::list_connections;
pub use cpu::cpu_topology;
pub use elevate::{is_elevated, restart_elevated, set_starts_elevated, starts_elevated};
pub use fileinfo::file_publisher;
pub use fonts::system_fonts;
pub use gpu::{gpu_adapters, gpu_temperature};
pub use icon::icon_rgba;
pub use process::{
    create_dump, efficiency_mode, is_host_process, process_extras, set_efficiency,
    terminate_process, terminate_process_tree, thread_counts,
};
pub use services::{
    delete_service, list_services, purge_service_backup, restore_service, restore_service_now,
    service_control, service_exists,
};
pub use sessions::{current_session_id, disconnect_session, list_sessions, logoff_session};
pub use shell::{open_file_location, open_url, run_new_task, search_online, show_properties};
pub use startup::{list_startup, set_startup_enabled};
pub use startup_impact::startup_impact;
pub use system::{set_task_manager_replaced, task_manager_replaced};
pub use text::{exe_from_command, nt_path_to_win};
pub use update::{
    LATEST_RELEASE_API_URL, LATEST_YML_URL, RELEASES_URL, fetch_latest_version, install_update,
    system_proxy, version_is_newer,
};
pub use window::{main_window, set_window_topmost, window_owners};
