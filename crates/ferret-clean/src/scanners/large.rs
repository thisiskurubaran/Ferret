use crate::Result;
use crate::suggest::{self, Suggestion};
use ferret_core::files::{FileKind, now, unix};
use ferret_core::task::Ctl;
use serde::Serialize;
use std::path::PathBuf;
use ts_rs::TS;

/// A large or old file.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LargeFile {
    /// Path.
    pub path: PathBuf,
    /// Type.
    pub kind: FileKind,
    /// Bytes.
    pub bytes: u64,
    /// Last change, Unix seconds.
    pub modified: i64,
    /// Last use, Unix seconds.
    pub accessed: i64,
    /// Only old installers from the internet are suggested.
    pub suggestion: Suggestion,
}

/// Files of at least `min_bytes` that were neither changed nor opened for
/// `min_age_days`, largest first.
pub fn large_and_old(
    roots: &[PathBuf],
    min_bytes: u64,
    min_age_days: u32,
    limit: usize,
    ctl: &Ctl,
) -> Result<Vec<LargeFile>> {
    let cutoff = now() - i64::from(min_age_days) * 86400;
    let mut out = Vec::new();
    super::personal_files(roots, ctl, |path, m| {
        let (modified, accessed) = (unix(m.modified()), unix(m.accessed()));
        if m.len() >= min_bytes && (min_age_days == 0 || modified.max(accessed) <= cutoff) {
            out.push(LargeFile {
                suggestion: suggest::for_large(&path, modified.max(accessed)),
                kind: FileKind::of(&path, false),
                path,
                bytes: m.len(),
                modified,
                accessed,
            });
        }
    })?;
    out.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.path.cmp(&b.path)));
    out.dedup_by(|a, b| a.path == b.path);
    out.truncate(limit);
    Ok(out)
}
