//! AI provider abstraction layer.
//!
//! # Design
//! The central abstraction is [`AiProvider`] — an `async-trait` that every
//! backend (Anthropic, OpenAI, Ollama) implements. The CLI and core crates
//! only ever talk to the trait; switching providers is a config change.
//!
//! Streaming is first-class: [`AiProvider::stream`] returns a typed
//! `Stream<Item = Result<StreamEvent>>` so the CLI can print tokens as they
//! arrive, and plugins can intercept the stream.

pub mod error;
pub mod message;
pub mod provider;
pub mod providers;

pub use error::AiError;
pub use message::{Message, Role, StreamEvent};
pub use provider::{AiProvider, CompletionRequest, CompletionResponse, ProviderFactory};