use anyhow::Result;
use dirs::config_dir;
use torus_config::Config;
use torus_core::Session;

use super::{ConfigAction, ConfigArgs};

pub async fn run(_session: Session, args: ConfigArgs) -> Result<()> {
    match args.action {
        ConfigAction::Show => {
            let config = Config::resolve()?;
            println!("{:#?}", config);
        }
        ConfigAction::Path => {
            let path = config_dir()
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")))
                .join("torus")
                .join("config.toml");
            println!("{}", path.display());
        }
    }

    Ok(())
}
