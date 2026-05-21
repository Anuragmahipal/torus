//! Canonical error types for the Torus system.
//!
//! Each variant carries enough context for the CLI to produce a useful,
//! actionable error message without leaking internal details.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum TorusError {
    // ── Configuration ─────────────────────────────────────────────────────────
    #[error("configuration error: {0}")]
    Config(String),

    #[error("no API key configured for provider '{provider}'. Set TORUS_AI_API_KEY or configure it in ~/.config/torus/config.toml")]
    MissingApiKey { provider: String },

    // ── Project ───────────────────────────────────────────────────────────────
    #[error("could not locate a Torus project root from '{cwd}'. Run `torus init` to initialize one.")]
    NoProjectRoot { cwd: String },

    #[error("project index not found. Run `torus index .` first.")]
    IndexNotFound,

    // ── AI Provider ───────────────────────────────────────────────────────────
    #[error("AI provider error: {message}")]
    Provider { message: String },

    #[error("AI request timed out after {secs}s")]
    ProviderTimeout { secs: u64 },

    #[error("AI provider rate limited. Retry after {retry_after_secs:?}s")]
    RateLimited { retry_after_secs: Option<u64> },

    #[error("model '{model}' is not available for provider '{provider}'")]
    ModelNotFound { provider: String, model: String },

    // ── Indexer ───────────────────────────────────────────────────────────────
    #[error("indexing failed for path '{path}': {reason}")]
    IndexingFailed { path: String, reason: String },

    #[error("unsupported file type: {extension}")]
    UnsupportedFileType { extension: String },

    // ── Storage ───────────────────────────────────────────────────────────────
    #[error("storage error: {0}")]
    Storage(String),

    #[error("database migration failed: {0}")]
    Migration(String),

    // ── Plugin ────────────────────────────────────────────────────────────────
    #[error("plugin '{name}' failed: {reason}")]
    Plugin { name: String, reason: String },

    #[error("plugin '{name}' is not compatible with this version of Torus (requires API v{required}, got v{got})")]
    PluginApiMismatch {
        name: String,
        required: u32,
        got: u32,
    },

    // ── Git ───────────────────────────────────────────────────────────────────
    #[error("git error: {0}")]
    Git(String),

    #[error("not inside a git repository")]
    NotAGitRepo,

    // ── I/O ───────────────────────────────────────────────────────────────────
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    // ── Internal ─────────────────────────────────────────────────────────────
    #[error("internal error: {0}")]
    Internal(String),
}

impl TorusError {
    /// Map this error to a short exit-code category for shell scripts.
    pub fn exit_code(&self) -> i32 {
        match self {
            TorusError::MissingApiKey { .. } | TorusError::Config(_) => 2,
            TorusError::NoProjectRoot { .. } | TorusError::IndexNotFound => 3,
            TorusError::RateLimited { .. } | TorusError::ProviderTimeout { .. } => 4,
            TorusError::Plugin { .. } | TorusError::PluginApiMismatch { .. } => 5,
            _ => 1,
        }
    }

    /// Whether the error is transient and safe to retry.
    pub fn is_transient(&self) -> bool {
        matches!(
            self,
            TorusError::RateLimited { .. } | TorusError::ProviderTimeout { .. }
        )
    }
}

/// Convenience alias for results across the Torus codebase.
pub type TorusResult<T> = Result<T, TorusError>;