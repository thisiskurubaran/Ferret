//! Differences between two folders. Copying them is a [`crate::ops::OpRequest::Sync`].

use crate::error::IoContext;
use crate::files::{is_dataless, unix};
use crate::task::Ctl;
use crate::{CoreError, Result};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::{File, Metadata};
use std::io::Read;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// How an item differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Difference {
    /// Only in the left folder.
    OnlyLeft,
    /// Only in the right folder.
    OnlyRight,
    /// Contents differ and the left one changed later.
    LeftNewer,
    /// Contents differ and the right one changed later.
    RightNewer,
    /// They differ and neither is newer, or one is a file and the other a folder.
    Different,
}

/// One side of a difference.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Side {
    /// Path.
    pub path: PathBuf,
    /// Size in bytes; 0 for folders.
    pub size: u64,
    /// Last change, Unix seconds.
    pub modified: i64,
}

/// An item that is not the same on both sides.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct CompareItem {
    /// Path below both folders.
    pub name: String,
    /// True for a whole folder that only one side has.
    pub is_dir: bool,
    /// What differs.
    pub difference: Difference,
    /// Path the item has or would get on the left.
    pub left: PathBuf,
    /// Path the item has or would get on the right.
    pub right: PathBuf,
    /// Left item, if there is one.
    pub left_side: Option<Side>,
    /// Right item, if there is one.
    pub right_side: Option<Side>,
}

/// Result of comparing.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct Comparison {
    /// Differences, by name.
    pub items: Vec<CompareItem>,
    /// Files that are the same.
    pub same: u64,
    /// Items that could not be read, so nothing is known about them.
    pub unreadable: Vec<PathBuf>,
}

/// FAT volumes store times in steps of two seconds.
const TIME_STEP: i64 = 2;

fn list(dir: &Path) -> Result<BTreeMap<OsString, Metadata>> {
    let mut out = BTreeMap::new();
    for item in std::fs::read_dir(dir).at(dir)? {
        let item = item.at(dir)?;
        if item.file_name() != ".DS_Store" {
            out.insert(item.file_name(), item.metadata().at(item.path())?);
        }
    }
    Ok(out)
}

fn side(path: &Path, m: &Metadata) -> Side {
    Side {
        path: path.into(),
        size: if m.is_dir() { 0 } else { m.len() },
        modified: unix(m.modified()),
    }
}

fn same_bytes(a: &Path, b: &Path, ctl: &Ctl) -> Result<bool> {
    let (mut x, mut y) = (File::open(a).at(a)?, File::open(b).at(b)?);
    let (mut p, mut q) = (vec![0; 256 << 10], vec![0; 256 << 10]);
    loop {
        ctl.check()?;
        let n = x.read(&mut p).at(a)?;
        if n == 0 {
            return Ok(y.read(&mut q[..1]).at(b)? == 0);
        }
        if y.read_exact(&mut q[..n]).is_err() || p[..n] != q[..n] {
            return Ok(false);
        }
    }
}

struct Walk<'a> {
    ctl: &'a Ctl,
    contents: bool,
    seen: u64,
    out: Comparison,
}

impl Walk<'_> {
    fn same(&self, a: &Path, am: &Metadata, b: &Path, bm: &Metadata) -> Result<bool> {
        if am.is_symlink() || bm.is_symlink() {
            return Ok(am.is_symlink()
                && bm.is_symlink()
                && std::fs::read_link(a).at(a)? == std::fs::read_link(b).at(b)?);
        }
        if am.len() != bm.len() {
            return Ok(false);
        }
        let near = (unix(am.modified()) - unix(bm.modified())).abs() <= TIME_STEP;
        // Reading a file that is only in iCloud would download it.
        if is_dataless(am) || is_dataless(bm) || (near && !self.contents) {
            return Ok(near);
        }
        same_bytes(a, b, self.ctl)
    }

    fn folder(&mut self, left: &Path, right: &Path, rel: &Path) -> Result<()> {
        self.ctl.check()?;
        let (l, r) = match (list(left), list(right)) {
            (Ok(l), Ok(r)) => (l, r),
            (Err(_), _) => {
                self.out.unreadable.push(left.into());
                return Ok(());
            }
            (_, Err(_)) => {
                self.out.unreadable.push(right.into());
                return Ok(());
            }
        };
        let mut names: Vec<&OsString> = l.keys().chain(r.keys()).collect();
        names.sort();
        names.dedup();
        for name in names {
            let (a, b, at) = (left.join(name), right.join(name), rel.join(name));
            self.seen += 1;
            if self.seen.is_multiple_of(500) {
                self.ctl.report(self.seen, 0, at.to_string_lossy());
            }
            let (am, bm) = (l.get(name), r.get(name));
            let difference = match (am, bm) {
                (Some(x), Some(y)) if x.is_dir() && y.is_dir() => {
                    self.folder(&a, &b, &at)?;
                    continue;
                }
                (Some(_), None) => Difference::OnlyLeft,
                (None, Some(_)) => Difference::OnlyRight,
                (Some(x), Some(y)) if x.is_dir() != y.is_dir() => Difference::Different,
                (Some(x), Some(y)) => match self.same(&a, x, &b, y) {
                    Ok(true) => {
                        self.out.same += 1;
                        continue;
                    }
                    Ok(false) => match unix(x.modified()) - unix(y.modified()) {
                        d if d > TIME_STEP => Difference::LeftNewer,
                        d if d < -TIME_STEP => Difference::RightNewer,
                        _ => Difference::Different,
                    },
                    Err(CoreError::Cancelled) => return Err(CoreError::Cancelled),
                    Err(_) => {
                        self.out.unreadable.push(a);
                        continue;
                    }
                },
                (None, None) => continue,
            };
            self.out.items.push(CompareItem {
                name: at.to_string_lossy().into_owned(),
                is_dir: am.or(bm).is_some_and(Metadata::is_dir),
                difference,
                left_side: am.map(|m| side(&a, m)),
                right_side: bm.map(|m| side(&b, m)),
                left: a,
                right: b,
            });
        }
        Ok(())
    }
}

/// Compares two folders and everything in them, without following links. Files of equal
/// size and date count as the same unless `contents` asks to read them; files of equal
/// size with other dates are always read.
pub fn compare(left: &Path, right: &Path, contents: bool, ctl: &Ctl) -> Result<Comparison> {
    let (a, b) = (
        left.canonicalize().at(left)?,
        right.canonicalize().at(right)?,
    );
    if a.starts_with(&b) || b.starts_with(&a) {
        return Err(CoreError::Invalid(
            "Choose two separate folders. One cannot be inside the other.".into(),
        ));
    }
    // Gives the exact error when a chosen folder itself cannot be read.
    list(left)?;
    list(right)?;
    let mut walk = Walk {
        ctl,
        contents,
        seen: 0,
        out: Comparison::default(),
    };
    walk.folder(left, right, Path::new(""))?;
    Ok(walk.out)
}
