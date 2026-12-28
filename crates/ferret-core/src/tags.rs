//! Finder tags, stored in the same extended attribute Finder uses.

use crate::error::IoContext;
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

const ATTR: &str = "com.apple.metadata:_kMDItemUserTags";

/// A tag: a name and Finder's colour number (0 none, 1 grey, 2 green, 3 purple,
/// 4 blue, 5 yellow, 6 red, 7 orange).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Tag {
    /// Name.
    pub name: String,
    /// Colour number.
    pub color: u8,
}

/// Reads the tags of a file. Returns an empty list when there are none.
pub fn read(path: &Path) -> Result<Vec<Tag>> {
    let Some(raw) = xattr::get(path, ATTR).at(path)? else {
        return Ok(vec![]);
    };
    let list: Vec<String> = plist::from_bytes(&raw).unwrap_or_default();
    Ok(list
        .into_iter()
        .map(|s| match s.split_once('\n') {
            Some((name, color)) => Tag {
                name: name.into(),
                color: color.parse().unwrap_or(0),
            },
            None => Tag { name: s, color: 0 },
        })
        .collect())
}

/// Replaces the tags of a file. Callers outside `ops` must use an operation so
/// the change is journaled.
pub(crate) fn write(path: &Path, tags: &[Tag]) -> Result<()> {
    if tags.is_empty() {
        return match xattr::remove(path, ATTR) {
            Err(e) if xattr::get(path, ATTR).ok().flatten().is_some() => {
                Err(CoreError::io(path, e))
            }
            _ => Ok(()),
        };
    }
    let list: Vec<String> = tags
        .iter()
        .map(|t| format!("{}\n{}", t.name, t.color))
        .collect();
    let mut raw = Vec::new();
    plist::to_writer_binary(&mut raw, &list)
        .map_err(|e| CoreError::Invalid(format!("Tags could not be encoded: {e}")))?;
    xattr::set(path, ATTR, &raw).at(path)
}
