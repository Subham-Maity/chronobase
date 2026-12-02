//! Automated restore drills, post-restore assertions, and sandbox preview (P2-01, P2-02, P2-09).

pub mod model;
pub mod service;

pub use model::{DrillAssertion, DrillAssertionOutcome, DrillResult};
pub use service::run_restore_drill;

