//! `torus ask <question>` — RAG-powered question answering over the codebase.
//!
//! Pipeline:
//!   1. Search the index for relevant chunks.
//!   2. Build a grounded system prompt with the retrieved context.
//!   3. Stream the model's response token-by-token.

use anyhow::Result;
use console::style;
use tokio_stream::StreamExt;

use torus_ai::{AiProvider, CompletionRequest, Message, Role, StreamEvent, provider::ProviderFactory};
use torus_core::Session;
use torus_indexer::Indexer;
use torus_store::Store;

use super::AskArgs;

const SYSTEM_PROMPT: &str = r#"You are Torus, an expert AI assistant embedded in a developer's terminal.
You have access to their codebase via the context provided.

Rules:
- Be concise and precise. Developers value signal over noise.
- Reference specific file paths and line numbers when relevant.
- If you're unsure, say so clearly rather than guessing.
- Use Markdown for code blocks with the correct language tag.
- Do not repeat the question back to the user."#;

pub async fn run(session: Session, args: AskArgs) -> Result<()> {
    let config = session.config();

    // Build context from indexed codebase.
    let context = if args.no_context {
        None
    } else {
        let store = Store::open(&session.data_dir().join("torus.db")).await?;
        let bus = session.event_bus().clone();
        let indexer = Indexer::new(config.indexer.clone(), store, bus);

        let results = indexer.search(&args.question, args.context_chunks).await?;
        if results.is_empty() {
            None
        } else {
            let ctx = results
                .iter()
                .map(|r| {
                    let loc = format!(
                        "{}:{}-{}",
                        r.chunk.file_path, r.chunk.location.start_line, r.chunk.location.end_line
                    );
                    let lang = r.chunk.language.as_deref().unwrap_or("text");
                    format!("// {loc}\n```{lang}\n{}\n```", r.chunk.content)
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            Some(ctx)
        }
    };

    // Build the request.
    let mut messages = vec![Message::system(SYSTEM_PROMPT)];

    // Include project memory if any notes exist.
    let store = Store::open(&session.data_dir().join("torus.db")).await?;
    let memory = store.list_memory().await?;
    if !memory.is_empty() {
        let notes = memory
            .iter()
            .map(|n| format!("- **{}**: {}", n.key, n.value))
            .collect::<Vec<_>>()
            .join("\n");
        messages.push(Message::system(format!("Project memory:\n{notes}")));
    }

    messages.push(Message::user(&args.question));

    let mut req = CompletionRequest {
        messages,
        model: config.ai.model.clone(),
        max_tokens: Some(config.ai.max_tokens),
        temperature: None,
        context,
    };

    let provider = ProviderFactory::build(&config.ai)
        .map_err(|e| anyhow::anyhow!("AI provider init: {e}"))?;

    println!();

    let mut stream = provider
        .stream(req)
        .await
        .map_err(|e| anyhow::anyhow!("stream error: {e}"))?;

    // Print tokens as they arrive.
    let mut total_output_tokens = 0u32;
    while let Some(event) = stream.next().await {
        match event.map_err(|e| anyhow::anyhow!("stream event: {e}"))? {
            StreamEvent::Token { text } => {
                print!("{text}");
                use std::io::Write;
                std::io::stdout().flush().ok();
            }
            StreamEvent::Done { output_tokens, .. } => {
                total_output_tokens = output_tokens;
            }
            StreamEvent::Warning { message } => {
                eprintln!("\n{} {message}", style("⚠").yellow());
            }
        }
    }

    println!("\n");

    if total_output_tokens > 0 {
        eprintln!("{}", style(format!("  {total_output_tokens} tokens")).dim());
    }

    Ok(())
}