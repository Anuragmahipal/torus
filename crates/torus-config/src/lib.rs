//! Torus configuration system.
//!
//! Resolution order (last wins):
//!   1. Compiled-in defaults
//!   2. Global config  (`~/.config/torus/config.toml`)
//!   3. Project config (`.torus/config.toml` in the nearest ancestor)
//!   4. Environment variables (`TORUS_*`)
//!
//! All optional fields have sensible defaults so the tool works with zero config.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use tracing::debug;

static GLOBAL_CONFIG: OnceCell<Config> = OnceCell::new();

/// Top-level Torus configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub ai: AiConfig,
    pub indexer: IndexerConfig,
    pub store: StoreConfig,
    pub output: OutputConfig,
    pub telemetry: TelemetryConfig,
    pub plugins: PluginConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    /// Which provider to use: "anthropic" | "openai" | "ollama"
    pub provider: String,
    /// API key — can also be set via TORUS_AI_API_KEY or provider-specific env vars.
    pub api_key: Option<String>,
    /// Base URL override (useful for proxies or local ollama).
    pub base_url: Option<String>,
    /// Default model name; provider-specific defaults apply when None.
    pub model: Option<String>,
    /// Maximum tokens to request from the model.
    pub max_tokens: u32,
    /// System prompt injected before every conversation.
    pub system_prompt: Option<String>,
    /// Timeout for a single request in seconds.
    pub timeout_secs: u64,
    /// Number of automatic retries on transient errors.
    pub max_retries: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexerConfig {
    /// Number of parallel threads for indexing.
    pub parallelism: usize,
    /// Maximum file size to index in bytes (default 1 MiB).
    pub max_file_bytes: u64,
    /// Glob patterns for files to always exclude.
    pub exclude_patterns: Vec<String>,
    /// Chunk size in tokens for embedding.
    pub chunk_size: usize,
    /// Chunk overlap in tokens.
    pub chunk_overlap: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StoreConfig {
    /// Directory where Torus writes its data.
    /// Defaults to `.torus/` inside the project root.
    pub data_dir: Option<PathBuf>,
    /// Maximum number of stored conversation turns.
    pub max_history_turns: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OutputConfig {
    /// Enable syntax-highlighted output.
    pub highlight: bool,
    /// Enable Markdown rendering in terminal.
    pub render_markdown: bool,
    /// Colour theme for syntax highlighting.
    pub theme: String,
    /// Force TUI mode even for single commands.
    pub force_tui: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TelemetryConfig {
    /// Send anonymous usage metrics (default: false).
    pub analytics: bool,
    /// Log level filter string (e.g. "torus=debug,warn").
    pub log_level: String,
    /// Emit structured JSON logs instead of human-readable.
    pub json_logs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginConfig {
    /// Directories to scan for plugins in addition to the default.
    pub plugin_dirs: Vec<PathBuf>,
    /// Explicitly enabled plugin names.
    pub enabled: Vec<String>,
    /// Explicitly disabled plugin names (takes priority over enabled).
    pub disabled: Vec<String>,
}

// ── Defaults ─────────────────────────────────────────────────────────────────

impl Default for Config {
    fn default() -> Self {
        Self {
            ai: AiConfig::default(),
            indexer: IndexerConfig::default(),
            store: StoreConfig::default(),
            output: OutputConfig::default(),
            telemetry: TelemetryConfig::default(),
            plugins: PluginConfig::default(),
        }
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: "anthropic".into(),
            api_key: None,
            base_url: None,
            model: None,
            max_tokens: 4096,
            system_prompt: None,
            timeout_secs: 120,
            max_retries: 3,
        }
    }
}

impl Default for IndexerConfig {
    fn default() -> Self {
        Self {
            parallelism: num_cpus(),
            max_file_bytes: 1024 * 1024,
            exclude_patterns: vec![
                "target/**".into(),
                "node_modules/**".into(),
                ".git/**".into(),
                "dist/**".into(),
                "build/**".into(),
                "*.lock".into(),
            ],
            chunk_size: 512,
            chunk_overlap: 64,
        }
    }
}

impl Default for StoreConfig {
    fn default() -> Self {
        Self {
            data_dir: None,
            max_history_turns: 100,
        }
    }
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            highlight: true,
            render_markdown: true,
            theme: "Dracula".into(),
            force_tui: false,
        }
    }
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            analytics: false,
            log_level: "warn".into(),
            json_logs: false,
        }
    }
}

impl Default for PluginConfig {
    fn default() -> Self {
        Self {
            plugin_dirs: vec![],
            enabled: vec![],
            disabled: vec![],
        }
    }
}

// ── Config loading ────────────────────────────────────────────────────────────

impl Config {
    /// Load and resolve the full configuration. Results are cached globally.
    pub fn load() -> Result<&'static Config> {
        GLOBAL_CONFIG.get_or_try_init(Self::resolve)
    }

    /// Force a fresh resolution (useful in tests).
    pub fn resolve() -> Result<Config> {
        let mut config = Config::default();

        // Layer 2: global config
        if let Some(global_path) = global_config_path() {
            if global_path.exists() {
                debug!("loading global config from {}", global_path.display());
                merge_file(&mut config, &global_path)
                    .with_context(|| format!("reading global config {}", global_path.display()))?;
            }
        }

        // Layer 3: project config (walk up from cwd)
        if let Some(project_path) = find_project_config()? {
            debug!("loading project config from {}", project_path.display());
            merge_file(&mut config, &project_path)
                .with_context(|| format!("reading project config {}", project_path.display()))?;
        }

        // Layer 4: environment variables
        apply_env(&mut config);

        Ok(config)
    }

    /// Effective data directory for this session.
    pub fn data_dir(&self, project_root: &Path) -> PathBuf {
        self.store
            .data_dir
            .clone()
            .unwrap_or_else(|| project_root.join(".torus"))
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

fn merge_file(base: &mut Config, path: &Path) -> Result<()> {
    let raw = std::fs::read_to_string(path)?;
    let overlay: Config = toml::from_str(&raw)?;
    merge(base, overlay);
    Ok(())
}

/// Shallow merge: only overwrite fields that are non-default in `overlay`.
/// For a production tool, consider a deeper serde-merge library.
fn merge(base: &mut Config, overlay: Config) {
    // AI
    if overlay.ai.provider != "anthropic" {
        base.ai.provider = overlay.ai.provider;
    }
    if overlay.ai.api_key.is_some() {
        base.ai.api_key = overlay.ai.api_key;
    }
    if overlay.ai.base_url.is_some() {
        base.ai.base_url = overlay.ai.base_url;
    }
    if overlay.ai.model.is_some() {
        base.ai.model = overlay.ai.model;
    }
    if overlay.ai.max_tokens != 4096 {
        base.ai.max_tokens = overlay.ai.max_tokens;
    }
    if overlay.ai.system_prompt.is_some() {
        base.ai.system_prompt = overlay.ai.system_prompt;
    }
    // Indexer
    if !overlay.indexer.exclude_patterns.is_empty() {
        base.indexer.exclude_patterns = overlay.indexer.exclude_patterns;
    }
    if overlay.indexer.chunk_size != 512 {
        base.indexer.chunk_size = overlay.indexer.chunk_size;
    }
    // Store
    if overlay.store.data_dir.is_some() {
        base.store.data_dir = overlay.store.data_dir;
    }
    // Output
    base.output.highlight = overlay.output.highlight;
    base.output.render_markdown = overlay.output.render_markdown;
    if overlay.output.theme != "Dracula" {
        base.output.theme = overlay.output.theme;
    }
    // Telemetry
    if overlay.telemetry.log_level != "warn" {
        base.telemetry.log_level = overlay.telemetry.log_level;
    }
    base.telemetry.json_logs = overlay.telemetry.json_logs;
    // Plugins
    if !overlay.plugins.enabled.is_empty() {
        base.plugins.enabled = overlay.plugins.enabled;
    }
    if !overlay.plugins.disabled.is_empty() {
        base.plugins.disabled = overlay.plugins.disabled;
    }
}

fn apply_env(config: &mut Config) {
    // Generic override key
    if let Ok(key) = std::env::var("TORUS_AI_API_KEY") {
        config.ai.api_key = Some(key);
    }
    // Provider-specific convenience aliases
    if config.ai.api_key.is_none() {
        match config.ai.provider.as_str() {
            "anthropic" => {
                if let Ok(k) = std::env::var("ANTHROPIC_API_KEY") {
                    config.ai.api_key = Some(k);
                }
            }
            "openai" => {
                if let Ok(k) = std::env::var("OPENAI_API_KEY") {
                    config.ai.api_key = Some(k);
                }
            }
            _ => {}
        }
    }
    if let Ok(model) = std::env::var("TORUS_AI_MODEL") {
        config.ai.model = Some(model);
    }
    if let Ok(provider) = std::env::var("TORUS_AI_PROVIDER") {
        config.ai.provider = provider;
    }
    if let Ok(level) = std::env::var("TORUS_LOG") {
        config.telemetry.log_level = level;
    }
    if std::env::var("TORUS_JSON_LOGS").map(|v| v == "1").unwrap_or(false) {
        config.telemetry.json_logs = true;
    }
}

fn global_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("torus").join("config.toml"))
}

fn find_project_config() -> Result<Option<PathBuf>> {
    let cwd = std::env::current_dir()?;
    let mut dir = cwd.as_path();
    loop {
        let candidate = dir.join(".torus").join("config.toml");
        if candidate.exists() {
            return Ok(Some(candidate));
        }
        match dir.parent() {
            Some(parent) => dir = parent,
            None => return Ok(None),
        }
    }
}

fn num_cpus() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

// ── Project root discovery ────────────────────────────────────────────────────

/// Walk up from `cwd` looking for `.torus/`, `.git/`, or common project markers.
pub fn find_project_root(cwd: &Path) -> Option<PathBuf> {
    let mut dir = cwd;
    loop {
        if dir.join(".torus").exists()
            || dir.join(".git").exists()
            || dir.join("Cargo.toml").exists()
            || dir.join("package.json").exists()
            || dir.join("pyproject.toml").exists()
            || dir.join("go.mod").exists()
        {
            return Some(dir.to_path_buf());
        }
        dir = dir.parent()?;
    }
}