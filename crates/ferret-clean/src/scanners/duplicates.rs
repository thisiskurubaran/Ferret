use crate::Result;
use crate::suggest::{self, Suggestion};
use ferret_core::files::unix;
use ferret_core::task::Ctl;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// Files with identical contents.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DuplicateGroup {
    /// Size of each file.
    pub bytes: u64,
    /// Files, oldest first.
    pub files: Vec<DuplicateFile>,
}

/// One copy.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct DuplicateFile {
    /// Path.
    pub path: PathBuf,
    /// Last change, Unix seconds.
    pub modified: i64,
    /// Suggested when its name marks it as a copy of another file in the group.
    pub suggestion: Suggestion,
}

fn hash(path: &Path, limit: u64, ctl: &Ctl) -> Option<blake3::Hash> {
    let mut file = File::open(path).ok()?.take(limit);
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0; 256 << 10];
    loop {
        if ctl.is_cancelled() {
            return None;
        }
        match file.read(&mut buf) {
            Ok(0) => return Some(h.finalize()),
            Ok(n) => h.update(&buf[..n]),
            Err(_) => return None,
        };
    }
}

fn regroup(groups: Vec<Vec<PathBuf>>, limit: u64, ctl: &Ctl) -> Vec<Vec<PathBuf>> {
    groups
        .into_par_iter()
        .flat_map_iter(|paths| {
            let mut by_hash: HashMap<blake3::Hash, Vec<PathBuf>> = HashMap::new();
            for p in paths {
                if let Some(h) = hash(&p, limit, ctl) {
                    by_hash.entry(h).or_default().push(p);
                }
            }
            by_hash.into_values().filter(|g| g.len() > 1)
        })
        .collect()
}

/// Finds identical files of at least `min_bytes`, comparing size, then the start,
/// then all contents. Hard links to the same file are not duplicates.
pub fn duplicates(roots: &[PathBuf], min_bytes: u64, ctl: &Ctl) -> Result<Vec<DuplicateGroup>> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut found = Vec::new();
    super::personal_files(roots, ctl, |path, m| {
        if m.len() >= min_bytes.max(1) {
            found.push((path, m.len(), (m.dev(), m.ino())));
        }
    })?;
    // In a fixed order, so that of several hard links the same one is shown each time.
    found.sort();
    let mut inodes = HashSet::new();
    for (path, size, inode) in found {
        if inodes.insert(inode) {
            by_size.entry(size).or_default().push(path);
        }
    }
    let same_size: Vec<Vec<PathBuf>> = by_size.into_values().filter(|g| g.len() > 1).collect();
    ctl.report(0, 0, "Comparing files");
    let same_start = regroup(same_size, 64 << 10, ctl);
    let same = regroup(same_start, u64::MAX, ctl);
    ctl.check()?;
    let mut out: Vec<DuplicateGroup> = same
        .into_iter()
        .map(|paths| {
            let mut bytes = 0;
            let mut files: Vec<DuplicateFile> = paths
                .into_iter()
                .filter_map(|path| {
                    let m = std::fs::symlink_metadata(&path).ok()?;
                    bytes = m.len();
                    Some(DuplicateFile {
                        modified: unix(m.modified()),
                        path,
                        suggestion: Suggestion::default(),
                    })
                })
                .collect();
            suggest::for_copies(&mut files);
            files.sort_by(|a, b| a.modified.cmp(&b.modified).then(a.path.cmp(&b.path)));
            DuplicateGroup { bytes, files }
        })
        .filter(|g| g.files.len() > 1)
        .collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.bytes * (g.files.len() as u64 - 1)));
    Ok(out)
}
