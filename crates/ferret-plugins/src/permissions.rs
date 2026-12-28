//! Access a plugin may ask for.

use crate::{PluginError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// A permission, with the reason shown to the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[ts(export, rename = "PluginPermission")]
pub enum Permission {
    /// Read text files and list folders below `folders`.
    ReadFiles {
        /// Folders; `~/` is the home folder.
        folders: Vec<String>,
        /// Why.
        reason: String,
    },
    /// Search names in Ferret's index.
    Search {
        /// Why.
        reason: String,
    },
    /// Read text on the clipboard. Never includes concealed entries.
    ReadClipboard {
        /// Why.
        reason: String,
    },
}

impl Permission {
    pub(crate) fn check(&self) -> Result<()> {
        let (Self::ReadFiles { reason, .. }
        | Self::Search { reason }
        | Self::ReadClipboard { reason }) = self;
        if reason.trim().is_empty() {
            return Err(PluginError::Manifest(
                "every permission needs a reason".into(),
            ));
        }
        if let Self::ReadFiles { folders, .. } = self {
            let ok = |f: &String| {
                (f.starts_with("~/") || f.starts_with('/'))
                    && f.trim_end_matches('/').len() > 2
                    && !f.contains("..")
            };
            if folders.is_empty() || !folders.iter().all(ok) {
                return Err(PluginError::Manifest(
                    "read_files needs specific folders".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Resolves `path` and checks that it is really below an approved folder. Links are
/// resolved first, so they cannot lead outside.
pub(crate) fn allowed_path(permissions: &[Permission], home: &Path, path: &str) -> Option<PathBuf> {
    let expand = |p: &str| {
        p.strip_prefix("~/")
            .map_or_else(|| PathBuf::from(p), |r| home.join(r))
    };
    let real = expand(path).canonicalize().ok()?;
    permissions
        .iter()
        .filter_map(|p| match p {
            Permission::ReadFiles { folders, .. } => Some(folders),
            _ => None,
        })
        .flatten()
        .filter_map(|f| expand(f).canonicalize().ok())
        .any(|f| real.starts_with(f))
        .then_some(real)
}
