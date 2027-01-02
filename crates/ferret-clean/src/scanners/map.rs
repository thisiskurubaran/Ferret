//! What fills the disk, folder by folder.

use crate::Result;
use ferret_core::error::IoContext;
use ferret_core::files::now;
use ferret_core::platform::{Change, Host, Moment};
use ferret_core::task::{Ctl, on_walkers};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{DirEntry, Metadata};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use ts_rs::TS;

/// Smaller items are counted together, which keeps a map of a whole disk small.
const SMALL: u64 = 1 << 20;
/// Items listed for one folder.
const LISTED: usize = 400;

/// One item of a folder in the map.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MapItem {
    /// Path.
    pub path: PathBuf,
    /// Name.
    pub name: String,
    /// True for folders that can be opened in the map.
    pub is_dir: bool,
    /// Space it takes on the disk.
    pub bytes: u64,
    /// Files inside, or 1.
    pub files: u64,
}

/// One folder of the map.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct MapView {
    /// Folder the map was made for.
    pub root: PathBuf,
    /// Folder shown.
    pub path: PathBuf,
    /// Space it takes on the disk.
    pub bytes: u64,
    /// Files inside.
    pub files: u64,
    /// Items, largest first.
    pub items: Vec<MapItem>,
    /// Space taken by everything too small to be listed.
    pub small_bytes: u64,
    /// Files too small to be listed.
    pub small_files: u64,
    /// Folders of the whole map that could not be read.
    pub unreadable: u64,
    /// When the sizes were last known to be right, in seconds since 1970.
    pub updated: i64,
}

#[derive(Debug, Default, Clone)]
pub(super) struct Node {
    pub(super) name: String,
    pub(super) is_dir: bool,
    /// Tells a folder from another one that took its name. 0 for files.
    inode: u64,
    pub(super) bytes: u64,
    files: u64,
    /// Folders in it that could not be read.
    pub(super) unreadable: u64,
    pub(super) children: Vec<Node>,
    /// Moved away since the map was made.
    pub(super) gone: bool,
}

/// A measured folder with everything below it.
#[derive(Debug, Clone)]
pub struct DiskMap {
    pub(super) root: PathBuf,
    pub(super) top: Node,
    /// Folder looked at last.
    shown: PathBuf,
    /// When the map was last known to be right.
    pub(super) updated: i64,
    /// The same moment in the change history of the disk, if it has one.
    moment: Option<Moment>,
}

/// Raised when saved maps can no longer be read or mean something else.
const FORMAT: u32 = 1;

/// A map as it is saved. Folders are not nested here, because readers limit the depth.
#[derive(Serialize, Deserialize)]
struct Saved {
    format: u32,
    root: PathBuf,
    shown: PathBuf,
    updated: i64,
    moment: Option<Moment>,
    /// Each folder comes right before its items.
    nodes: Vec<SavedNode>,
}

/// Depth, name, folder, inode, bytes, files, unreadable folders, gone.
#[derive(Serialize, Deserialize)]
struct SavedNode(usize, String, bool, u64, u64, u64, u64, bool);

fn flatten(node: &Node, depth: usize, out: &mut Vec<SavedNode>) {
    out.push(SavedNode(
        depth,
        node.name.clone(),
        node.is_dir,
        node.inode,
        node.bytes,
        node.files,
        node.unreadable,
        node.gone,
    ));
    for c in &node.children {
        flatten(c, depth + 1, out);
    }
}

/// The opposite of [`flatten`]. `None` when the order makes no sense.
fn nest(nodes: Vec<SavedNode>) -> Option<Node> {
    let mut open: Vec<Node> = Vec::new();
    let close = |open: &mut Vec<Node>| {
        let done = open.pop()?;
        open.last_mut()?.children.push(done);
        Some(())
    };
    for SavedNode(depth, name, is_dir, inode, bytes, files, unreadable, gone) in nodes {
        if depth > open.len() || (depth == 0) != open.is_empty() {
            return None;
        }
        while open.len() > depth {
            close(&mut open)?;
        }
        open.push(Node {
            name,
            is_dir,
            inode,
            bytes,
            files,
            unreadable,
            gone,
            children: Vec::new(),
        });
    }
    while open.len() > 1 {
        close(&mut open)?;
    }
    open.pop()
}

struct Walk<'a> {
    ctl: &'a Ctl,
    devices: Vec<u64>,
    files: AtomicU64,
}

impl<'a> Walk<'a> {
    fn new(root: &Path, ctl: &'a Ctl) -> Result<Self> {
        let mut devices = vec![std::fs::symlink_metadata(root).at(root)?.dev()];
        if root == Path::new("/") {
            // macOS keeps its own files and the user's on two volumes that appear as one.
            devices.extend(
                std::fs::metadata("/System/Volumes/Data")
                    .ok()
                    .map(|m| m.dev()),
            );
        }
        Ok(Self {
            ctl,
            devices,
            files: AtomicU64::new(0),
        })
    }

    /// Measures one item. Links are never followed.
    fn measure(&self, path: &Path, name: String) -> Option<Node> {
        if self.ctl.is_cancelled() {
            return None;
        }
        let meta = std::fs::symlink_metadata(path).ok()?;
        self.item(path, name, &meta, |e, name| self.measure(&e.path(), name))
    }

    /// Like [`Walk::measure`], and stops when `go_on` says so.
    fn measure_while(
        &self,
        path: &Path,
        name: String,
        go_on: &(impl Fn() -> bool + Sync),
    ) -> Option<Node> {
        if self.ctl.is_cancelled() || !go_on() {
            return None;
        }
        let meta = std::fs::symlink_metadata(path).ok()?;
        self.item(path, name, &meta, |e, name| {
            self.measure_while(&e.path(), name, go_on)
        })
    }

    /// Measures one item whose details are known; `inside` measures what a folder holds.
    fn item(
        &self,
        path: &Path,
        name: String,
        meta: &Metadata,
        inside: impl Fn(&DirEntry, String) -> Option<Node> + Sync,
    ) -> Option<Node> {
        // The size on the disk: files only in iCloud take nothing.
        let own = meta.blocks() * 512;
        if !meta.is_dir() {
            let n = self.files.fetch_add(1, Relaxed);
            if n.is_multiple_of(20_000) {
                self.ctl.report(n, 0, path.to_string_lossy());
            }
            return Some(Node {
                name,
                // A file with several names is stored once, so each name gets its share.
                // That needs no memory of other names, and any part can be measured alone.
                bytes: own / meta.nlink().max(1),
                files: 1,
                ..Node::default()
            });
        }
        // The disk's own volume appears a second time under this folder.
        if !self.devices.contains(&meta.dev()) || path == Path::new("/System/Volumes") {
            return None;
        }
        let mut node = Node {
            name,
            is_dir: true,
            inode: meta.ino(),
            bytes: own,
            ..Node::default()
        };
        let Ok(entries) = std::fs::read_dir(path) else {
            node.unreadable = 1;
            return Some(node);
        };
        let entries: Vec<_> = entries.flatten().collect();
        node.children = entries
            .into_par_iter()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                inside(&e, name)
            })
            .collect();
        for c in &node.children {
            node.bytes += c.bytes;
            node.files += c.files;
            node.unreadable += c.unreadable;
        }
        node.tidy();
        Some(node)
    }

    /// Measures again what `marks` names below the folder at `path` and keeps the rest.
    fn refresh(&self, old: Node, path: &Path, marks: &Marks) -> Option<Node> {
        if self.ctl.is_cancelled() {
            return None;
        }
        // Changes in a folder too small to be listed belong to this one.
        let unlisted = || {
            let has = |n: &String| old.children.iter().any(|c| c.folder(n));
            !marks.inside.keys().all(has)
        };
        if marks.below {
            return self.measure(path, old.name);
        }
        if !marks.here && !unlisted() {
            return Some(self.refresh_inside(old, path, marks));
        }
        let meta = std::fs::symlink_metadata(path).ok()?;
        if meta.ino() != old.inode {
            return self.measure(path, old.name);
        }
        let known: HashMap<&str, &Node> = old
            .children
            .iter()
            .filter(|c| c.is_dir)
            .map(|c| (c.name.as_str(), c))
            .collect();
        self.item(path, old.name.clone(), &meta, |e, name| {
            let path = e.path();
            if let Some(node) = known.get(name.as_str())
                // Another folder may have taken the name.
                && std::fs::symlink_metadata(&path).is_ok_and(|m| m.ino() == node.inode)
            {
                let mut node = (*node).clone();
                node.gone = false;
                return match marks.inside.get(&name) {
                    Some(m) => self.refresh(node, &path, m),
                    None => Some(node),
                };
            }
            self.measure(&path, name)
        })
    }

    /// For a folder whose own items stayed the same.
    fn refresh_inside(&self, mut node: Node, path: &Path, marks: &Marks) -> Node {
        let children = std::mem::take(&mut node.children);
        let pairs: Vec<(Node, [u64; 3])> = children
            .into_par_iter()
            .filter_map(|c| {
                let before = [c.bytes, c.files, c.unreadable];
                match marks.inside.get(&c.name) {
                    Some(m) if c.is_dir => {
                        let path = path.join(&c.name);
                        let empty = Node {
                            name: c.name.clone(),
                            ..Node::default()
                        };
                        Some((self.refresh(c, &path, m).unwrap_or(empty), before))
                    }
                    _ => Some((c, before)),
                }
            })
            .collect();
        for (c, [bytes, files, unreadable]) in &pairs {
            let change = |all: u64, now: u64, before: u64| (all + now).saturating_sub(before);
            node.bytes = change(node.bytes, c.bytes, *bytes);
            node.files = change(node.files, c.files, *files);
            node.unreadable = change(node.unreadable, c.unreadable, *unreadable);
        }
        node.children = pairs.into_iter().map(|(c, _)| c).collect();
        node.tidy();
        node
    }
}

/// Which folders below one changed, by name.
#[derive(Debug, Default)]
struct Marks {
    /// Items of this folder.
    here: bool,
    /// Anything below it.
    below: bool,
    inside: HashMap<String, Marks>,
}

impl Marks {
    fn new(root: &Path, changes: &[Change]) -> Self {
        let mut all = Self::default();
        for c in changes {
            let Some(rest) = parts(root, &c.folder) else {
                continue;
            };
            let folder = rest
                .into_iter()
                .fold(&mut all, |m, name| m.inside.entry(name).or_default());
            folder.here = true;
            folder.below |= c.below;
        }
        all
    }
}

fn parts(root: &Path, path: &Path) -> Option<Vec<String>> {
    let rest = path.strip_prefix(root).ok()?;
    let name = |c: std::path::Component<'_>| c.as_os_str().to_string_lossy().into_owned();
    Some(rest.components().map(name).collect())
}

impl Node {
    fn folder(&self, name: &str) -> bool {
        self.is_dir && !self.gone && self.name == name
    }

    /// Leaves out what is too small to be listed, and sorts the rest.
    fn tidy(&mut self) {
        self.children.retain(|c| c.bytes >= SMALL);
        self.children.shrink_to_fit();
        self.children.sort_by_key(|c| std::cmp::Reverse(c.bytes));
    }

    /// Notes which items of the folder at `path` moved away or came back, and corrects
    /// the sizes of all folders above. Returns that folder and the change.
    fn update(&mut self, rest: &[String], path: &Path) -> Option<(&Node, i128, i128)> {
        let (mut bytes, mut files) = (0i128, 0i128);
        if let Some((name, rest)) = rest.split_first() {
            let child = self.children.iter_mut().find(|c| c.name == *name)?;
            let (found, b, f) = child.update(rest, &path.join(name))?;
            self.bytes = (i128::from(self.bytes) + b).max(0) as u64;
            self.files = (i128::from(self.files) + f).max(0) as u64;
            return Some((found, b, f));
        }
        for c in &mut self.children {
            let gone = std::fs::symlink_metadata(path.join(&c.name)).is_err();
            if gone != c.gone {
                c.gone = gone;
                let sign = if gone { -1 } else { 1 };
                bytes += sign * i128::from(c.bytes);
                files += sign * i128::from(c.files);
            }
        }
        self.bytes = (i128::from(self.bytes) + bytes).max(0) as u64;
        self.files = (i128::from(self.files) + files).max(0) as u64;
        Some((self, bytes, files))
    }
}

/// Space taken by the folders directly in `path` that are not in `known`. A map does not list
/// them because they were small, so this takes no time. `None` when one of them holds so much
/// now that measuring would take long.
pub fn small_folders(
    path: &Path,
    known: &HashMap<String, u64>,
    ctl: &Ctl,
) -> Result<Option<HashMap<String, u64>>> {
    /// More files than this are too many to count while a folder is shown.
    const FEW: u64 = 50_000;
    let walk = Walk::new(path, ctl)?;
    let folders: Vec<String> = std::fs::read_dir(path)
        .at(path)?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| !known.contains_key(name))
        .collect();
    let few = || walk.files.load(Relaxed) < FEW;
    let sizes = on_walkers(|| {
        folders
            .into_par_iter()
            .filter(|_| few())
            .filter_map(|name| {
                let node = walk.measure_while(&path.join(&name), name.clone(), &few)?;
                Some((name, node.bytes))
            })
            .collect()
    });
    ctl.check()?;
    Ok(few().then_some(sizes))
}

impl DiskMap {
    /// Measures everything below `root` on the same disk. Reads names and sizes only.
    pub fn new(root: &Path, host: &dyn Host, ctl: &Ctl) -> Result<Self> {
        // Taken first: what changes from here on is measured again later.
        let moment = host.moment(&[root.into()]);
        let updated = now();
        let walk = Walk::new(root, ctl)?;
        let top = on_walkers(|| walk.measure(root, String::new()));
        ctl.check()?;
        Ok(Self {
            root: root.into(),
            top: top.unwrap_or_default(),
            shown: root.into(),
            updated,
            moment,
        })
    }

    /// The map as it is now. Only folders that changed are measured. `None` when the system
    /// cannot say what changed, so that everything would have to be measured.
    pub fn refreshed(&self, host: &dyn Host, ctl: &Ctl) -> Result<Option<Self>> {
        let roots = [self.root.clone()];
        let moment = host.moment(&roots);
        let updated = now();
        let changes = self
            .moment
            .as_ref()
            .and_then(|then| host.changed_since(&roots, then));
        let Some(changes) = changes else {
            return Ok(None);
        };
        let marks = Marks::new(&self.root, &changes);
        if marks.below {
            return Ok(None);
        }
        let walk = Walk::new(&self.root, ctl)?;
        let top = on_walkers(|| walk.refresh(self.top.clone(), &self.root, &marks));
        ctl.check()?;
        Ok(top.map(|top| Self {
            root: self.root.clone(),
            top,
            shown: self.shown.clone(),
            updated,
            moment,
        }))
    }

    /// When the map was last known to be right, in seconds since 1970.
    pub fn updated(&self) -> i64 {
        self.updated
    }

    /// Whether the map is about the disk that `path` is on.
    pub fn covers(&self, path: &Path) -> bool {
        let disks = Path::new("/Volumes");
        path.starts_with(&self.root) && (self.root.starts_with(disks) || !path.starts_with(disks))
    }

    /// Folders directly in `path` with the space they take, by name. Small ones are not among
    /// them, see [`small_folders`]. `None` when the map does not have `path`.
    pub fn sizes(&self, path: &Path) -> Option<HashMap<String, u64>> {
        let mut node = &self.top;
        for name in parts(&self.root, path)? {
            node = node.children.iter().find(|c| c.folder(&name))?;
        }
        let inside = node.children.iter().filter(|c| c.is_dir && !c.gone);
        Some(inside.map(|c| (c.name.clone(), c.bytes)).collect())
    }

    /// True when both are the same map at the same time.
    pub fn is_same(&self, other: &Self) -> bool {
        self.root == other.root && self.updated == other.updated && self.moment == other.moment
    }

    /// Shows the same folder as `other`.
    pub fn show_as(&mut self, other: &Self) {
        self.shown.clone_from(&other.shown);
    }

    /// Saves the map for the next start.
    pub fn save(&self, file: &Path) -> Result<()> {
        let mut nodes = Vec::new();
        flatten(&self.top, 0, &mut nodes);
        let saved = Saved {
            format: FORMAT,
            root: self.root.clone(),
            shown: self.shown.clone(),
            updated: self.updated,
            moment: self.moment.clone(),
            nodes,
        };
        let text = serde_json::to_vec(&saved)
            .map_err(std::io::Error::from)
            .at(file)?;
        // Replaced in one step, so that a crash leaves the old or the new one.
        let part = file.with_extension("part");
        std::fs::write(&part, text).at(&part)?;
        std::fs::rename(&part, file).at(file)?;
        Ok(())
    }

    /// The saved map, unless there is none that can be used.
    pub fn load(file: &Path) -> Option<Self> {
        let saved: Saved = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
        if saved.format != FORMAT {
            return None;
        }
        Some(Self {
            top: nest(saved.nodes)?,
            root: saved.root,
            shown: saved.shown,
            updated: saved.updated,
            moment: saved.moment,
        })
    }

    /// The folder looked at last, or the nearest one above it that is still there. `None`
    /// when the whole map is about something that is gone, such as a disk.
    pub fn last_view(&mut self) -> Option<MapView> {
        if !self.root.is_dir() {
            return None;
        }
        let shown = self.shown.clone();
        shown
            .ancestors()
            .filter(|p| p.is_dir())
            .find_map(|p| self.view(p))
    }

    /// One folder of the map. `None` when the map does not have it.
    pub fn view(&mut self, path: &Path) -> Option<MapView> {
        let rest = parts(&self.root, path)?;
        let (node, _, _) = self.top.update(&rest, &self.root)?;
        let items: Vec<MapItem> = node
            .children
            .iter()
            .filter(|c| !c.gone)
            .take(LISTED)
            .map(|c| MapItem {
                path: path.join(&c.name),
                name: c.name.clone(),
                is_dir: c.is_dir,
                bytes: c.bytes,
                files: c.files,
            })
            .collect();
        let sum = |f: fn(&MapItem) -> u64| items.iter().map(f).sum::<u64>();
        self.shown = path.into();
        Some(MapView {
            root: self.root.clone(),
            path: path.into(),
            bytes: node.bytes,
            files: node.files,
            small_bytes: node.bytes.saturating_sub(sum(|i| i.bytes)),
            small_files: node.files.saturating_sub(sum(|i| i.files)),
            items,
            unreadable: self.top.unreadable,
            updated: self.updated,
        })
    }
}
