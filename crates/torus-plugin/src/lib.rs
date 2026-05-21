use thiserror::Error;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("plugin error: {0}")]
    Message(String),
}

pub trait TorusPlugin {
    fn name(&self) -> &str;
    fn version(&self) -> &str;
    fn run(&self, input: &str) -> Result<String, PluginError>;
}

#[derive(Default)]
pub struct PluginRegistry {
    plugins: Vec<Box<dyn TorusPlugin + Send + Sync>>,
}

impl PluginRegistry {
    pub fn register(&mut self, plugin: Box<dyn TorusPlugin + Send + Sync>) {
        self.plugins.push(plugin);
    }

    pub fn names(&self) -> Vec<&str> {
        self.plugins.iter().map(|plugin| plugin.name()).collect()
    }
}
