//! Processes page: the two-section app / background table, its executable
//! grouping, the row delegates and the per-row context menu. The Details page
//! reuses `MenuTarget`/`RowAction` for its own row menu.

mod model;
mod page;
mod table;

pub use model::ProcTable;
pub(crate) use model::{MenuTarget, RowAction};
