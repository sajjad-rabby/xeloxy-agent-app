//! uv managed Python runtime and plugin host.

pub mod plugins;
pub mod runtime;

pub use plugins::{discover_plugins, PluginDescriptor};
pub use runtime::{find_uv, CommandOutput, PythonRuntime};

#[cfg(test)]
mod tests;
