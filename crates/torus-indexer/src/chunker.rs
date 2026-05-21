//! Text chunker for the Torus indexer.
//!
//! Splits source files into overlapping windows suitable for embedding.
//! Chunk boundaries are aligned to line breaks where possible to avoid
//! splitting mid-statement.

use std::path::Path;

use serde::{Deserialize, Serialize};

use torus_config::IndexerConfig;

/// A text chunk ready for embedding and storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chunk {
    /// Stable identifier: SHA-256 of `(file_path + start_byte)`.
    pub id: String,
    /// Source file path.
    pub file_path: String,
    /// Human-readable location for display.
    pub location: ChunkLocation,
    /// The text content of this chunk.
    pub content: String,
    /// Detected programming language (if any).
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkLocation {
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// Split `content` into overlapping chunks according to `config`.
pub fn chunk_text(
    content: &str,
    path: &Path,
    config: &IndexerConfig,
    language: &Option<String>,
) -> Vec<Chunk> {
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return vec![];
    }

    let chunk_size = config.chunk_size;
    let overlap = config.chunk_overlap;
    let file_path = path.display().to_string();

    // Build a byte-offset index per line.
    let mut line_offsets = Vec::with_capacity(lines.len());
    let mut offset = 0usize;
    for line in &lines {
        line_offsets.push(offset);
        offset += line.len() + 1; // +1 for '\n'
    }

    let mut chunks = Vec::new();
    let mut start_line = 0usize;

    while start_line < lines.len() {
        // Count approximate "tokens" (words) to determine end_line.
        let mut token_count = 0usize;
        let mut end_line = start_line;

        while end_line < lines.len() && token_count < chunk_size {
            let words = lines[end_line].split_whitespace().count();
            token_count += words.max(1); // at least 1 per non-empty line
            end_line += 1;
        }

        let actual_end = end_line.min(lines.len());
        let chunk_lines = &lines[start_line..actual_end];
        let text = chunk_lines.join("\n");

        if !text.trim().is_empty() {
            let start_byte = line_offsets[start_line];
            let end_byte = start_byte + text.len();

            // Chunk ID: stable across re-indexes if content hasn't changed.
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(file_path.as_bytes());
            h.update(&start_byte.to_le_bytes());
            let id = hex::encode(h.finalize())[..16].to_string();

            chunks.push(Chunk {
                id,
                file_path: file_path.clone(),
                location: ChunkLocation {
                    start_line: start_line + 1,
                    end_line: actual_end,
                    start_byte,
                    end_byte,
                },
                content: text,
                language: language.clone(),
            });
        }

        if actual_end >= lines.len() {
            break;
        }

        // Slide forward with overlap.
        let step = chunk_size.saturating_sub(overlap).max(1);
        let mut advanced = 0usize;
        let mut next_start = start_line;
        while next_start < actual_end && advanced < step {
            let words = lines[next_start].split_whitespace().count();
            advanced += words.max(1);
            next_start += 1;
        }
        start_line = next_start;
    }

    chunks
}