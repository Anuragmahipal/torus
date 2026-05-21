use anyhow::Result;
use torus_core::Session;
use torus_git::{explain_commit, generate_commit_message, summarize_changes};

use super::{GitAction, GitArgs};

pub async fn run(_session: Session, args: GitArgs) -> Result<()> {
    match args.action {
        GitAction::Summary { base_ref } => {
            println!("{}", summarize_changes(&base_ref)?);
        }
        GitAction::Commit => {
            println!("{}", generate_commit_message()?);
        }
        GitAction::Explain { commit } => {
            println!("{}", explain_commit(&commit)?);
        }
    }

    Ok(())
}
