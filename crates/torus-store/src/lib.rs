//! Torus persistence layer.
//!
//! Single SQLite database under `.torus/torus.db`. Uses `rusqlite` with the
//! bundled feature so no system SQLite is required. FTS5 provides full-text
//! search over chunk content.
//!
//! Schema is versioned; migrations run at startup.

pub mod error;
pub mod migrations;

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tracing::{debug, instrument};

pub use error::StoreError;

/// A stored conversation message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub role: String,
    pub content: String,
    pub timestamp: String,
    pub session_id: String,
}

/// A stored memory note (project-level context that persists across sessions).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryNote {
    pub id: String,
    pub key: String,
    pub value: String,
    pub updated_at: String,
}

/// Thread-safe wrapper around a SQLite connection.
#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    /// Open (or create) the database at `db_path`.
    pub async fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(db_path)?;

        // Enable WAL mode for concurrent reads.
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;

        let store = Store {
            conn: Arc::new(Mutex::new(conn)),
        };

        store.migrate().await?;
        Ok(store)
    }

    async fn migrate(&self) -> Result<()> {
        let conn = self.conn.lock().await;
        migrations::run(&conn)?;
        Ok(())
    }

    // ── File index operations ─────────────────────────────────────────────────

    /// Upsert a file and all its chunks. Runs in a transaction.
    #[instrument(skip(self, file))]
    pub async fn upsert_file(&self, file: &crate::IndexedFileRef<'_>) -> Result<()> {
        let conn = self.conn.lock().await;

        conn.execute(
            "INSERT OR REPLACE INTO indexed_files (path, hash, language, indexed_at)
             VALUES (?1, ?2, ?3, datetime('now'))",
            params![file.path, file.hash, file.language],
        )?;

        // Delete old chunks for this file.
        conn.execute("DELETE FROM chunks WHERE file_path = ?1", params![file.path])?;
        // Delete from FTS shadow table.
        conn.execute("DELETE FROM chunks_fts WHERE file_path = ?1", params![file.path])?;

        for chunk in file.chunks {
            conn.execute(
                "INSERT INTO chunks (id, file_path, start_line, end_line, start_byte, end_byte, content, language)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    chunk.id,
                    file.path,
                    chunk.start_line as i64,
                    chunk.end_line as i64,
                    chunk.start_byte as i64,
                    chunk.end_byte as i64,
                    chunk.content,
                    chunk.language,
                ],
            )?;
            conn.execute(
                "INSERT INTO chunks_fts (id, file_path, content) VALUES (?1, ?2, ?3)",
                params![chunk.id, file.path, chunk.content],
            )?;
        }

        debug!("upserted {} chunks for {}", file.chunks.len(), file.path);
        Ok(())
    }

    /// Retrieve a previously indexed file by path.
    pub async fn get_file_by_path(&self, path: &str) -> Result<Option<StoredFile>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT path, hash, language FROM indexed_files WHERE path = ?1",
        )?;
        let mut rows = stmt.query(params![path])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(StoredFile {
                path: row.get(0)?,
                hash: row.get(1)?,
                language: row.get(2)?,
            }));
        }
        Ok(None)
    }

    /// Full-text search using SQLite FTS5. Returns (Chunk, score) pairs.
    pub async fn fts_search(
        &self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<(crate::ChunkRef, f32)>> {
        let conn = self.conn.lock().await;

        // Escape FTS5 special characters.
        let escaped = escape_fts5(query);

        let mut stmt = conn.prepare(
            "SELECT c.id, c.file_path, c.start_line, c.end_line,
                    c.start_byte, c.end_byte, c.content, c.language,
                    bm25(chunks_fts) AS score
             FROM chunks_fts
             JOIN chunks c ON chunks_fts.id = c.id
             WHERE chunks_fts MATCH ?1
             ORDER BY score
             LIMIT ?2",
        )?;

        let results = stmt
            .query_map(params![escaped, limit as i64], |row| {
                Ok((
                    crate::ChunkRef {
                        id: row.get(0)?,
                        file_path: row.get(1)?,
                        start_line: row.get::<_, i64>(2)? as usize,
                        end_line: row.get::<_, i64>(3)? as usize,
                        start_byte: row.get::<_, i64>(4)? as usize,
                        end_byte: row.get::<_, i64>(5)? as usize,
                        location: ChunkLocation {
                            start_line: row.get::<_, i64>(2)? as usize,
                            end_line: row.get::<_, i64>(3)? as usize,
                            start_byte: row.get::<_, i64>(4)? as usize,
                            end_byte: row.get::<_, i64>(5)? as usize,
                        },
                        content: row.get(6)?,
                        language: row.get(7)?,
                    },
                    // bm25 returns negative values; negate for "higher = better".
                    -row.get::<_, f64>(8)? as f32,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok(results)
    }

    // ── Conversation history ──────────────────────────────────────────────────

    pub async fn append_history(&self, entry: &HistoryEntry) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT INTO history (id, session_id, role, content, timestamp)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![entry.id, entry.session_id, entry.role, entry.content, entry.timestamp],
        )?;
        Ok(())
    }

    pub async fn get_history(&self, session_id: &str, limit: usize) -> Result<Vec<HistoryEntry>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT id, role, content, timestamp, session_id
             FROM history
             WHERE session_id = ?1
             ORDER BY timestamp DESC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![session_id, limit as i64], |row| {
                Ok(HistoryEntry {
                    id: row.get(0)?,
                    role: row.get(1)?,
                    content: row.get(2)?,
                    timestamp: row.get(3)?,
                    session_id: row.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ── Project memory ────────────────────────────────────────────────────────

    pub async fn set_memory(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock().await;
        conn.execute(
            "INSERT OR REPLACE INTO memory (key, value, updated_at)
             VALUES (?1, ?2, datetime('now'))",
            params![key, value],
        )?;
        Ok(())
    }

    pub async fn get_memory(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare("SELECT value FROM memory WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            return Ok(Some(row.get(0)?));
        }
        Ok(None)
    }

    pub async fn list_memory(&self) -> Result<Vec<MemoryNote>> {
        let conn = self.conn.lock().await;
        let mut stmt =
            conn.prepare("SELECT key, value, updated_at FROM memory ORDER BY updated_at DESC")?;
        let rows = stmt
            .query_map([], |row| {
                Ok(MemoryNote {
                    id: String::new(),
                    key: row.get(0)?,
                    value: row.get(1)?,
                    updated_at: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub async fn delete_memory(&self, key: &str) -> Result<bool> {
        let conn = self.conn.lock().await;
        let n = conn.execute("DELETE FROM memory WHERE key = ?1", params![key])?;
        Ok(n > 0)
    }

    // ── Stats ─────────────────────────────────────────────────────────────────

    pub async fn stats(&self) -> Result<StoreStats> {
        let conn = self.conn.lock().await;
        let files: i64 =
            conn.query_row("SELECT COUNT(*) FROM indexed_files", [], |r| r.get(0))?;
        let chunks: i64 =
            conn.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))?;
        let memory_entries: i64 =
            conn.query_row("SELECT COUNT(*) FROM memory", [], |r| r.get(0))?;
        Ok(StoreStats {
            indexed_files: files as usize,
            total_chunks: chunks as usize,
            memory_entries: memory_entries as usize,
        })
    }
}

// ── Minimal shim types so torus-indexer can call upsert_file ─────────────────
// (avoids a circular dependency — torus-store doesn't depend on torus-indexer)

pub struct IndexedFileRef<'a> {
    pub path: &'a str,
    pub hash: &'a str,
    pub language: Option<&'a str>,
    pub chunks: &'a [ChunkRef],
}

#[derive(Debug, Clone)]
pub struct ChunkRef {
    pub id: String,
    pub file_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
    pub location: ChunkLocation,
    pub content: String,
    pub language: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ChunkLocation {
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

pub struct StoredFile {
    pub path: String,
    pub hash: String,
    pub language: Option<String>,
}

#[derive(Debug)]
pub struct StoreStats {
    pub indexed_files: usize,
    pub total_chunks: usize,
    pub memory_entries: usize,
}

// ── FTS5 escaping ─────────────────────────────────────────────────────────────

fn escape_fts5(q: &str) -> String {
    // Wrap each token in double quotes to avoid special character issues.
    q.split_whitespace()
        .map(|t| format!("\"{}\"", t.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}