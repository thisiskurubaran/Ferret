//! Alias files. They find their original even after it was moved or renamed.

use crate::{MacError, Result};
use objc2_foundation::{NSURL, NSURLBookmarkCreationOptions, NSURLBookmarkResolutionOptions};
use std::path::{Path, PathBuf};

/// Where an alias leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Leads {
    /// To this item.
    To(PathBuf),
    /// To something that is gone.
    Nowhere,
    /// It cannot be said, for example because the disk or server is not connected.
    Unknown,
}

/// Writes an alias that leads to `original` to the unused path `out`.
pub(crate) fn make(original: &Path, out: &Path) -> Result<()> {
    let data = crate::url(original)
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            NSURLBookmarkCreationOptions::SuitableForBookmarkFile,
            None,
            None,
        )
        .map_err(|e| crate::ns_error(&e))?;
    NSURL::writeBookmarkData_toURL_options_error(&data, &crate::url(out), 0)
        .map_err(|e| crate::ns_error(&e))
}

/// The system spells accents in its own way. Lists show names as they are on the disk, and an
/// item is only found in them by the same spelling.
fn as_stored(path: PathBuf) -> PathBuf {
    if path.is_symlink() {
        return path;
    }
    path.canonicalize().unwrap_or(path)
}

/// Finds the original without asking the user anything and without connecting to servers.
pub fn resolve(alias: &Path) -> Leads {
    let quiet =
        NSURLBookmarkResolutionOptions::WithoutUI | NSURLBookmarkResolutionOptions::WithoutMounting;
    match NSURL::URLByResolvingAliasFileAtURL_options_error(&crate::url(alias), quiet) {
        Ok(url) => match crate::path_of(&url) {
            // A damaged alias is returned itself.
            Some(p) if p != alias && p.exists() => Leads::To(as_stored(p)),
            _ => Leads::Unknown,
        },
        // NSFileNoSuchFileError and NSFileReadNoSuchFileError
        Err(e) if matches!(e.code(), 4 | 260) => Leads::Nowhere,
        Err(_) => Leads::Unknown,
    }
}

/// The original of an alias, or an error for the user.
pub fn original(alias: &Path) -> Result<PathBuf> {
    match resolve(alias) {
        Leads::To(p) => Ok(p),
        Leads::Nowhere => Err(MacError::System(
            "The original of this alias is gone.".into(),
        )),
        Leads::Unknown => Err(MacError::System(
            "The original of this alias cannot be found. Its disk or server may not be connected."
                .into(),
        )),
    }
}
