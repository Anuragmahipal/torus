//! The [`AiProvider`] trait and factory.

use std::pin::Pin;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio_stream::Stream;

use crate::{AiError, Message, StreamEvent};

pub type TokenStream = Pin<Box<dyn Stream<Item = Result<StreamEvent, AiError>> + Send>>;

/// A request to an AI provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionRequest {
    pub messages: Vec<Message>,
    pub model: Option<String>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    /// Injected context (e.g. code snippets from the indexer).
    pub context: Option<String>,
}

impl CompletionRequest {
    pub fn simple(user_message: impl Into<String>) -> Self {
        Self {
            messages: vec![Message::user(user_message)],
            model: None,
            max_tokens: None,
            temperature: None,
            context: None,
        }
    }

    pub fn with_context(mut self, ctx: impl Into<String>) -> Self {
        self.context = Some(ctx.into());
        self
    }
}

/// A completed (non-streaming) response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionResponse {
    pub content: String,
    pub model: String,
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub stop_reason: Option<String>,
}

/// The core abstraction for all AI backends.
#[async_trait]
pub trait AiProvider: Send + Sync {
    /// Human-readable name (e.g. "anthropic", "openai", "ollama").
    fn name(&self) -> &str;

    /// The default model for this provider.
    fn default_model(&self) -> &str;

    /// Non-streaming completion. Implementations may call `stream()` internally.
    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse, AiError>;

    /// Streaming completion. Returns a typed async stream of events.
    async fn stream(&self, req: CompletionRequest) -> Result<TokenStream, AiError>;

    /// Validate connectivity and credentials. Called at startup.
    async fn health_check(&self) -> Result<(), AiError>;
}

/// Build a provider from the resolved configuration.
pub struct ProviderFactory;

impl ProviderFactory {
    pub fn build(config: &torus_config::AiConfig) -> Result<Box<dyn AiProvider>, AiError> {
        use crate::providers::{anthropic::AnthropicProvider, ollama::OllamaProvider, openai::OpenAiProvider};

        match config.provider.as_str() {
            "anthropic" => {
                let api_key = config.api_key.clone().ok_or_else(|| {
                    AiError::Configuration("No API key for Anthropic. Set ANTHROPIC_API_KEY.".into())
                })?;
                Ok(Box::new(AnthropicProvider::new(
                    api_key,
                    config.base_url.clone(),
                    config.model.clone(),
                    config.max_tokens,
                    config.timeout_secs,
                )))
            }
            "openai" => {
                let api_key = config.api_key.clone().ok_or_else(|| {
                    AiError::Configuration("No API key for OpenAI. Set OPENAI_API_KEY.".into())
                })?;
                Ok(Box::new(OpenAiProvider::new(
                    api_key,
                    config.base_url.clone(),
                    config.model.clone(),
                    config.max_tokens,
                    config.timeout_secs,
                )))
            }
            "ollama" => {
                let base_url = config
                    .base_url
                    .clone()
                    .unwrap_or_else(|| "http://localhost:11434".into());
                Ok(Box::new(OllamaProvider::new(
                    base_url,
                    config.model.clone(),
                    config.max_tokens,
                )))
            }
            other => Err(AiError::UnknownProvider(other.to_string())),
        }
    }
}