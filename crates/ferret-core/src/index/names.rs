//! In-memory list of file names, small and fast enough for search as you type.

use crate::files::FileKind;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::Path;

/// One indexed item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rec {
    /// Full path.
    pub path: Box<str>,
    /// Byte offset of the file name in `path`.
    pub name_at: u32,
    /// Type.
    pub kind: FileKind,
    /// Size in bytes.
    pub size: u64,
    /// Modification time, Unix seconds.
    pub mtime: i64,
    /// Lower-cased tag names separated by newlines.
    pub tags: Option<Box<str>>,
}

impl Rec {
    /// Builds a record.
    pub fn new(path: &str, kind: FileKind, size: u64, mtime: i64, tags: Option<&str>) -> Self {
        Self {
            name_at: path.rfind('/').map_or(0, |i| i + 1) as u32,
            path: path.into(),
            kind,
            size,
            mtime,
            tags: tags.map(Into::into),
        }
    }

    /// File name.
    pub fn name(&self) -> &str {
        &self.path[self.name_at as usize..]
    }
}

/// All indexed names.
#[derive(Default)]
pub struct NameIndex {
    recs: Vec<Rec>,
    /// Path hash to position. Paths are compared on lookup, so a collision is harmless
    /// except that the older item loses its shortcut.
    by_path: HashMap<u64, u32>,
    hasher: RandomState,
}

impl NameIndex {
    /// Number of items.
    pub fn len(&self) -> usize {
        self.recs.len()
    }

    /// True when empty.
    pub fn is_empty(&self) -> bool {
        self.recs.is_empty()
    }

    /// All records.
    pub fn records(&self) -> &[Rec] {
        &self.recs
    }

    fn find(&self, path: &str) -> Option<usize> {
        let i = *self.by_path.get(&self.hasher.hash_one(path))? as usize;
        (&*self.recs.get(i)?.path == path).then_some(i)
    }

    /// Looks up one path.
    pub fn get(&self, path: &str) -> Option<&Rec> {
        self.find(path).map(|i| &self.recs[i])
    }

    /// Adds or replaces an item and returns its position in [`NameIndex::records`].
    pub fn upsert(&mut self, rec: Rec) -> usize {
        if let Some(i) = self.find(&rec.path) {
            self.recs[i] = rec;
            i
        } else {
            self.by_path
                .insert(self.hasher.hash_one(&*rec.path), self.recs.len() as u32);
            self.recs.push(rec);
            self.recs.len() - 1
        }
    }

    /// Removes an item.
    pub fn remove(&mut self, path: &str) {
        if let Some(i) = self.find(path) {
            self.by_path.remove(&self.hasher.hash_one(path));
            self.recs.swap_remove(i);
            if let Some(moved) = self.recs.get(i) {
                self.by_path
                    .insert(self.hasher.hash_one(&*moved.path), i as u32);
            }
        }
    }

    /// Removes an item and everything below it, returning the removed paths.
    pub fn remove_tree(&mut self, path: &Path) -> Vec<String> {
        let root = path.to_string_lossy();
        let prefix = format!("{}/", root.trim_end_matches('/'));
        let gone: Vec<String> = self
            .recs
            .iter()
            .filter(|r| *r.path == *root || r.path.starts_with(&prefix))
            .map(|r| r.path.to_string())
            .collect();
        for p in &gone {
            self.remove(p);
        }
        gone
    }
}
