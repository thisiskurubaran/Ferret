//! Sandboxed WebAssembly plugins.
//!
//! A plugin is a folder with `plugin.toml` and a WebAssembly module. It has no access
//! to anything by default: no files, network, clock or environment. It can only call
//! the host functions in [`host`], and only those whose permission the user approved.
//! See `docs/PLUGINS.md` for the API.
#![forbid(unsafe_code)]

pub mod host;
pub mod manifest;
pub mod permissions;

pub use host::{Action, HostServices, OutputItem, PluginManager, PluginOutput, PluginState};
pub use manifest::{Command, Manifest};
pub use permissions::Permission;

/// Plugin errors.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    /// Error from the core.
    #[error(transparent)]
    Core(#[from] ferret_core::CoreError),
    /// The manifest is wrong.
    #[error("The plugin description is not valid: {0}")]
    Manifest(String),
    /// The user has not approved this exact version.
    #[error("“{0}” needs your approval before it can run.")]
    NotApproved(String),
    /// The plugin does not exist.
    #[error("The plugin “{0}” is not installed.")]
    Missing(String),
    /// The plugin failed, ran too long or used too much memory.
    #[error("The plugin failed: {0}")]
    Failed(String),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, PluginError>;
