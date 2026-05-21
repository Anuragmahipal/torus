//! Torus codebase indexer.
//!
//! # Pipeline
//! ```text
//! project directory
//!        │
//!        ▼
//!   FileWalker  — respects .gitignore, torus exclude patterns, size limits
//!        │
//!        ▼
//!   Chunker     — splits files into overlapping token windows
//!        │
//!        ▼
//!   Embedder    — generates dense vectors (pluggable: local / remote)
//!        │
//!        ▼
//!   VectorStore — persists chunks + vectors, supports ANN search
//! ```
//!
//! The indexer is incremental: files are hashed and only re-indexed when
//! their content changes.

pub mod chunker;
pub mod embedder;
pub mod error;
pub mod walker;

use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tracing::{debug, info, instrument, warn};

use torus_config::IndexerConfig;
use torus_core::{Event, EventBus};
use torus_store::{ChunkLocation as StoreChunkLocation, ChunkRef as StoreChunkRef, IndexedFileRef, Store};

pub use chunker::Chunk;
pub use error::IndexError;
pub use walker::FileWalker;

/// A fully indexed document: file path + all its chunks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedFile {
    pub path: String,
    pub hash: String,
    pub language: Option<String>,
    pub chunks: Vec<Chunk>,
}

/// The top-level indexer.
pub struct Indexer {
    config: IndexerConfig,
    store: Store,
    bus: EventBus,
}

impl Indexer {
    pub fn new(config: IndexerConfig, store: Store, bus: EventBus) -> Self {
        Self { config, store, bus }
    }

    /// Index all eligible files under `root`. Returns total chunks indexed.
    #[instrument(skip(self), fields(root = %root.display()))]
    pub async fn index(&self, root: &Path) -> Result<IndexStats> {
        let started = Instant::now();
        let walker = FileWalker::new(root, &self.config);
        let files: Vec<_> = walker.collect()?;
        let file_count = files.len();

        info!("discovered {file_count} files to consider");
        self.bus.emit(Event::IndexStarted {
            path: root.display().to_string(),
            file_count,
        });

        let mut stats = IndexStats::default();

        for file_path in files {
            match self.index_file(&file_path).await {
                Ok(Some(indexed)) => {
                    let chunks = indexed.chunks.len();
                    let stored_chunks: Vec<StoreChunkRef> = indexed
                        .chunks
                        .iter()
                        .map(|chunk| StoreChunkRef {
                            id: chunk.id.clone(),
                            file_path: chunk.file_path.clone(),
                            start_line: chunk.location.start_line,
                            end_line: chunk.location.end_line,
                            start_byte: chunk.location.start_byte,
                            end_byte: chunk.location.end_byte,
                            location: StoreChunkLocation {
                                start_line: chunk.location.start_line,
                                end_line: chunk.location.end_line,
                                start_byte: chunk.location.start_byte,
                                end_byte: chunk.location.end_byte,
                            },
                            content: chunk.content.clone(),
                            language: chunk.language.clone(),
                        })
                        .collect();

                    let stored_file = IndexedFileRef {
                        path: &indexed.path,
                        hash: &indexed.hash,
                        language: indexed.language.as_deref(),
                        chunks: &stored_chunks,
                    };

                    self.store.upsert_file(&stored_file).await?;
                    self.bus.emit(Event::FileIndexed {
                        path: file_path.display().to_string(),
                        chunks,
                    });
                    stats.files_indexed += 1;
                    stats.total_chunks += chunks;
                }
                Ok(None) => {
                    // File unchanged; skip.
                    stats.files_skipped += 1;
                    debug!("skipped unchanged file: {}", file_path.display());
                }
                Err(e) => {
                    warn!("failed to index {}: {e}", file_path.display());
                    stats.errors += 1;
                }
            }
        }

        stats.elapsed_ms = started.elapsed().as_millis() as u64;
        self.bus.emit(Event::IndexComplete {
            path: root.display().to_string(),
            total_chunks: stats.total_chunks,
            elapsed_ms: stats.elapsed_ms,
        });

        info!("indexing complete: {:?}", stats);
        Ok(stats)
    }

    /// Index a single file. Returns `None` if the file is unchanged.
    async fn index_file(&self, path: &Path) -> Result<Option<IndexedFile>> {
        let content = tokio::fs::read_to_string(path).await?;
        let hash = sha256_hex(content.as_bytes());

        // Check if we've already indexed this exact version.
        if let Some(existing) = self.store.get_file_by_path(&path.display().to_string()).await? {
            if existing.hash == hash {
                return Ok(None);
            }
        }

        let language = detect_language(path);
        let chunks = chunker::chunk_text(&content, path, &self.config, &language);

        Ok(Some(IndexedFile {
            path: path.display().to_string(),
            hash,
            language,
            chunks,
        }))
    }

    /// Search the index semantically.
    pub async fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchResult>> {
        // For MVP: full-text search via SQLite FTS5.
        // Production path: generate query embedding → cosine ANN in vector store.
        let raw = self.store.fts_search(query, limit).await?;
        Ok(raw
            .into_iter()
            .map(|(chunk, score)| SearchResult { chunk, score })
            .collect())
    }
}

/// Search result with relevance score.
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub chunk: StoreChunkRef,
    /// Relevance score: higher = more relevant.
    pub score: f32,
}

/// Summary of an indexing run.
#[derive(Debug, Default)]
pub struct IndexStats {
    pub files_indexed: usize,
    pub files_skipped: usize,
    pub total_chunks: usize,
    pub errors: usize,
    pub elapsed_ms: u64,
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

fn detect_language(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_str()?;
    Some(match ext {
        "rs"  => "rust",
        "py"  => "python",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" => "javascript",
        "go"  => "go",
        "c" | "h"   => "c",
        "cpp" | "cc" | "cxx" | "hpp" => "cpp",
        "java" => "java",
        "rb"  => "ruby",
        "cs"  => "csharp",
        "kt"  => "kotlin",
        "swift" => "swift",
        "sh" | "bash" => "shell",
        "md" | "mdx" => "markdown",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "json" => "json",
        "sql"  => "sql",
        _      => return None,
    }.to_string())
}