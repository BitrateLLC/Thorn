//! Upgrading Rose on the machines from the panel.
//!
//! The panel only names a release; each host fetches it from the official repository and
//! installs it itself (see `rose-server/src/remote_upgrade.rs`). [`rollout`] decides who
//! goes when, [`releases`] what the newest release is. Nothing here is stored: after a
//! panel restart the machines' reported versions tell where things stand.

pub mod contracts;
pub mod controller;
pub mod releases;
pub mod rollout;

pub use rollout::Upgrades;
