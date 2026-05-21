//! Ollama provider for local model inference.
//! Talks to the Ollama REST API (default: http://localhost:11434).

use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio_stream::StreamExt;
use tracing::{instrument, warn};

use crate::{
    AiError, CompletionRequest, CompletionResponse, Role, StreamEvent,
    provider::{AiProvider, TokenStream},
};

const DEFAULT_MODEL: &str = "llama3";

pub struct OllamaProvider {
    client: Client,
    base_url: String,
    model: String,
    max_tokens: u32,
}

impl OllamaProvider {
    pub fn new(base_url: String, model: Option<String>, max_tokens: u32) -> Self {
        Self {
            client: Client::new(),
            base_url,
            model: model.unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            max_tokens,
        }
    }

    fn chat_url(&self) -> String {
        format!("{}/api/chat", self.base_url)
    }
}

#[derive(Serialize)]
struct OllamaRequest {
    model: String,
    messages: Vec<OllamaMessage>,
    stream: bool,
    options: OllamaOptions,
}

#[derive(Serialize)]
struct OllamaMessage {
    role: String,
    content: String,
}

#[derive(Serialize)]
struct OllamaOptions {
    num_predict: u32,
}

#[derive(Deserialize)]
struct OllamaStreamChunk {
    message: OllamaChunkMessage,
    done: bool,
    #[serde(default)]
    eval_count: u32,
    #[serde(default)]
    prompt_eval_count: u32,
}

#[derive(Deserialize)]
struct OllamaChunkMessage {
    content: String,
}

#[async_trait]
impl AiProvider for OllamaProvider {
    fn name(&self) -> &str { "ollama" }
    fn default_model(&self) -> &str { DEFAULT_MODEL }

    #[instrument(skip(self, req))]
    async fn complete(&self, req: CompletionRequest) -> Result<CompletionResponse, AiError> {
        // Collect the stream for a non-streaming complete.
        use tokio_stream::StreamExt as _;
        let mut stream = self.stream(req).await?;
        let mut content = String::new();
        let mut output_tokens = 0u32;

        while let Some(event) = stream.next().await {
            match event? {
                StreamEvent::Token { text } => content.push_str(&text),
                StreamEvent::Done { output_tokens: ot, .. } => { output_tokens = ot; }
                StreamEvent::Warning { .. } => {}
            }
        }

        Ok(CompletionResponse {
            content,
            model: self.model.clone(),
            input_tokens: 0,
            output_tokens,
            stop_reason: Some("stop".to_string()),
        })
    }

    async fn stream(&self, req: CompletionRequest) -> Result<TokenStream, AiError> {
        let messages: Vec<OllamaMessage> = req
            .messages
            .iter()
            .map(|m| OllamaMessage {
                role: match m.role {
                    Role::System => "system",
                    Role::User => "user",
                    Role::Assistant => "assistant",
                }.to_string(),
                content: m.content.clone(),
            })
            .collect();

        let body = OllamaRequest {
            model: req.model.clone().unwrap_or_else(|| self.model.clone()),
            messages,
            stream: true,
            options: OllamaOptions { num_predict: self.max_tokens },
        };

        let resp = self
            .client
            .post(self.chat_url())
            .json(&body)
            .send()
            .await?;

        if !resp.status().is_success() {
            return Err(AiError::Http {
                status: resp.status().as_u16(),
                body: resp.text().await.unwrap_or_default(),
            });
        }

        let byte_stream = resp.bytes_stream();

        let stream = async_stream::try_stream! {
            tokio::pin!(byte_stream);
            let mut buf = String::new();
            while let Some(chunk) = byte_stream.next().await {
                let chunk = chunk.map_err(|e| AiError::Stream(e.to_string()))?;
                buf.push_str(&String::from_utf8_lossy(&chunk));

                // Ollama sends one JSON object per line.
                while let Some(nl) = buf.find('\n') {
                    let line = buf[..nl].to_string();
                    buf = buf[nl + 1..].to_string();
                    if line.trim().is_empty() { continue; }
                    match serde_json::from_str::<OllamaStreamChunk>(&line) {
                        Ok(chunk) => {
                            if !chunk.message.content.is_empty() {
                                yield StreamEvent::Token { text: chunk.message.content };
                            }
                            if chunk.done {
                                yield StreamEvent::Done {
                                    input_tokens: chunk.prompt_eval_count,
                                    output_tokens: chunk.eval_count,
                                };
                            }
                        }
                        Err(e) => warn!("ollama stream parse error: {e} line={line}"),
                    }
                }
            }
        };

        Ok(Box::pin(stream))
    }

    async fn health_check(&self) -> Result<(), AiError> {
        let resp = self
            .client
            .get(format!("{}/api/tags", self.base_url))
            .send()
            .await?;
        if resp.status().is_success() { Ok(()) }
        else { Err(AiError::Http { status: resp.status().as_u16(), body: String::new() }) }
    }
}