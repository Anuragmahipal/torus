//! Embedding abstraction.
//!
//! MVP: sparse TF-IDF for FTS-backed search.
//! Production path: replace with a dense embedder calling a remote API
//! (e.g. `text-embedding-3-small`) or a local ONNX model.

use async_trait::async_trait;

use crate::error::IndexError;

pub type Embedding = Vec<f32>;

#[async_trait]
pub trait Embedder: Send + Sync {
    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Embedding>, IndexError>;
    fn dimension(&self) -> usize;
}

/// A no-op embedder used in MVP where FTS replaces vector search.
pub struct NullEmbedder;

#[async_trait]
impl Embedder for NullEmbedder {
    async fn embed(&self, texts: Vec<String>) -> Result<Vec<Embedding>, IndexError> {
        Ok(texts.iter().map(|_| vec![]).collect())
    }
    fn dimension(&self) -> usize { 0 }
}