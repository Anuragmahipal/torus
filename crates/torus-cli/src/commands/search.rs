//! `torus search <query>` — semantic search over the indexed codebase.

use anyhow::Result;
use console::style;

use torus_indexer::Indexer;
use torus_store::Store;
use torus_core::Session;

use super::SearchArgs;

pub async fn run(session: Session, args: SearchArgs) -> Result<()> {
    let store = Store::open(&session.data_dir().join("torus.db")).await?;
    let bus = session.event_bus().clone();
    let indexer = Indexer::new(session.config().indexer.clone(), store, bus);

    let results = indexer.search(&args.query, args.limit).await?;

    if results.is_empty() {
        println!(
            "{} No results found for {}",
            style("◈").cyan(),
            style(format!("\"{}\"", args.query)).italic()
        );
        println!(
            "  Tip: run {} to index the project first.",
            style("torus index .").yellow()
        );
        return Ok(());
    }

    println!(
        "{} {} results for {}\n",
        style("◈").cyan().bold(),
        results.len(),
        style(format!("\"{}\"", args.query)).italic()
    );

    for (i, result) in results.iter().enumerate() {
        let chunk = &result.chunk;
        let score = result.score;

        // Header line
        println!(
            "{}  {}:{}",
            style(format!("{:>2}.", i + 1)).dim(),
            style(&chunk.file_path).cyan(),
            style(format!("{}-{}", chunk.location.start_line, chunk.location.end_line)).dim(),
        );

        if let Some(lang) = &chunk.language {
            print!("    {} ", style(format!("[{lang}]")).dim());
        }
        println!("  score {:.2}", score);

        if args.long {
            // Print the full chunk with a left border.
            for line in chunk.content.lines().take(20) {
                println!("    {}", style(line).dim());
            }
            let total = chunk.content.lines().count();
            if total > 20 {
                println!("    {} ({} more lines)", style("…").dim(), total - 20);
            }
        } else {
            // Print first 3 lines as preview.
            let preview: Vec<&str> = chunk.content.lines().take(3).collect();
            for line in &preview {
                println!("    {}", style(line).dim());
            }
            if chunk.content.lines().count() > 3 {
                println!("    {}", style("…").dim());
            }
        }
        println!();
    }

    Ok(())
}