//! Torus core orchestration engine.
//!
//! This crate owns:
//! - [`Session`]       — per-invocation context (project root, config, IDs)
//! - [`Orchestrator`]  — the central coordinator that routes commands
//! - [`EventBus`]      — lightweight pub/sub for cross-crate events
//! - [`TorusError`]    — canonical error taxonomy for the whole system

pub mod error;
pub mod event;
pub mod session;

pub use error::TorusError;
pub use event::{Event, EventBus};
pub use session::Session;