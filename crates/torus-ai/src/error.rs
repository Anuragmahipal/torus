use thiserror::Error;

#[derive(Debug, Error)]
pub enum AiError {
    #[error("configuration error: {0}")]
    Configuration(String),

    #[error("unknown provider '{0}'. Valid choices: anthropic, openai, ollama")]
    UnknownProvider(String),

    #[error("HTTP error {status}: {body}")]
    Http { status: u16, body: String },

    #[error("request timed out")]
    Timeout,

    #[error("rate limited — retry after {retry_after:?}s")]
    RateLimited { retry_after: Option<u64> },

    #[error("stream error: {0}")]
    Stream(String),

    #[error("deserialization error: {0}")]
    Deserialize(String),

    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
}