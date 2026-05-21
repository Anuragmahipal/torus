# Torus

Torus is a terminal-native AI developer assistant for codebases. It can index a project, search it semantically, explain files and ranges, answer questions with retrieved context, and manage lightweight project memory.

## What You Get

- `torus init` to initialize a project
- `torus index .` to scan and index code
- `torus search "..."` to find relevant chunks
- `torus explain <file>[:start-end]` to explain code
- `torus ask "..."` to ask a grounded question about the codebase
- `torus memory`, `torus git`, `torus status`, and `torus config` for supporting workflows

## Requirements

- Rust toolchain with `cargo` and `rustup`
- MSYS2 with the Mingw64 toolchain on Windows
- A terminal in the repository root

If you need full setup steps, see [RUNNING.md](RUNNING.md).

## Quick Start

From the repository root:

```powershell
cargo build
cargo run -p torus-cli --bin torus -- --help
```

The binary name is `torus`, but the workspace package is `torus-cli`.

## Common Commands

```powershell
cargo run -p torus-cli --bin torus -- init
cargo run -p torus-cli --bin torus -- index .
cargo run -p torus-cli --bin torus -- search "authentication middleware"
cargo run -p torus-cli --bin torus -- explain src/main.rs
cargo run -p torus-cli --bin torus -- explain src/main.rs:10-40
cargo run -p torus-cli --bin torus -- ask "how does the retry logic work?"
cargo run -p torus-cli --bin torus -- status
cargo run -p torus-cli --bin torus -- config show
```

## Project Layout

- `crates/torus-cli` - command line interface and subcommands
- `crates/torus-core` - session, events, and shared error types
- `crates/torus-ai` - provider abstraction and provider implementations
- `crates/torus-indexer` - file walking, chunking, and search
- `crates/torus-store` - SQLite-backed persistence layer
- `crates/torus-config` - configuration loading and defaults
- `crates/torus-git` - git helpers
- `crates/torus-output` - output formatting helpers
- `crates/torus-plugin` - plugin traits and registry
- `plugins/example-plugin` - sample plugin crate

## Where Torus Writes Data

Torus stores runtime data in the project-local `.torus` directory. That is where the SQLite database and project state live.

## Troubleshooting

- If `cargo` is not found, install Rust with `rustup` and reopen your terminal.
- If Windows build tools fail, make sure MSYS2 and the Mingw64 toolchain are installed.
- If `torus-cli` cannot run, verify you are in the repository root and use `cargo run -p torus-cli --bin torus -- <command>`.

## Notes

- `cargo build` should succeed from the workspace root.
- The `torus` binary is built from the `torus-cli` package.
