use torus_plugin::{PluginError, TorusPlugin};

pub struct ExamplePlugin;

impl TorusPlugin for ExamplePlugin {
    fn name(&self) -> &str {
        "example"
    }

    fn version(&self) -> &str {
        "0.1.0"
    }

    fn run(&self, input: &str) -> Result<String, PluginError> {
        Ok(format!("example plugin received: {input}"))
    }
}
