//! Shared cross-cutting infrastructure. Must NEVER import from `crate::modules`.

pub mod agent_hub;
pub mod embedded_frontend;
pub mod errors;
pub mod logging;
pub mod pbac;
pub mod rose_protocol;
pub mod security;
pub mod startup;
