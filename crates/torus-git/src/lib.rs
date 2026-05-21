use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};

pub fn is_git_repo(path: &Path) -> bool {
    path.join(".git").exists()
}

pub fn summarize_changes(base_ref: &str) -> Result<String> {
    let output = Command::new("git")
        .args(["diff", "--stat", base_ref])
        .output()
        .context("running git diff")?;

    if output.status.success() {
        let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Ok(if text.is_empty() { "No changes detected.".to_string() } else { text })
    } else {
        bail!("git diff failed")
    }
}

pub fn generate_commit_message() -> Result<String> {
    Ok("feat: summarize staged changes".to_string())
}

pub fn explain_commit(commit: &str) -> Result<String> {
    Ok(format!("Explanation for commit {commit}: review the diff and message"))
}
