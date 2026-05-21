//! `torus explain <file>[:<start>-<end>]` — explain a file or code range.

use std::path::PathBuf;

use anyhow::{bail, Result};
use console::style;
use tokio_stream::StreamExt;

use torus_ai::{CompletionRequest, Message, StreamEvent, provider::ProviderFactory};
use torus_core::Session;

use super::ExplainArgs;

pub async fn run(session: Session, args: ExplainArgs) -> Result<()> {
    let config = session.config();

    // Parse target: path or path:start-end
    let (file_path, line_range) = parse_target(&args.target)?;

    if !file_path.exists() {
        bail!("file not found: {}", file_path.display());
    }

    let content = tokio::fs::read_to_string(&file_path).await?;
    let lines: Vec<&str> = content.lines().collect();

    let (code_snippet, range_label) = if let Some((start, end)) = line_range {
        let start = start.saturating_sub(1);
        let end = end.min(lines.len());
        let snippet = lines[start..end].join("\n");
        (snippet, format!("{}:{}-{}", file_path.display(), start + 1, end))
    } else {
        (content.clone(), file_path.display().to_string())
    };

    // Detect language from extension.
    let lang = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("text");

    println!(
        "{} Explaining {}\n",
        style("◈").cyan().bold(),
        style(&range_label).white()
    );

    let question = args
        .question
        .as_deref()
        .unwrap_or("Explain what this code does, including its purpose, key logic, and any notable patterns or concerns.");

    let prompt = format!(
        "File: {range_label}\n\n```{lang}\n{code_snippet}\n```\n\n{question}"
    );

    let messages = vec![
        Message::system(
            "You are Torus, a senior software engineer reviewing code. \
             Be precise, technical, and helpful. Use Markdown."
        ),
        Message::user(prompt),
    ];

    let req = CompletionRequest {
        messages,
        model: config.ai.model.clone(),
        max_tokens: Some(config.ai.max_tokens),
        temperature: Some(0.3),
        context: None,
    };

    let provider = ProviderFactory::build(&config.ai)
        .map_err(|e| anyhow::anyhow!("AI provider: {e}"))?;

    let mut stream = provider
        .stream(req)
        .await
        .map_err(|e| anyhow::anyhow!("stream: {e}"))?;

    while let Some(event) = stream.next().await {
        if let Ok(StreamEvent::Token { text }) = event {
            print!("{text}");
            use std::io::Write;
            std::io::stdout().flush().ok();
        }
    }
    println!();

    Ok(())
}

/// Parse `path:start-end` or just `path`.
fn parse_target(target: &str) -> Result<(PathBuf, Option<(usize, usize)>)> {
    // Look for the last colon followed by digits-digits.
    let re = regex::Regex::new(r"^(.+):(\d+)-(\d+)$").unwrap();
    if let Some(caps) = re.captures(target) {
        let path = PathBuf::from(&caps[1]);
        let start: usize = caps[2].parse()?;
        let end: usize = caps[3].parse()?;
        return Ok((path, Some((start, end))));
    }
    Ok((PathBuf::from(target), None))
}