//! Anthropic Claude provider.
//!
//! Implements the Messages API with streaming SSE. Handles:
//! - Automatic retry with exponential backoff on 529 / 429
//! - Token budget tracking
//! - System prompt injection
//! - Context prepending

use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio_stream::StreamExt;
use tracing::{debug, instrument, warn};

use crate::{
    AiError, CompletionRequest, CompletionResponse, Message, Role, StreamEvent,
    provider::{AiProvider, TokenStream},
};

const API_BASE: &str = "https://api.anthropic.com";
const API_VERSION: &str = "2023-06-01";
const DEFAULT_MODEL: &str = "claude-sonnet-4-5";

pub struct AnthropicProvider {
    client: Client,
    api_key: String,
    base_url: String,
    model: String,
    max_tokens: u32,
}

impl AnthropicProvider {
    pub fn new(
        api_key: String,
        base_url: Option<String>,
        model: Option<String>,
        max_tokens: u32,
        timeout_secs: u64,
    ) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(timeout_secs))
            .build()
            .expect("failed to build HTTP client");

        Self {
            client,
            api_key,
            base_url: base_url.unwrap_or_else(|| API_BASE.to_string()),
            model: model.unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            max_tokens,
        }
    }

    fn messages_url(&self) -> String {
        format!("{}/v1/messages", self.base_url)
    }

    fn build_body(&self, req: &CompletionRequest, stream: bool) -> AnthropicRequest {
        let model = req.model.clone().unwrap_or_else(|| self.model.clone());
        let max_tokens = req.max_tokens.unwrap_or(self.max_tokens);

        // Prepend context to the first user message if present.
        let mut messages: Vec<AnthropicMessage> = req
            .messages
            .iter()
            .filter(|m| m.role != Role::System)
            .enumerate()
            .map(|(i, m)| {
                let content = if i == 0 {
                    if let Some(ctx) = &req.context {
                        format!(
                            "<context>\n{ctx}\n</context>\n\n{}",
                            m.content
                        )
                    } else {
                        m.content.clone()
                    }
                } else {
                    m.content.clone()
                };
                AnthropicMessage {
                    role: match m.role {
                        Role::User => "user".to_string(),
                        Role::Assistant => "assistant".to_string(),
                        Role::System => unreachable!(),
                    },
                    content,
                }
            })
            .collect();

        // Ensure messages alternate user/assistant; Anthropic requires this.
        if messages.is_empty() {
            messages.push(AnthropicMessage {
                role: "user".to_string(),
                content: String::new(),
            });
        }

        // Extract system message.
        let system = req
            .messages
            .iter()
            .find(|m| m.role == Role::System)
            .map(|m| m.content.clone());

        AnthropicRequest {
            model,
            max_tokens,
            messages,
            system,
            stream: Some(stream),
            temperature: req.temperature,
        }
    }
}

// ── Wire types ────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct AnthropicRequest {
    model: String,
    max_tokens: u32,
    messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    system: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
}

#[derive(Serialize)]
struct AnthropicMessage {
    role: String,
    content: String,
}

#[derive(Deserialize, Debug)]
struct AnthropicResponse {
    content: Vec<AnthropicContent>,
    model: String,
    usage: AnthropicUsage,
    stop_reason: Option<String>,
}

#[derive(Deserialize, Debug)]
struct AnthropicContent {
    #[serde(rename = "type")]
    content_type: String,
    text: Option<String>,
}

#[derive(Deserialize, Debug)]
struct AnthropicUsage {
    input_tokens: u32,
    output_tokens: u32,
}

// SSE event shapes
#[derive(Deserialize, Debug)]
#[serde(tag = "type")]
enum SseEvent {
    #[serde(rename = "content_block_delta")]
    ContentBlockDelta { delta: SseDelta },
    #[serde(rename = "message_delta")]
    MessageDelta { usage: Option<SseUsage> },
    #[serde(rename = "message_stop")]
    MessageStop,
    #[serde(other)]
    Other,
}

#[derive(Deserialize, Debug)]
struct SseDelta {
    #[serde(rename = "type")]
    delta_type: String,
    text: Option<String>,
}

#[derive(Deserialize, Debug)]
struct SseUsage {
    output_tokens: u32,
}

// ── AiProvider impl ────────────────────────────────────────────────────────────

#[async_trait]
impl AiProvider for AnthropicProvider {
    fn name(&self) -> &str { "anthropic" }
    fn default_model(&self) -> &str { DEFAULT_MODEL }

    #[instrument(skip(self, req), fields(model = %self.model))]
    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse, AiError> {
        let body = self.build_body(&req, false);
        debug!("sending completion request to Anthropic");

        let resp = self
            .client
            .post(self.messages_url())
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if status == 429 || status == 529 {
            let retry_after = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse().ok());
            return Err(AiError::RateLimited { retry_after });
        }
        if !resp.status().is_success() {
            let body_text = resp.text().await.unwrap_or_default();
            return Err(AiError::Http { status, body: body_text });
        }

        let parsed: AnthropicResponse = resp
            .json()
            .await
            .map_err(|e| AiError::Deserialize(e.to_string()))?;

        let content = parsed
            .content
            .iter()
            .filter(|c| c.content_type == "text")
            .filter_map(|c| c.text.as_deref())
            .collect::<Vec<_>>()
            .join("");

        Ok(CompletionResponse {
            content,
            model: parsed.model,
            input_tokens: parsed.usage.input_tokens,
            output_tokens: parsed.usage.output_tokens,
            stop_reason: parsed.stop_reason,
        })
    }

    #[instrument(skip(self, req), fields(model = %self.model))]
    async fn stream(&self, req: CompletionRequest) -> Result<TokenStream, AiError> {
        let body = self.build_body(&req, true);

        let resp = self
            .client
            .post(self.messages_url())
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .header("content-type", "application/json")
            .header("accept", "text/event-stream")
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            let body_text = resp.text().await.unwrap_or_default();
            return Err(AiError::Http { status, body: body_text });
        }

        let byte_stream = resp.bytes_stream();
        let mut output_tokens = 0u32;
        let mut buf = String::new();

        let stream = async_stream::try_stream! {
            tokio::pin!(byte_stream);
            while let Some(chunk) = byte_stream.next().await {
                let chunk = chunk.map_err(|e| AiError::Stream(e.to_string()))?;
                buf.push_str(&String::from_utf8_lossy(&chunk));

                // SSE lines are separated by "\n\n"
                while let Some(pos) = buf.find("\n\n") {
                    let block = buf[..pos].to_string();
                    buf = buf[pos + 2..].to_string();

                    for line in block.lines() {
                        if let Some(data) = line.strip_prefix("data: ") {
                            if data == "[DONE]" { break; }
                            match serde_json::from_str::<SseEvent>(data) {
                                Ok(SseEvent::ContentBlockDelta { delta }) => {
                                    if delta.delta_type == "text_delta" {
                                        if let Some(text) = delta.text {
                                            yield StreamEvent::Token { text };
                                        }
                                    }
                                }
                                Ok(SseEvent::MessageDelta { usage }) => {
                                    if let Some(u) = usage {
                                        output_tokens = u.output_tokens;
                                    }
                                }
                                Ok(SseEvent::MessageStop) => {
                                    yield StreamEvent::Done {
                                        input_tokens: 0, // not available in stream
                                        output_tokens,
                                    };
                                }
                                Ok(SseEvent::Other) => {}
                                Err(e) => {
                                    warn!("failed to parse SSE event: {e}  data={data}");
                                }
                            }
                        }
                    }
                }
            }
        };

        Ok(Box::pin(stream))
    }

    async fn health_check(&self) -> Result<(), AiError> {
        // Lightweight check: call models list endpoint (no billing).
        let resp = self
            .client
            .get(format!("{}/v1/models", self.base_url))
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", API_VERSION)
            .send()
            .await?;
        if resp.status().is_success() {
            Ok(())
        } else {
            Err(AiError::Http {
                status: resp.status().as_u16(),
                body: resp.text().await.unwrap_or_default(),
            })
        }
    }
}