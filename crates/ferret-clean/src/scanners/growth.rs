//! What grew since an earlier disk map.
//!
//! Each day the sizes of the folders in the map are noted in a file of their own. Notes of the
//! last eight days are kept, and of the four weeks before that one for each week.

use super::map::{DiskMap, Node};
use crate::Result;
use ferret_core::error::IoContext;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use ts_rs::TS;

const DAY: i64 = 86400;
/// Notes are at least this far apart. A little less than a day, so that someone who opens
/// Ferret each morning gets one each day.
const APART: i64 = 20 * 3600;
const FORMAT: u32 = 1;
/// Less growth than this is not worth a line.
const WORTH: u64 = 20 << 20;
const LISTED: usize = 200;

/// A folder that grew.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Grown {
    /// Folder.
    pub path: PathBuf,
    /// Bytes then. 0 when it was not there or very small.
    pub before: u64,
    /// Bytes now.
    pub now: u64,
}

/// What changed since an earlier day.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Growth {
    /// Place the map is about.
    pub root: PathBuf,
    /// Days that can be compared with, newest first, in seconds since 1970.
    pub times: Vec<i64>,
    /// The day compared with, or nothing when there is no earlier one yet.
    pub since: Option<i64>,
    /// Bytes of the whole place then.
    pub before: u64,
    /// Bytes of the whole place now.
    pub now: u64,
    /// Folders, most growth first.
    pub folders: Vec<Grown>,
    /// Fewer folders could be read then, so part of the growth may have been there before.
    pub read_less: bool,
}

/// Depth, name and bytes of a folder. Each comes right before what it holds.
#[derive(Debug, Serialize, Deserialize)]
struct Folder(usize, String, u64);

#[derive(Debug, Serialize, Deserialize)]
struct Note {
    format: u32,
    root: PathBuf,
    at: i64,
    unreadable: u64,
    folders: Vec<Folder>,
}

#[derive(Default)]
struct Then {
    bytes: u64,
    inside: HashMap<String, Then>,
}

/// Notes for one place start with this. A place on another disk has its own.
fn prefix(root: &Path) -> String {
    let hash = blake3::hash(root.as_os_str().as_encoded_bytes()).to_hex();
    format!("{}-", &hash[..16])
}

/// The times of all notes about `root`, newest first.
fn times(dir: &Path, root: &Path) -> Vec<i64> {
    let start = prefix(root);
    let mut out: Vec<i64> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().into_string().ok()?;
            name.strip_prefix(&start)?
                .strip_suffix(".json")?
                .parse()
                .ok()
        })
        .collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out
}

fn file(dir: &Path, root: &Path, at: i64) -> PathBuf {
    dir.join(format!("{}{at}.json", prefix(root)))
}

/// Which of the notes, newest first, are not needed any more.
fn outdated(times: &[i64], now: i64) -> Vec<i64> {
    let mut weeks = std::collections::HashSet::new();
    times
        .iter()
        .copied()
        // From the oldest on, so that a week keeps the same note until it is over.
        .rev()
        .filter(|at| {
            let age = now - at;
            age > 8 * DAY && (age > 36 * DAY || !weeks.insert(at / (7 * DAY)))
        })
        .collect()
}

fn list(node: &Node, depth: usize, out: &mut Vec<Folder>) {
    out.push(Folder(depth, node.name.clone(), node.bytes));
    for c in node.children.iter().filter(|c| c.is_dir && !c.gone) {
        list(c, depth + 1, out);
    }
}

/// The opposite of [`list`].
fn nest(folders: Vec<Folder>) -> Option<Then> {
    let mut open: Vec<(String, Then)> = Vec::new();
    let close = |open: &mut Vec<(String, Then)>| {
        let (name, done) = open.pop()?;
        open.last_mut()?.1.inside.insert(name, done);
        Some(())
    };
    for Folder(depth, name, bytes) in folders {
        if depth > open.len() || (depth == 0) != open.is_empty() {
            return None;
        }
        while open.len() > depth {
            close(&mut open)?;
        }
        open.push((
            name,
            Then {
                bytes,
                ..Then::default()
            },
        ));
    }
    while open.len() > 1 {
        close(&mut open)?;
    }
    open.pop().map(|(_, t)| t)
}

/// Adds the folders that explain why `node` grew: those inside it when they are the reason
/// for at least half of the growth, otherwise the folder itself.
fn explain(node: &Node, then: Option<&Then>, path: &Path, out: &mut Vec<Grown>) -> u64 {
    let before = then.map_or(0, |t| t.bytes);
    let grown = node.bytes.saturating_sub(before);
    let start = out.len();
    let mut inside = 0;
    for c in node.children.iter().filter(|c| c.is_dir && !c.gone) {
        let was = then.and_then(|t| t.inside.get(&c.name));
        inside += explain(c, was, &path.join(&c.name), out);
    }
    if inside > 0 && inside >= grown / 2 {
        return inside;
    }
    if grown < WORTH {
        return inside;
    }
    out.truncate(start);
    out.push(Grown {
        path: path.into(),
        before,
        now: node.bytes,
    });
    grown
}

impl DiskMap {
    /// Notes the sizes of all folders for later, at most once a day.
    pub fn note(&self, dir: &Path) -> Result<()> {
        let known = times(dir, &self.root);
        if known
            .first()
            .is_some_and(|last| self.updated - last < APART)
        {
            return Ok(());
        }
        let mut folders = Vec::new();
        list(&self.top, 0, &mut folders);
        let note = Note {
            format: FORMAT,
            root: self.root.clone(),
            at: self.updated,
            unreadable: self.top.unreadable,
            folders,
        };
        std::fs::create_dir_all(dir).at(dir)?;
        let to = file(dir, &self.root, self.updated);
        let text = serde_json::to_vec(&note)
            .map_err(std::io::Error::from)
            .at(&to)?;
        let part = to.with_extension("part");
        std::fs::write(&part, text).at(&part)?;
        std::fs::rename(&part, &to).at(&to)?;
        for at in outdated(&known, self.updated) {
            let old = file(dir, &self.root, at);
            std::fs::remove_file(&old).at(&old)?;
        }
        Ok(())
    }

    /// What grew since the note made at `since`, or since about a week ago.
    pub fn growth(&self, dir: &Path, since: Option<i64>) -> Growth {
        let times: Vec<i64> = times(dir, &self.root)
            .into_iter()
            .filter(|t| *t < self.updated)
            .collect();
        let week = self.updated - 7 * DAY;
        let chosen = since
            .filter(|s| times.contains(s))
            .or_else(|| times.iter().copied().min_by_key(|t| (t - week).abs()));
        let mut out = Growth {
            root: self.root.clone(),
            now: self.top.bytes,
            before: self.top.bytes,
            times,
            ..Growth::default()
        };
        let note = chosen
            .and_then(|at| std::fs::read(file(dir, &self.root, at)).ok())
            .and_then(|text| serde_json::from_slice::<Note>(&text).ok())
            .filter(|n| n.format == FORMAT && n.root == self.root);
        let Some(note) = note else {
            return out;
        };
        let (at, unreadable) = (note.at, note.unreadable);
        let Some(then) = nest(note.folders) else {
            return out;
        };
        out.since = Some(at);
        out.before = then.bytes;
        out.read_less = unreadable > self.top.unreadable;
        explain(&self.top, Some(&then), &self.root, &mut out.folders);
        out.folders
            .sort_by_key(|g| std::cmp::Reverse(g.now.saturating_sub(g.before)));
        out.folders.truncate(LISTED);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_days_then_weeks() {
        let now = 1_800_000_000;
        let times: Vec<i64> = (0..60).map(|d| now - d * DAY).collect();
        let gone = outdated(&times, now);
        let left: Vec<i64> = times
            .iter()
            .filter(|t| !gone.contains(t))
            .map(|t| (now - t) / DAY)
            .collect();
        assert_eq!(left[..9], [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert!((3..=6).contains(&left[9..].len()), "{left:?}");
        assert!(left.iter().all(|d| *d <= 36));
        // The next day the same weeks are kept.
        let later: Vec<i64> = std::iter::once(now + DAY)
            .chain(times.into_iter().filter(|t| !gone.contains(t)))
            .collect();
        assert!(outdated(&later, now + DAY).len() <= 2);
    }

    #[test]
    fn broken_notes_have_no_order() {
        assert!(nest(vec![]).is_none());
        assert!(nest(vec![Folder(1, "a".into(), 1)]).is_none());
        assert!(nest(vec![Folder(0, "a".into(), 1), Folder(2, "b".into(), 1)]).is_none());
        assert!(nest(vec![Folder(0, "a".into(), 1), Folder(0, "b".into(), 1)]).is_none());
    }
}
