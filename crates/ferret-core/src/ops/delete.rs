//! Deleting from the Trash, the only place where Ferret deletes what a user made.

use super::Engine;
use crate::error::IoContext;
use crate::{CoreError, Result};
use std::os::darwin::fs::MetadataExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const UF_IMMUTABLE: u32 = 0x2;

impl Engine {
    /// Everything in the Trash. Folders that cannot be read are returned as errors, since
    /// the rest can still be deleted.
    pub(super) fn in_trash(&self) -> (Vec<PathBuf>, Vec<CoreError>) {
        let (mut items, mut errors) = (vec![], vec![]);
        for folder in self.platform.trash_folders() {
            if !is_folder(&folder) {
                continue;
            }
            match std::fs::read_dir(&folder).at(&folder) {
                Ok(found) => items.extend(
                    found
                        .flatten()
                        .filter(|i| i.file_name() != ".DS_Store")
                        .map(|i| i.path()),
                ),
                Err(e) => errors.push(e),
            }
        }
        items.sort();
        (items, errors)
    }

    /// Deletes an item that is directly in the Trash, and nothing anywhere else.
    pub(super) fn delete_from_trash(&self, path: &Path) -> Result<()> {
        let in_trash = path.parent().is_some_and(|parent| {
            is_folder(parent) && self.platform.trash_folders().iter().any(|f| f == parent)
        });
        if !in_trash || path.file_name().is_none() {
            return Err(CoreError::Protected { path: path.into() });
        }
        delete(path)
    }
}

/// True for a real folder. A link in its place could lead anywhere.
fn is_folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// Links are deleted themselves and never followed.
fn delete(path: &Path) -> Result<()> {
    if !std::fs::symlink_metadata(path).at(path)?.is_dir() {
        return std::fs::remove_file(path).map_err(|e| explain(path, e));
    }
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            // Some tools write folders that even their owner may not change.
            allow_changes(path);
            std::fs::remove_dir_all(path).map_err(|e| explain(path, e))
        }
        other => other.at(path),
    }
}

/// Lets the owner change every folder below `path`, and `path` itself.
fn allow_changes(path: &Path) {
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(m) = std::fs::symlink_metadata(&dir)
            && m.permissions().mode() & 0o700 != 0o700
        {
            let mode = m.permissions().mode() | 0o700;
            // What cannot be changed is reported by the second try to delete it.
            let _ = std::fs::set_permissions(&dir, PermissionsExt::from_mode(mode));
        }
        let items = std::fs::read_dir(&dir).into_iter().flatten().flatten();
        stack.extend(
            items
                .filter(|i| i.file_type().is_ok_and(|t| t.is_dir()))
                .map(|i| i.path()),
        );
    }
}

fn explain(path: &Path, e: std::io::Error) -> CoreError {
    if e.kind() == std::io::ErrorKind::PermissionDenied && has_locked(path) {
        return CoreError::Invalid(format!(
            "“{}” is locked or has locked items inside. Unlock it with Get Info in Finder, then empty the Trash again.",
            path.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    CoreError::io(path, e)
}

fn has_locked(path: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return false;
    };
    m.st_flags() & UF_IMMUTABLE != 0
        || m.is_dir()
            && std::fs::read_dir(path)
                .into_iter()
                .flatten()
                .flatten()
                .any(|i| has_locked(&i.path()))
}
