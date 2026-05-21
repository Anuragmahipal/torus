use thiserror::Error;

#[derive(Debug, Error)]
pub enum IndexError {
    #[error("file walk error: {0}")]
    Walk(String),
    #[error("embedding error: {0}")]
    Embedding(String),
    #[error("storage error: {0}")]
    Storage(String),
}