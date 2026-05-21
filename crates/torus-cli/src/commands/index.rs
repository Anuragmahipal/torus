//! `torus index <path>` — index a project directory.

use std::path::PathBuf;

use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use tokio_stream::StreamExt;
use tracing::info;

use torus_core::{Event, Session};
use torus_indexer::Indexer;
use torus_store::Store;

use super::IndexArgs;

pub async fn run(session: Session, args: IndexArgs) -> Result<()> {
    let root = PathBuf::from(&args.path).canonicalize()?;
    let config = session.config();

    println!(
        "{} Indexing {} …",
        console::style("◈").cyan().bold(),
        console::style(root.display()).white()
    );

    let store = Store::open(&session.data_dir().join("torus.db")).await?;
    let bus = session.event_bus().clone();

    // Subscribe to events for the progress bar.
    let mut rx = bus.subscribe();

    let bar = ProgressBar::new_spinner();
    bar.set_style(
        ProgressStyle::with_template("{spinner:.cyan} {msg}")
            .unwrap()
            .tick_chars("⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏"),
    );
    bar.enable_steady_tick(std::time::Duration::from_millis(80));

    // Drive the indexer in a separate task so we can render progress.
    let indexer = Indexer::new(config.indexer.clone(), store, bus.clone());
    let root_clone = root.clone();

    let index_task = tokio::spawn(async move {
        indexer.index(&root_clone).await
    });

    // Render progress from events.
    let progress_task = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Some(Event::FileIndexed { path, chunks }) => {
                    bar.set_message(format!(
                        "{} ({} chunks)",
                        console::style(&path).dim(),
                        chunks
                    ));
                }
                Some(Event::IndexComplete { total_chunks, elapsed_ms, .. }) => {
                    bar.finish_and_clear();
                    println!(
                        "{} Indexed {} chunks in {:.1}s",
                        console::style("✓").green().bold(),
                        console::style(total_chunks).cyan().bold(),
                        elapsed_ms as f64 / 1000.0,
                    );
                    break;
                }
                Some(Event::ErrorOccurred { message, .. }) => {
                    bar.println(format!("{} {message}", console::style("⚠").yellow()));
                }
                None => break,
                _ => {}
            }
        }
    });

    let (stats_result, _) = tokio::join!(index_task, progress_task);
    let stats = stats_result??;

    if stats.errors > 0 {
        println!(
            "{} {} files failed to index",
            console::style("⚠").yellow(),
            stats.errors
        );
    }
    if args.verbose {
        println!(
            "  {} files indexed  {} skipped  {} errors",
            stats.files_indexed, stats.files_skipped, stats.errors
        );
    }

    Ok(())
}