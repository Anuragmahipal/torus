//! OpenAI provider (GPT-4o, o1, etc.).
//! Implements the same [`AiProvider`] trait as the Anthropic backend.
//! The streaming format differs (choices delta), but the public API is identical.

use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio_stream::StreamExt;
use tracing::{debug, instrument, warn};

use crate::{
    AiError, CompletionRequest, CompletionResponse, Role, StreamEvent,
    provider::{AiProvider, TokenStream},
};

const API_BASE: &str = "https://api.openai.com";
const DEFAULT_MODEL: &str = "gpt-4o";

pub struct OpenAiProvider {
    client: Client,
    api_key: String,
    base_url: String,
    model: String,
    max_tokens: u32,
}

impl OpenAiProvider {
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
            .expect("HTTP client");
        Self {
            client,
            api_key,
            base_url: base_url.unwrap_or_else(|| API_BASE.to_string()),
            model: model.unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            max_tokens,
        }
    }

    fn chat_url(&self) -> String {
        format!("{}/v1/chat/completions", self.base_url)
    }
}

#[derive(Serialize)]
struct OpenAiRequest {
    model: String,
    messages: Vec<OpenAiMessage>,
    max_tokens: u32,
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
}

#[derive(Serialize)]
struct OpenAiMessage {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct OpenAiResponse {
    choices: Vec<OpenAiChoice>,
    model: String,
    usage: OpenAiUsage,
}

#[derive(Deserialize)]
struct OpenAiChoice {
    message: OpenAiChoiceMessage,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiChoiceMessage {
    content: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiUsage {
    prompt_tokens: u32,
    completion_tokens: u32,
}

#[derive(Deserialize)]
struct OpenAiStreamChunk {
    choices: Vec<OpenAiStreamChoice>,
}

#[derive(Deserialize)]
struct OpenAiStreamChoice {
    delta: OpenAiDelta,
}

#[derive(Deserialize)]
struct OpenAiDelta {
    content: Option<String>,
}

#[async_trait]
impl AiProvider for OpenAiProvider {
    fn name(&self) -> &str { "openai" }
    fn default_model(&self) -> &str { DEFAULT_MODEL }

    #[instrument(skip(self, req))]
    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse, AiError> {
        let messages: Vec<OpenAiMessage> = req
            .messages
            .iter()
            .map(|m| OpenAiMessage {
                role: match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                }.to_string(),
                content: m.content.clone(),
            })
            .collect();

        let body = OpenAiRequest {
            model: req.model.clone().unwrap_or_else(|| self.model.clone()),
            messages,
            max_tokens: req.max_tokens.unwrap_or(self.max_tokens),
            stream: false,
            temperature: req.temperature,
        };

        let resp = self
            .client
            .post(self.chat_url())
            .bearer_auth(&self.api_key)
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if status == 429 {
            return Err(AiError::RateLimited { retry_after: None });
        }
        if !resp.status().is_success() {
            return Err(AiError::Http { status, body: resp.text().await.unwrap_or_default() });
        }

        let parsed: OpenAiResponse = resp.json().await.map_err(|e| AiError::Deserialize(e.to_string()))?;
        let content = parsed.choices.first()
            .and_then(|c| c.message.content.clone())
            .unwrap_or_default();
        let finish_reason = parsed.choices.first().and_then(|c| c.finish_reason.clone());

        Ok(CompletionResponse {
            content,
            model: parsed.model,
            input_tokens: parsed.usage.prompt_tokens,
            output_tokens: parsed.usage.completion_tokens,
            stop_reason: finish_reason,
        })
    }

    async fn stream(&self, req: CompletionRequest) -> Result<TokenStream, AiError> {
        let messages: Vec<OpenAiMessage> = req
            .messages
            .iter()
            .map(|m| OpenAiMessage {
                role: match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                }.to_string(),
                content: m.content.clone(),
            })
            .collect();

        let body = OpenAiRequest {
            model: req.model.clone().unwrap_or_else(|| self.model.clone()),
            messages,
            max_tokens: req.max_tokens.unwrap_or(self.max_tokens),
            stream: true,
            temperature: req.temperature,
        };

        let resp = self
            .client
            .post(self.chat_url())
            .bearer_auth(&self.api_key)
            .header("accept", "text/event-stream")
            .json(&body)
            .send()
            .await?;

        let status = resp.status().as_u16();
        if !resp.status().is_success() {
            return Err(AiError::Http { status, body: resp.text().await.unwrap_or_default() });
        }

        let byte_stream = resp.bytes_stream();
        let mut buf = String::new();

        let stream = async_stream::try_stream! {
            tokio::pin!(byte_stream);
            while let Some(chunk) = byte_stream.next().await {
                let chunk = chunk.map_err(|e| AiError::Stream(e.to_string()))?;
                buf.push_str(&String::from_utf8_lossy(&chunk));

                while let Some(pos) = buf.find("\n\n") {
                    let block = buf[..pos].to_string();
                    buf = buf[pos + 2..].to_string();

                    for line in block.lines() {
                        if let Some(data) = line.strip_prefix("data: ") {
                            if data == "[DONE]" {
                                yield StreamEvent::Done { input_tokens: 0, output_tokens: 0 };
                                break;
                            }
                            match serde_json::from_str::<OpenAiStreamChunk>(data) {
                                Ok(chunk) => {
                                    for choice in chunk.choices {
                                        if let Some(text) = choice.delta.content {
                                            yield StreamEvent::Token { text };
                                        }
                                    }
                                }
                                Err(e) => warn!("openai stream parse error: {e}"),
                            }
                        }
                    }
                }
            }
        };

        Ok(Box::pin(stream))
    }

    async fn health_check(&self) -> Result<(), AiError> {
        let resp = self
            .client
            .get(format!("{}/v1/models", self.base_url))
            .bearer_auth(&self.api_key)
            .send()
            .await?;
        if resp.status().is_success() { Ok(()) }
        else { Err(AiError::Http { status: resp.status().as_u16(), body: String::new() }) }
    }
}