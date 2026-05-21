//! Clap-derived CLI structure for Torus.

pub mod ask;
pub mod config;
pub mod explain;
pub mod git;
pub mod index;
pub mod init;
pub mod memory;
pub mod search;
pub mod status;

use clap::{Args, Parser, Subcommand};

/// Torus — terminal AI developer assistant.
///
/// Examples:
///   torus init
///   torus index .
///   torus search "authentication middleware"
///   torus explain src/auth/jwt.rs
///   torus ask "how does the retry logic work?"
///   torus memory set "stack" "Rust + Axum + PostgreSQL"
///   torus git summary
#[derive(Parser, Debug)]
#[command(
    name = "torus",
    version,
    author,
    about = "Terminal AI developer assistant",
    long_about = None,
    propagate_version = true,
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// Log level filter (e.g. debug, torus=trace,warn).
    #[arg(long, global = true, env = "TORUS_LOG", default_value = "warn")]
    pub log_level: String,

    /// Output format: text (default) | json
    #[arg(long, global = true, default_value = "text")]
    pub output: String,

    /// Disable colour output.
    #[arg(long, global = true)]
    pub no_color: bool,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Initialise Torus in the current project.
    Init(InitArgs),

    /// Index the codebase for semantic search.
    Index(IndexArgs),

    /// Search the codebase semantically.
    Search(SearchArgs),

    /// Explain a file, function, or code snippet.
    Explain(ExplainArgs),

    /// Ask a free-form question about the codebase.
    Ask(AskArgs),

    /// Manage project memory (persistent notes).
    Memory(MemoryArgs),

    /// Git-aware operations (diff summary, commit message generation).
    Git(GitArgs),

    /// Show project index status and configuration.
    Status,

    /// Show or edit Torus configuration.
    Config(ConfigArgs),
}

// ── Per-command arg structs ───────────────────────────────────────────────────

#[derive(Args, Debug)]
pub struct InitArgs {
    /// Provider to configure (anthropic | openai | ollama).
    #[arg(long, default_value = "anthropic")]
    pub provider: String,
}

#[derive(Args, Debug)]
pub struct IndexArgs {
    /// Directory to index (default: current directory).
    #[arg(default_value = ".")]
    pub path: String,

    /// Force re-index of all files (ignore cache).
    #[arg(long, short = 'f')]
    pub force: bool,

    /// Show per-file progress.
    #[arg(long, short = 'v')]
    pub verbose: bool,
}

#[derive(Args, Debug)]
pub struct SearchArgs {
    /// Natural language query.
    pub query: String,

    /// Maximum number of results.
    #[arg(long, short = 'n', default_value = "10")]
    pub limit: usize,

    /// Filter results to files matching this glob pattern.
    #[arg(long)]
    pub filter: Option<String>,

    /// Show full chunk content (not just file:line).
    #[arg(long, short = 'l')]
    pub long: bool,
}

#[derive(Args, Debug)]
pub struct ExplainArgs {
    /// File or path to explain (e.g. src/main.rs or src/main.rs:42-80).
    pub target: String,

    /// Additional context or question to ask about the target.
    #[arg(long, short = 'q')]
    pub question: Option<String>,

    /// Include the git blame context.
    #[arg(long)]
    pub with_blame: bool,
}

#[derive(Args, Debug)]
pub struct AskArgs {
    /// Free-form question about the codebase.
    pub question: String,

    /// Number of search results to include as context.
    #[arg(long, default_value = "5")]
    pub context_chunks: usize,

    /// Don't include index context — raw model question.
    #[arg(long)]
    pub no_context: bool,
}

#[derive(Args, Debug)]
pub struct MemoryArgs {
    #[command(subcommand)]
    pub action: MemoryAction,
}

#[derive(Subcommand, Debug)]
pub enum MemoryAction {
    /// Set a memory note.
    Set {
        key: String,
        value: String,
    },
    /// Get a memory note by key.
    Get { key: String },
    /// List all memory notes.
    List,
    /// Delete a memory note.
    Delete { key: String },
}

#[derive(Args, Debug)]
pub struct GitArgs {
    #[command(subcommand)]
    pub action: GitAction,
}

#[derive(Subcommand, Debug)]
pub enum GitAction {
    /// Summarise changes since the last commit or a specific ref.
    Summary {
        #[arg(default_value = "HEAD")]
        base_ref: String,
    },
    /// Generate a conventional commit message for staged changes.
    Commit,
    /// Explain a specific commit.
    Explain { commit: String },
}

#[derive(Args, Debug)]
pub struct ConfigArgs {
    #[command(subcommand)]
    pub action: ConfigAction,
}

#[derive(Subcommand, Debug)]
pub enum ConfigAction {
    /// Print the resolved configuration.
    Show,
    /// Print the path to the global config file.
    Path,
}