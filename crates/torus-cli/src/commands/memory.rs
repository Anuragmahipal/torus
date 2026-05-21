use anyhow::Result;
use torus_core::Session;
use torus_store::Store;

use super::{MemoryAction, MemoryArgs};

pub async fn run(session: Session, args: MemoryArgs) -> Result<()> {
    let store = Store::open(&session.data_dir().join("torus.db")).await?;

    match args.action {
        MemoryAction::Set { key, value } => {
            store.set_memory(&key, &value).await?;
            println!("stored memory note {key}");
        }
        MemoryAction::Get { key } => {
            match store.get_memory(&key).await? {
                Some(value) => println!("{key}: {value}"),
                None => println!("no memory note for {key}"),
            }
        }
        MemoryAction::List => {
            let notes = store.list_memory().await?;
            for note in notes {
                println!("{} = {}", note.key, note.value);
            }
        }
        MemoryAction::Delete { key } => {
            if store.delete_memory(&key).await? {
                println!("deleted memory note {key}");
            } else {
                println!("no memory note found for {key}");
            }
        }
    }

    Ok(())
}
