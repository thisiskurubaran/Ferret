//! `plugin.toml`.

use crate::{Permission, PluginError, Result};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Version of the host API described in `docs/PLUGINS.md`.
pub const API_VERSION: u32 = 1;

/// A plugin's description of itself.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "PluginManifest")]
pub struct Manifest {
    /// Unique name such as `org.example.word-count`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Version.
    pub version: String,
    /// Host API version.
    pub api: u32,
    /// What it does.
    pub description: String,
    /// Module file next to the manifest.
    #[serde(default = "default_wasm")]
    pub wasm: String,
    /// Commands offered in the launcher.
    #[serde(default, rename = "command")]
    pub commands: Vec<Command>,
    /// Access it asks for.
    #[serde(default, rename = "permission")]
    pub permissions: Vec<Permission>,
}

fn default_wasm() -> String {
    "plugin.wasm".into()
}

/// A launcher command.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export, rename = "PluginCommand")]
pub struct Command {
    /// Name passed to the plugin.
    pub name: String,
    /// Title.
    pub title: String,
    /// Word that starts it in the launcher.
    pub keyword: String,
}

/// True for names that are safe as a folder name.
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() <= 100
        && id.contains('.')
        && id.split('.').all(|p| {
            !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

impl Manifest {
    /// Reads and checks a manifest.
    pub fn parse(text: &str) -> Result<Self> {
        let m: Self = toml::from_str(text).map_err(|e| PluginError::Manifest(e.to_string()))?;
        let bad = |s: &str| Err(PluginError::Manifest(s.into()));
        if !valid_id(&m.id) {
            return bad("the id must look like org.example.name, in lower case");
        }
        if m.api != API_VERSION {
            return bad(&format!(
                "it needs API version {}, this Ferret has {API_VERSION}",
                m.api
            ));
        }
        if m.wasm.contains(['/', '\\']) || !m.wasm.ends_with(".wasm") {
            return bad("wasm must be a .wasm file next to plugin.toml");
        }
        if m.name.trim().is_empty() || m.commands.is_empty() {
            return bad("a name and at least one command are required");
        }
        if m.commands
            .iter()
            .any(|c| c.keyword.is_empty() || c.keyword.contains(char::is_whitespace))
        {
            return bad("command keywords must be single words");
        }
        m.permissions.iter().try_for_each(Permission::check)?;
        Ok(m)
    }
}
