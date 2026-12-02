//! Connection management feature module.

pub mod error;
pub mod least_privilege;
pub mod model;
pub mod repository;
pub mod service;

pub use error::ConnectionError;
pub use least_privilege::generate_least_privilege_script;
pub use model::{Connection, CreateConnectionInput, DbKind, PgBackupFormat, UpdateConnectionInput};
pub use repository::{ConnectionRepository, StoreConnectionRepository};
pub use service::{ConnectionService, DefaultConnectionService};
