//! Shared cross-cutting infrastructure. Must NEVER import from `crate::modules`.

pub mod agent_hub;
pub mod embedded_frontend;
pub mod errors;
pub mod import_sqlite;
pub mod logging;
pub mod pbac;
pub mod rose_protocol;
pub mod rose_schema;
pub mod security;
pub mod startup;
pub mod sync_queue;
