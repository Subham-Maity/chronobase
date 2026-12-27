//! Progress tracking for every long-running, user-visible operation (D15): one
//! [`OperationHub`] in core, linked to each button by a string key.

pub mod hub;
pub mod model;

pub use hub::{OpHandle, OpStageHandle, OperationHub};
pub use model::{OpKind, OpSnapshot, OpState};
