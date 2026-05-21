//! Torus CLI entrypoint.
//!
//! Responsibilities:
//! 1. Parse arguments (via clap).
//! 2. Initialise telemetry (tracing subscriber).
//! 3. Build a [`Session`] and dispatch to the appropriate command handler.
//! 4. Format errors for the terminal and exit with the right code.

mod commands;
mod error_display;
mod telemetry;

use std::process;

use anyhow::Result;
use clap::Parser;

use torus_config::Config;
use torus_core::Session;

use commands::{Cli, Command};

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    // Bootstrap telemetry as early as possible so startup errors are captured.
    if let Err(e) = telemetry::init(&cli.log_level) {
        eprintln!("warning: failed to init logging: {e}");
    }

    match run(cli).await {
        Ok(()) => {}
        Err(e) => {
            error_display::print_error(&e);
            // Try to extract a structured exit code if available.
            let code = e
                .downcast_ref::<torus_core::TorusError>()
                .map(|e| e.exit_code())
                .unwrap_or(1);
            process::exit(code);
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    let cwd = std::env::current_dir()?;
    let session = Session::new(cwd)?;

    match cli.command {
        Command::Init(args)    => commands::init::run(session, args).await,
        Command::Index(args)   => commands::index::run(session, args).await,
        Command::Search(args)  => commands::search::run(session, args).await,
        Command::Explain(args) => commands::explain::run(session, args).await,
        Command::Ask(args)     => commands::ask::run(session, args).await,
        Command::Memory(args)  => commands::memory::run(session, args).await,
        Command::Git(args)     => commands::git::run(session, args).await,
        Command::Status        => commands::status::run(session).await,
        Command::Config(args)  => commands::config::run(session, args).await,
    }
}