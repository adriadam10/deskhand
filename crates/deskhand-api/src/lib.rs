//! Thin client for the Zammad REST API: only the endpoints deskhand uses, with typed models.
//!
//! No GUI code here, so it can be tested against a local Zammad without opening a window.

mod client;
mod error;
pub mod model;

pub use client::Client;
pub use error::{Error, Result};
