use std::fs;
use std::path::PathBuf;

use anyhow::Result;
use torus_core::Session;

use super::InitArgs;

pub async fn run(session: Session, args: InitArgs) -> Result<()> {
    let project_root = session.project_root().clone();
    let torus_dir = project_root.join(".torus");
    fs::create_dir_all(&torus_dir)?;

    let config_path = torus_dir.join("config.toml");
    if !config_path.exists() {
        let content = format!(
            "[ai]\nprovider = \"{}\"\n\n[indexer]\n\n[store]\n\n[output]\n\n[telemetry]\n\n[plugins]\n",
            args.provider
        );
        fs::write(&config_path, content)?;
    }

    println!("initialised Torus in {}", project_root.display());
    Ok(())
}
