//! Shared vocabulary for RTaskManager: the data the UI renders, the failures
//! that cross the process boundary, the loopback protocol and small helpers.
//!
//! This crate deliberately has no OS dependency. It is linked into both the UI
//! and the agent, so anything that touches the system would have to live
//! elsewhere — which is the whole point of the split: the UI cannot call Win32
//! even by accident.

pub mod error;
pub mod model;
pub mod paths;
pub mod protocol;
pub mod version;

pub use error::{Failure, Result};
pub use model::{
    Adapter, AppEntry, ConnInfo, CpuTopology, DeletedService, DiskInfo, GpuAdapter, Hardware,
    HistoryRange, MemoryModule, NetInfo, ProcRow, ServiceItem, SessionInfo, Snapshot, StartupItem,
    Volume, strip_exe_suffix,
};
