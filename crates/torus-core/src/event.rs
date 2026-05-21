//! Lightweight async event bus for cross-crate communication.
//!
//! Components broadcast [`Event`]s via an [`EventBus`]. Subscribers receive
//! a clone of each event they care about. This decouples the indexer, AI
//! layer, CLI output, and plugins without introducing direct dependencies.
//!
//! # Design
//! - Built on [`tokio::sync::broadcast`] for efficient fan-out.
//! - Subscribers filter client-side; the bus itself is untyped at the enum level.
//! - Missing events (lagged subscriber) silently skip; critical paths must not
//!   depend on delivery guarantees.

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::warn;

const BUS_CAPACITY: usize = 256;

/// Every observable event in the system.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    // ── Indexer ───────────────────────────────────────────────────────────────
    /// Indexing has started for a project.
    IndexStarted { path: String, file_count: usize },
    /// A single file has been indexed.
    FileIndexed { path: String, chunks: usize },
    /// Indexing is complete.
    IndexComplete { path: String, total_chunks: usize, elapsed_ms: u64 },

    // ── AI ────────────────────────────────────────────────────────────────────
    /// A token has been streamed from the model.
    TokenStreamed { token: String },
    /// A complete AI response has been received.
    ResponseComplete { tokens_used: u32 },

    // ── Plugin ────────────────────────────────────────────────────────────────
    /// A plugin was loaded.
    PluginLoaded { name: String, version: String },
    /// A plugin produced output.
    PluginOutput { plugin: String, content: String },

    // ── Session ───────────────────────────────────────────────────────────────
    /// User command was parsed and dispatched.
    CommandDispatched { command: String },
    /// An error occurred (non-fatal, logged and surfaced).
    ErrorOccurred { message: String, recoverable: bool },
}

impl Event {
    pub fn kind(&self) -> &'static str {
        match self {
            Event::IndexStarted { .. }   => "index_started",
            Event::FileIndexed { .. }    => "file_indexed",
            Event::IndexComplete { .. }  => "index_complete",
            Event::TokenStreamed { .. }  => "token_streamed",
            Event::ResponseComplete { .. } => "response_complete",
            Event::PluginLoaded { .. }   => "plugin_loaded",
            Event::PluginOutput { .. }   => "plugin_output",
            Event::CommandDispatched { .. } => "command_dispatched",
            Event::ErrorOccurred { .. }  => "error_occurred",
        }
    }
}

/// Shared event bus handle. Cheap to clone — the underlying channel is Arc-wrapped.
#[derive(Clone)]
pub struct EventBus {
    sender: Arc<broadcast::Sender<Event>>,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(BUS_CAPACITY);
        Self { sender: Arc::new(sender) }
    }

    /// Publish an event. Non-blocking; drops silently if no subscribers.
    pub fn emit(&self, event: Event) {
        if let Err(e) = self.sender.send(event) {
            // Only log at trace because no subscribers is expected during startup.
            tracing::trace!("event bus: no active subscribers ({})", e);
        }
    }

    /// Subscribe to the bus. Returns a receiver that yields cloned events.
    pub fn subscribe(&self) -> EventReceiver {
        EventReceiver {
            inner: self.sender.subscribe(),
        }
    }

    /// Number of active subscribers.
    pub fn subscriber_count(&self) -> usize {
        self.sender.receiver_count()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}

/// A handle for receiving events. Each receiver is independent.
pub struct EventReceiver {
    inner: broadcast::Receiver<Event>,
}

impl EventReceiver {
    /// Receive the next event. Returns `None` when the bus is closed.
    pub async fn recv(&mut self) -> Option<Event> {
        loop {
            match self.inner.recv().await {
                Ok(event) => return Some(event),
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    warn!("event bus: subscriber lagged by {n} events — some events were dropped");
                    // Continue receiving from the new tail.
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }
}