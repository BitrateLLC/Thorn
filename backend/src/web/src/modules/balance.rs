//! Money users keep with the site. They put it in through the payment channels, pay orders
//! with it, and refunds can go there.
pub mod contracts;
pub mod controller;
pub mod features;
pub mod ledger;
pub mod topups;

/// The code of paying from the balance, where otherwise that of a payment channel is.
pub const CHANNEL: &str = "balance";
