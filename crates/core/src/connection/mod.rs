//! Connection management feature module.

pub mod diagnostics;
pub mod error;
pub mod least_privilege;
pub mod model;
pub mod presets;
pub mod repository;
pub mod service;
pub mod tunnel;

pub use diagnostics::{ConnectionDiagnostics, inspect_connection_url};
pub use error::ConnectionError;
pub use least_privilege::generate_least_privilege_script;
pub use model::{Connection, CreateConnectionInput, DbKind, PgBackupFormat, UpdateConnectionInput};
pub use presets::{CloudPreset, cloud_provider_presets};
pub use repository::{ConnectionRepository, StoreConnectionRepository};
pub use service::{ConnectionService, DefaultConnectionService};
pub use tunnel::{SshTunnelConfig, SshTunnelGuard, rewrite_url_for_local_tunnel};
