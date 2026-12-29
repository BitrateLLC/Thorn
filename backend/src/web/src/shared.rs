//! Shared cross-cutting infrastructure. Must NEVER import from `crate::modules`.

pub mod agent_hub;
pub mod cookies;
pub mod embedded_frontend;
pub mod errors;
pub mod form;
pub mod http_client;
pub mod import_sqlite;
pub mod live;
pub mod logging;
pub mod page_security;
pub mod pbac;
pub mod response;
pub mod rose_protocol;
pub mod rose_schema;
pub mod security;
pub mod startup;
pub mod sync_queue;
pub mod text;
pub mod ttl_store;
pub mod tx;
