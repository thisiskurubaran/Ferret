//! Where items in the Trash came from: from Ferret's journal, or from the note that Finder
//! leaves in the `.DS_Store` file of the Trash.

use super::Engine;
use super::delete::is_folder;
use crate::error::IoContext;
use crate::{CoreError, Result};
use std::collections::HashMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

impl Engine {
    /// The Trash folder that `path` is directly in, if any. A link in its place does not count.
    pub(super) fn trash_of(&self, path: &Path) -> Option<PathBuf> {
        let parent = path.parent()?;
        path.file_name()?;
        self.platform
            .trash_folders()
            .into_iter()
            .find(|f| f == parent && is_folder(parent))
    }

    /// Where an item in the Trash was before. `None` when nobody noted it.
    pub(super) fn origin(&self, path: &Path) -> Result<Option<PathBuf>> {
        let trash = self.trash_of(path).ok_or_else(|| {
            CoreError::Invalid("Only items directly in the Trash can be put back.".into())
        })?;
        let inode = std::fs::symlink_metadata(path).at(path)?.ino();
        if let Some(known) = self.journal.trashed_from(path, inode)? {
            return Ok(Some(known));
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // Finder's note has no fixed format, so one that cannot be read is no error.
        let notes = std::fs::read(trash.join(".DS_Store"))
            .ok()
            .and_then(|d| Notes(&d).put_back());
        Ok(notes.and_then(|n| n.get(name.as_ref()).and_then(|n| n.path(&top_of(&trash)))))
    }
}

/// Finder notes places relative to the top of the disk.
fn top_of(trash: &Path) -> PathBuf {
    trash
        .parent()
        .filter(|p| p.ends_with(".Trashes"))
        .and_then(Path::parent)
        .unwrap_or(Path::new("/"))
        .to_path_buf()
}

#[derive(Debug, Default, PartialEq)]
struct Origin {
    folder: Option<String>,
    name: Option<String>,
}

impl Origin {
    fn path(&self, top: &Path) -> Option<PathBuf> {
        let name = Path::new(self.name.as_ref()?);
        let folder = Path::new(self.folder.as_ref()?.trim_start_matches('/'));
        // The file is not ours, so only plain names are believed.
        let plain = |p: &Path| p.components().all(|c| matches!(c, Component::Normal(_)));
        (plain(folder) && plain(name) && name.components().count() == 1)
            .then(|| top.join(folder).join(name))
    }
}

/// The contents of a `.DS_Store` file: blocks that form a tree of records.
struct Notes<'a>(&'a [u8]);

impl<'a> Notes<'a> {
    fn number(&self, at: usize) -> Option<usize> {
        let raw = self.0.get(at..at.checked_add(4)?)?;
        Some(u32::from_be_bytes(raw.try_into().ok()?) as usize)
    }

    fn text(&self, at: usize, letters: usize) -> Option<String> {
        let raw = self.0.get(at..at.checked_add(letters.checked_mul(2)?)?)?;
        let (pairs, _) = raw.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|p| u16::from_be_bytes(*p)).collect();
        String::from_utf16(&units).ok()
    }

    /// Where each item of the folder was before, by its name now. `None` when the file is
    /// damaged or of another kind.
    fn put_back(&self) -> Option<HashMap<String, Origin>> {
        // Offsets do not count the first four bytes.
        if self.0.get(4..8)? != b"Bud1" {
            return None;
        }
        let root = self.number(8)?.checked_add(4)?;
        let blocks = self.number(root)?;
        let block = |n: usize| {
            if n >= blocks {
                return None;
            }
            // The last five bits hold the size.
            Some((self.number(root + 8 + 4 * n)? & !0x1f) + 4)
        };
        let mut at = root + 8 + 4 * 256 * blocks.div_ceil(256);
        let mut tree = None;
        let entries = self.number(at)?;
        at += 4;
        for _ in 0..entries.min(64) {
            let len = usize::from(*self.0.get(at)?);
            let name = self.0.get(at + 1..at + 1 + len)?;
            if name == b"DSDB" {
                tree = Some(self.number(at + 1 + len)?);
            }
            at += 5 + len;
        }
        let first = self.number(block(tree?)?)?;
        let mut out = HashMap::new();
        let mut open = vec![first];
        let mut seen = 0;
        while let Some(n) = open.pop() {
            seen += 1;
            // More blocks than there are means that the tree runs in circles.
            if seen > blocks {
                return None;
            }
            let mut at = block(n)?;
            let last = self.number(at)?;
            let records = self.number(at + 4)?;
            at += 8;
            if last != 0 {
                open.push(last);
            }
            for _ in 0..records {
                if last != 0 {
                    open.push(self.number(at)?);
                    at += 4;
                }
                at = self.record(at, &mut out)?;
            }
        }
        Some(out)
    }

    /// Reads one record and returns where the next one starts.
    fn record(&self, at: usize, out: &mut HashMap<String, Origin>) -> Option<usize> {
        let letters = self.number(at)?;
        let item = self.text(at + 4, letters)?;
        let at = at + 4 + letters * 2;
        let what = self.0.get(at..at + 4)?;
        let kind = self.0.get(at + 4..at + 8)?;
        let at = at + 8;
        Some(match kind {
            b"bool" => at + 1,
            b"long" | b"shor" | b"type" => at + 4,
            b"comp" | b"dutc" => at + 8,
            b"blob" => at + 4 + self.number(at)?,
            b"ustr" => {
                let letters = self.number(at)?;
                let value = self.text(at + 4, letters)?;
                match what {
                    b"ptbL" => out.entry(item).or_default().folder = Some(value),
                    b"ptbN" => out.entry(item).or_default().name = Some(value),
                    _ => {}
                }
                at + 4 + letters * 2
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by Finder of macOS 27 after two files of a disk image were moved to the Trash.
    const FINDER: &[u8] = include_bytes!("../../tests/data/trash.DS_Store");

    #[test]
    fn reads_the_note_of_finder() -> std::result::Result<(), &'static str> {
        let notes = Notes(FINDER).put_back().ok_or("not read")?;
        let of = |n: &str| notes.get(n).and_then(|o| o.path(Path::new("/Volumes/X")));
        assert_eq!(of("one.txt"), Some("/Volumes/X/in ä/sub/one.txt".into()));
        assert_eq!(of("two.txt"), Some("/Volumes/X/in ä/two.txt".into()));
        assert_eq!(of("three.txt"), None);
        Ok(())
    }

    #[test]
    fn damaged_notes_are_not_believed() {
        for n in 0..FINDER.len() {
            let _ = Notes(&FINDER[..n]).put_back();
            let mut bad = FINDER.to_vec();
            bad[n] ^= 0xff;
            let _ = Notes(&bad).put_back();
        }
        for (folder, name) in [
            ("../../etc/", "x"),
            ("a/", "../x"),
            ("a/", ""),
            ("a/", "b/c"),
        ] {
            let o = Origin {
                folder: Some(folder.into()),
                name: Some(name.into()),
            };
            assert_eq!(o.path(Path::new("/")), None, "{folder}{name}");
        }
        assert_eq!(
            top_of(Path::new("/Volumes/X/.Trashes/501")),
            Path::new("/Volumes/X")
        );
        assert_eq!(top_of(Path::new("/Users/a/.Trash")), Path::new("/"));
    }
}
