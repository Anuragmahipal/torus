use anyhow::Result;
use torus_core::Session;
use torus_store::Store;

pub async fn run(session: Session) -> Result<()> {
    let store = Store::open(&session.data_dir().join("torus.db")).await?;
    let stats = store.stats().await?;

    println!("project root: {}", session.project_root().display());
    println!("data dir: {}", session.data_dir().display());
    println!("indexed files: {}", stats.indexed_files);
    println!("total chunks: {}", stats.total_chunks);
    println!("memory entries: {}", stats.memory_entries);

    Ok(())
}
