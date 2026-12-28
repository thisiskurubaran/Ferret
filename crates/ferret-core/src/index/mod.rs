//! Keeps the name index, the full-text index and the database in step with the disk.

pub mod content;
pub mod extract;
pub mod names;
pub mod vectors;

use crate::files::{self, FileKind};
use crate::platform::{Change, Host, Moment, PlainHost};
use crate::store::{Settings, Store};
use crate::task::Ctl;
use crate::{CoreError, Result, tags};
use content::ContentIndex;
use extract::TextProvider;
use globset::{Glob, GlobSet, GlobSetBuilder};
use names::{NameIndex, Rec};
use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{
    Config as WatchConfig, DebounceEventResult, Debouncer, NoCache, new_debouncer_opt,
};
use parking_lot::{Mutex, RwLock};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// Folder in which Xcode notes which windows and lines are open.
const XCODE_STATE: &str = "xcuserdata";
/// Raised when other items belong in the index than before, so that everything is looked at
/// once after an update.
const CHOICE: u32 = 1;

/// Which paths belong in the index.
#[derive(Clone, Default)]
pub struct Scope {
    roots: Vec<PathBuf>,
    exclude: GlobSet,
}

impl Scope {
    /// Builds a scope from settings. A plain word excludes any folder with that name;
    /// a path excludes that folder; anything else is a glob.
    pub fn new(settings: &Settings) -> Result<Self> {
        let mut set = GlobSetBuilder::new();
        let mut add = |p: &str| -> Result<()> {
            set.add(Glob::new(p).map_err(|e| CoreError::Invalid(format!("Exclusion “{p}”: {e}")))?);
            Ok(())
        };
        for pattern in settings
            .exclusions
            .iter()
            .map(|p| p.trim())
            .filter(|p| !p.is_empty())
        {
            if pattern.starts_with('/') {
                let p = pattern.trim_end_matches('/');
                add(p)?;
                add(&format!("{p}/**"))?;
            } else {
                add(&format!("**/{}", pattern.trim_end_matches('/')))?;
            }
        }
        let exclude = set.build().map_err(|e| CoreError::Invalid(e.to_string()))?;
        Ok(Self {
            roots: settings.roots.clone(),
            exclude,
        })
    }

    /// True when `path` or a folder above it, up to the root, is excluded or hidden.
    fn skips(&self, path: &Path, root: &Path) -> bool {
        path.ancestors()
            .take_while(|a| *a != root && a.starts_with(root))
            .any(|a| self.skips_one(a))
    }

    fn skips_one(&self, path: &Path) -> bool {
        self.exclude.is_match(path)
            || path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.') || n == XCODE_STATE)
    }

    fn is_generated(&self, path: &Path, kind: FileKind) -> bool {
        self.roots
            .iter()
            .find(|r| path.starts_with(r))
            .is_some_and(|r| extract::is_generated(path, r, kind))
    }

    /// True when `path` should be indexed.
    pub fn contains(&self, path: &Path) -> bool {
        self.roots
            .iter()
            .any(|r| path == r || path.starts_with(r) && !self.skips(path, r))
            // Contents of packages such as apps and photo libraries are not separate items.
            && !path.ancestors().skip(1).any(files::is_sealed)
    }
}

/// Index state for display.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct IndexStatus {
    /// Items known by name.
    pub names: u64,
    /// Files whose text is indexed.
    pub contents: u64,
    /// Files waiting for text extraction.
    pub pending: u64,
    /// A scan is running.
    pub scanning: bool,
    /// Text extraction is running.
    pub extracting: bool,
    /// Folders that could not be read.
    pub denied: Vec<PathBuf>,
}

/// Without a cache of file identifiers. Filling one means a walk over every file that also
/// follows links, which does not end in practice in folders such as `node_modules`.
type Watcher = Debouncer<RecommendedWatcher, NoCache>;

fn watch_config(quiet_ms: u64) -> WatchConfig {
    WatchConfig::default()
        .with_timeout(Duration::from_millis(quiet_ms))
        // Every tick wakes the processor, also when nothing happens.
        .with_tick_rate(Duration::from_millis(quiet_ms / 2))
}

/// Text is saved after this time, so that new files can be found while many are read.
const SAVE_EVERY: Duration = Duration::from_secs(20);
/// Text is also saved after this many bytes, because until then it is held in memory.
const SAVE_BYTES: usize = 48 << 20;
/// Everything is looked at again after this many seconds, whatever the history says.
const FULL_SCAN_EVERY: i64 = 7 * 86400;
/// With more changed folders than this, looking at everything is quicker.
const MAX_CHANGED: usize = 20_000;

/// The state of the disk that the index is known to match.
#[derive(Serialize, Deserialize)]
struct Known {
    moment: Moment,
    roots: Vec<PathBuf>,
    exclusions: Vec<String>,
    /// Time of the last full scan.
    scanned: i64,
    /// Folders that could not be read.
    denied: Vec<PathBuf>,
    #[serde(default)]
    choice: u32,
}

/// The index.
pub struct Indexer {
    store: Arc<Store>,
    host: Arc<dyn Host>,
    provider: Arc<dyn TextProvider>,
    /// Name index, shared with search.
    pub names: RwLock<NameIndex>,
    /// Full-text index.
    pub content: ContentIndex,
    scope: RwLock<Scope>,
    settings: RwLock<Settings>,
    watcher: Mutex<Option<Watcher>>,
    denied: Mutex<Vec<PathBuf>>,
    scanning: AtomicBool,
    extracting: AtomicBool,
    epoch: AtomicU64,
    writing: Mutex<()>,
}

fn inspect(path: &Path) -> Option<Rec> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    let kind = FileKind::of(path, meta.is_dir());
    let tag_text = tags::read(path).ok().filter(|t| !t.is_empty()).map(|t| {
        t.iter()
            .map(|t| t.name.to_lowercase())
            .collect::<Vec<_>>()
            .join("\n")
    });
    let size = if meta.is_dir() { 0 } else { meta.len() };
    Some(Rec::new(
        &path.to_string_lossy(),
        kind,
        size,
        meta.mtime(),
        tag_text.as_deref(),
    ))
}

fn save(c: &Connection, r: &Rec) -> rusqlite::Result<()> {
    c.prepare_cached(
        "INSERT INTO files(path,kind,size,mtime,tags,gen) VALUES(?1,?2,?3,?4,?5,0)
         ON CONFLICT(path) DO UPDATE SET kind=?2,size=?3,mtime=?4,tags=?5",
    )?
    .execute(params![
        r.path,
        r.kind as u8,
        r.size as i64,
        r.mtime,
        r.tags
    ])?;
    Ok(())
}

impl Indexer {
    /// Opens the index stored in `dir` and loads names into memory.
    pub fn open(store: Arc<Store>, dir: &Path, provider: Arc<dyn TextProvider>) -> Result<Self> {
        let settings = store.settings()?;
        let mut names = NameIndex::default();
        {
            let c = store.conn.lock();
            let mut q = c.prepare("SELECT path,kind,size,mtime,tags FROM files")?;
            let mut rows = q.query([])?;
            while let Some(r) = rows.next()? {
                names.upsert(Rec::new(
                    r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?,
                    FileKind::from_u8(r.get(1)?),
                    r.get::<_, i64>(2)? as u64,
                    r.get(3)?,
                    r.get::<_, Option<String>>(4)?.as_deref(),
                ));
            }
        }
        let (content, fresh) = ContentIndex::open(&dir.join("text"))?;
        if fresh {
            store
                .conn
                .lock()
                .execute("UPDATE files SET content_mtime=NULL", [])?;
        }
        Ok(Self {
            content,
            names: RwLock::new(names),
            scope: RwLock::new(Scope::new(&settings)?),
            settings: RwLock::new(settings),
            store,
            host: Arc::new(PlainHost),
            provider,
            watcher: Mutex::default(),
            denied: Mutex::default(),
            scanning: AtomicBool::default(),
            extracting: AtomicBool::default(),
            epoch: AtomicU64::default(),
            writing: Mutex::default(),
        })
    }

    /// Uses the abilities of `host`.
    pub fn with_host(mut self, host: Arc<dyn Host>) -> Self {
        self.host = host;
        self
    }

    /// Applies new settings. Follow with [`Indexer::catch_up`].
    pub fn configure(&self, settings: &Settings) -> Result<()> {
        *self.scope.write() = Scope::new(settings)?;
        *self.settings.write() = settings.clone();
        Ok(())
    }

    /// Changes whenever the index does; lets callers drop cached results.
    pub fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Relaxed)
    }

    /// True while the Mac should save energy, so that work which can wait should.
    pub fn saves_energy(&self) -> bool {
        self.host.saves_energy()
    }

    /// Current state.
    pub fn status(&self) -> Result<IndexStatus> {
        let (contents, _) = self.content_counts()?;
        Ok(IndexStatus {
            names: self.names.read().len() as u64,
            contents,
            pending: self.pending(u32::MAX)?.len() as u64,
            scanning: self.scanning.load(Ordering::Relaxed),
            extracting: self.extracting.load(Ordering::Relaxed),
            denied: self.denied.lock().clone(),
        })
    }

    fn content_counts(&self) -> Result<(u64, u64)> {
        let c = self.store.conn.lock();
        Ok(c.query_row(
            "SELECT COUNT(content_mtime), COUNT(*) FROM files",
            [],
            |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64)),
        )?)
    }

    /// Walks all chosen folders, adding new items and dropping missing ones.
    pub fn scan(&self, ctl: &Ctl) -> Result<u64> {
        let _writing = self.writing.lock();
        self.scanning.store(true, Ordering::Relaxed);
        let result = self.scan_inner(ctl);
        self.scanning.store(false, Ordering::Relaxed);
        self.epoch.fetch_add(1, Ordering::Relaxed);
        result
    }

    /// Brings the names up to date after a start or new settings. Where the system kept a
    /// history of changes only the changed folders are read; else this is a full scan.
    /// Returns true after a full scan.
    pub fn catch_up(&self, ctl: &Ctl) -> Result<bool> {
        let settings = self.settings.read().clone();
        // Taken first: what changes from here on is looked at again next time.
        let moment = self.host.moment(&settings.roots);
        let known = self.store.get::<Option<Known>>("known")?.flatten();
        let changed = known
            .as_ref()
            .filter(|k| {
                k.choice == CHOICE
                    && k.roots == settings.roots
                    && k.exclusions == settings.exclusions
                    && (0..FULL_SCAN_EVERY).contains(&(files::now() - k.scanned))
                    // Access may have been given since.
                    && !k.denied.iter().any(|d| std::fs::read_dir(d).is_ok())
            })
            .and_then(|k| self.host.changed_since(&settings.roots, &k.moment));
        let (full, scanned) = match (&known, changed) {
            (Some(k), Some(changes)) if self.refresh_folders(&changes, ctl)? => {
                *self.denied.lock() = k.denied.clone();
                (false, k.scanned)
            }
            _ => {
                // A scan that is stopped halfway matches no state.
                self.look_again()?;
                self.scan(ctl)?;
                (true, files::now())
            }
        };
        let now = moment.map(|moment| Known {
            moment,
            roots: settings.roots,
            exclusions: settings.exclusions,
            scanned,
            denied: self.denied.lock().clone(),
            choice: CHOICE,
        });
        self.store.set("known", &now)?;
        Ok(full)
    }

    /// Makes the next [`Indexer::catch_up`] a full scan.
    pub fn look_again(&self) -> Result<()> {
        self.store.set("known", &None::<Known>)
    }

    /// Compares what is directly in each folder with the index. Returns false when that is
    /// not enough and everything has to be looked at.
    fn refresh_folders(&self, changes: &[Change], ctl: &Ctl) -> Result<bool> {
        let scope = self.scope.read().clone();
        let folders: HashSet<PathBuf> = changes
            .iter()
            .filter(|c| scope.contains(&c.folder))
            .map(|c| c.folder.clone())
            .collect();
        let unclear = changes.iter().filter(|c| c.below).any(|c| {
            folders.contains(&c.folder) || scope.roots.iter().any(|r| r.starts_with(&c.folder))
        });
        if unclear || folders.len() > MAX_CHANGED {
            return Ok(false);
        }
        let mut paths = HashSet::new();
        for folder in &folders {
            ctl.check()?;
            // The folder itself may be new, changed or gone.
            paths.insert(folder.clone());
            let Ok(entries) = std::fs::read_dir(folder) else {
                continue;
            };
            for e in entries.flatten() {
                let path = e.path();
                // A folder that differs without a change of its own took the place of
                // another one, so everything below it may differ too.
                if e.file_type().is_ok_and(|t| t.is_dir())
                    && !folders.contains(&path)
                    && let Some(known) = self.names.read().get(&path.to_string_lossy())
                    && e.metadata().is_ok_and(|m| m.mtime() != known.mtime)
                {
                    return Ok(false);
                }
                paths.insert(path);
            }
        }
        if !paths.is_empty() {
            self.refresh_in(&paths, &folders)?;
        }
        Ok(true)
    }

    /// Saves items, leaving out those that are known as they are. Calls `seen` with the
    /// position of each in the name index.
    fn save_all(&self, items: Vec<Rec>, mut seen: impl FnMut(usize)) -> Result<()> {
        let new: Vec<bool> = {
            let names = self.names.read();
            items
                .iter()
                .map(|r| names.get(&r.path) != Some(r))
                .collect()
        };
        if new.contains(&true) {
            let mut c = self.store.conn.lock();
            let t = c.transaction()?;
            for (r, _) in items.iter().zip(&new).filter(|(_, new)| **new) {
                save(&t, r)?;
            }
            t.commit()?;
        }
        let mut names = self.names.write();
        for r in items {
            seen(names.upsert(r));
        }
        Ok(())
    }

    fn scan_inner(&self, ctl: &Ctl) -> Result<u64> {
        let scope = self.scope.read().clone();
        let mut unreadable = Vec::new();
        let mut count = 0;
        // Positions stay valid: nothing is removed while `writing` is held.
        let mut seen = vec![false; self.names.read().len()];
        let (tx, rx) = std::sync::mpsc::sync_channel::<Rec>(8192);
        let (err_tx, err_rx) = std::sync::mpsc::channel::<PathBuf>();
        let roots = scope.roots.clone();
        std::thread::scope(|threads| -> Result<()> {
            // Owned here, so that the walk ends when saving fails.
            let rx = rx;
            threads.spawn(|| {
                for root in roots {
                    walk(&root, &scope, ctl, &tx, &err_tx);
                }
                drop((tx, err_tx));
            });
            loop {
                let batch: Vec<Rec> = rx.iter().take(2000).collect();
                if batch.is_empty() {
                    break;
                }
                count += batch.len() as u64;
                self.save_all(batch, |i| {
                    if i >= seen.len() {
                        seen.resize(i + 1, false);
                    }
                    seen[i] = true;
                })?;
                ctl.report(count, 0, "Scanning");
            }
            Ok(())
        })?;
        unreadable.extend(err_rx.iter());
        ctl.check()?;

        // Forget what was not seen, but keep items below folders we could not read:
        // a denied permission or an unplugged disk is not a deletion.
        let stale: Vec<String> = self
            .names
            .read()
            .records()
            .iter()
            .zip(&seen)
            .filter(|(r, seen)| {
                let p = Path::new(&*r.path);
                !**seen && (!scope.contains(p) || !unreadable.iter().any(|u| p.starts_with(u)))
            })
            .map(|(r, _)| r.path.to_string())
            .collect();
        self.forget(&stale)?;
        *self.denied.lock() = unreadable;
        Ok(count)
    }

    fn forget(&self, paths: &[String]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        {
            let mut c = self.store.conn.lock();
            let t = c.transaction()?;
            for p in paths {
                t.prepare_cached("DELETE FROM files WHERE path=?")?
                    .execute([p])?;
                t.prepare_cached("DELETE FROM chunks WHERE path=?")?
                    .execute([p])?;
            }
            t.commit()?;
        }
        let mut names = self.names.write();
        for p in paths {
            names.remove(p);
        }
        drop(names);
        self.content.remove(paths.iter().map(String::as_str))
    }

    /// Updates single paths, for example after a file system event.
    pub fn refresh(&self, paths: &HashSet<PathBuf>) -> Result<()> {
        // Event sources merge a quick create and rename into one event for the new name,
        // so the old name next to it would stay.
        let folders = paths.iter().filter_map(|p| Some(p.parent()?.into()));
        self.refresh_in(paths, &folders.collect())
    }

    /// Updates `paths`, and forgets known items directly in `folders` that are gone.
    fn refresh_in(&self, paths: &HashSet<PathBuf>, folders: &HashSet<PathBuf>) -> Result<()> {
        let _writing = self.writing.lock();
        let scope = self.scope.read().clone();
        let mut gone = Vec::new();
        let mut found = Vec::new();
        for path in self.vanished(folders) {
            gone.extend(self.names.write().remove_tree(&path));
        }
        for path in paths.iter().filter(|p| scope.contains(p)) {
            match std::fs::symlink_metadata(path) {
                Ok(m) => {
                    let known = self.names.read().get(&path.to_string_lossy()).is_some();
                    if m.is_dir() && !known {
                        // A folder that was moved in arrives as a single event.
                        let (tx, rx) = std::sync::mpsc::sync_channel(8192);
                        let (err, _keep) = std::sync::mpsc::channel();
                        std::thread::scope(|s| {
                            s.spawn(|| {
                                walk(path, &scope, &Ctl::default(), &tx, &err);
                                drop(tx);
                            });
                            found.extend(rx.iter());
                        });
                    } else {
                        found.extend(inspect(path));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let removed = self.names.write().remove_tree(path);
                    gone.extend(removed);
                }
                Err(_) => {}
            }
        }
        self.save_all(found, |_| {})?;
        self.forget(&gone)?;
        self.epoch.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Known items directly in `folders` that no longer exist.
    fn vanished(&self, folders: &HashSet<PathBuf>) -> Vec<PathBuf> {
        use rayon::prelude::*;
        let parents: HashSet<&str> = folders.iter().filter_map(|p| p.to_str()).collect();
        let names = self.names.read();
        let siblings: Vec<&Rec> = names
            .records()
            .par_iter()
            .filter(|r| parents.contains(&r.path[..(r.name_at as usize).saturating_sub(1)]))
            .collect();
        siblings
            .into_iter()
            .filter(|r| {
                std::fs::symlink_metadata(&*r.path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            })
            .map(|r| PathBuf::from(&*r.path))
            .collect()
    }

    fn pending(&self, limit: u32) -> Result<Vec<(PathBuf, FileKind, i64)>> {
        let s = self.settings.read();
        if !s.index_contents {
            return Ok(vec![]);
        }
        let (ocr, skip) = (s.ocr, s.skip_generated);
        drop(s);
        let scope = self.scope.read().clone();
        let c = self.store.conn.lock();
        let mut q = c.prepare_cached(
            "SELECT path,kind,size,mtime FROM files
             WHERE kind NOT IN (0,1,5,6,8) AND (content_mtime IS NULL OR content_mtime<>mtime)",
        )?;
        let mut rows = q.query([])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let kind = FileKind::from_u8(r.get(1)?);
            let path = Path::new(r.get_ref(0)?.as_str().map_err(rusqlite::Error::from)?);
            if extract::is_supported(path, kind, r.get::<_, i64>(2)? as u64, ocr)
                && !(skip && scope.is_generated(path, kind))
            {
                out.push((path.to_path_buf(), kind, r.get(3)?));
                if out.len() >= limit as usize {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// Extracts and indexes text for files that need it. Files that exist only in
    /// iCloud are skipped so nothing is downloaded.
    pub fn index_contents(&self, ctl: &Ctl) -> Result<u64> {
        if self.extracting.swap(true, Ordering::Relaxed) {
            return Ok(0); // already running
        }
        let result = self.index_contents_inner(ctl);
        self.extracting.store(false, Ordering::Relaxed);
        self.epoch.fetch_add(1, Ordering::Relaxed);
        result
    }

    /// Reads code again after the choice about generated code changed, and drops the text
    /// that is no longer wanted.
    fn apply_generated_choice(&self) -> Result<()> {
        const KEY: &str = "skip_generated";
        let skip = self.settings.read().skip_generated;
        if self.store.get::<bool>(KEY)? == Some(skip) {
            return Ok(());
        }
        if skip {
            let scope = self.scope.read().clone();
            let unwanted: Vec<String> = self
                .names
                .read()
                .records()
                .iter()
                .filter(|r| scope.is_generated(Path::new(&*r.path), r.kind))
                .map(|r| r.path.to_string())
                .collect();
            self.content.remove(unwanted.iter().map(String::as_str))?;
            let mut c = self.store.conn.lock();
            let t = c.transaction()?;
            for p in &unwanted {
                t.prepare_cached("DELETE FROM chunks WHERE path=?")?
                    .execute([p])?;
            }
            t.commit()?;
        }
        self.store.conn.lock().execute(
            "UPDATE files SET content_mtime=NULL WHERE kind IN (?,?)",
            params![FileKind::Code as u8, FileKind::Other as u8],
        )?;
        self.store.set(KEY, &skip)
    }

    /// Saves added text, and then which files it came from.
    fn save_contents(&self, read: &mut Vec<(String, i64)>) -> Result<()> {
        if read.is_empty() {
            return Ok(());
        }
        self.content.commit()?;
        let mut c = self.store.conn.lock();
        let t = c.transaction()?;
        for (path, mtime) in read.drain(..) {
            t.prepare_cached("UPDATE files SET content_mtime=? WHERE path=?")?
                .execute(params![mtime, path])?;
        }
        t.commit()?;
        Ok(())
    }

    /// Threads for reading files: a third of the cores, or one that uses little energy.
    fn workers(&self, least: bool) -> Result<rayon::ThreadPool> {
        let third = std::thread::available_parallelism().map_or(2, |n| (n.get() / 3).max(1));
        let host = self.host.clone();
        rayon::ThreadPoolBuilder::new()
            .num_threads(if least { 1 } else { third })
            .start_handler(move |_| host.yield_thread(least))
            .build()
            .map_err(|e| CoreError::Invalid(e.to_string()))
    }

    fn index_contents_inner(&self, ctl: &Ctl) -> Result<u64> {
        self.apply_generated_choice()?;
        let pending = self.pending(u32::MAX)?;
        if pending.is_empty() {
            self.content.rest()?;
            return Ok(0);
        }
        let mut unsaved = Vec::new();
        let read = self.read_contents(&pending, ctl, &mut unsaved);
        // Also after a stop, so that no work is lost.
        self.save_contents(&mut unsaved)?;
        self.content.rest()?;
        read
    }

    fn read_contents(
        &self,
        pending: &[(PathBuf, FileKind, i64)],
        ctl: &Ctl,
        unsaved: &mut Vec<(String, i64)>,
    ) -> Result<u64> {
        use rayon::prelude::*;
        let skip = self.settings.read().skip_generated;
        let mut least = self.host.saves_energy();
        let mut pool = self.workers(least)?;
        let (mut saved, mut held) = (Instant::now(), 0);
        let total = pending.len() as u64;
        let mut done = 0;
        for group in pending.chunks(200) {
            ctl.check()?;
            // The power cable may have been plugged in or pulled out.
            if self.host.saves_energy() != least {
                least = !least;
                pool = self.workers(least)?;
            }
            let results: Vec<(String, i64, String)> = pool.install(|| {
                group
                    .par_iter()
                    .filter(|_| !ctl.is_cancelled())
                    .filter_map(|(path, kind, mtime)| {
                        let meta = std::fs::symlink_metadata(path).ok()?;
                        if files::is_dataless(&meta) || !meta.is_file() {
                            return None;
                        }
                        let mut text = extract::extract(path, *kind, &*self.provider)
                            .unwrap_or_else(|e| {
                                tracing::debug!(error = %e, "no text extracted");
                                String::new()
                            });
                        if skip && extract::says_generated(&text, *kind) {
                            text.clear();
                        }
                        Some((path.to_string_lossy().into_owned(), *mtime, text))
                    })
                    .collect()
            });
            self.content.add(&results)?;
            held += results.iter().map(|(_, _, text)| text.len()).sum::<usize>();
            unsaved.extend(results.into_iter().map(|(path, mtime, _)| (path, mtime)));
            if saved.elapsed() > SAVE_EVERY || held > SAVE_BYTES {
                self.save_contents(unsaved)?;
                (saved, held) = (Instant::now(), 0);
            }
            done += group.len() as u64;
            ctl.report(done, total, "Reading file contents");
        }
        Ok(done)
    }

    /// Follows changes in the chosen folders. `on_change` runs after each update.
    pub fn watch(self: &Arc<Self>, on_change: impl Fn() + Send + 'static) -> Result<()> {
        let weak = Arc::downgrade(self);
        let mut debouncer = new_debouncer_opt(
            watch_config(700),
            move |result: DebounceEventResult| {
                let Some(me) = weak.upgrade() else { return };
                match result {
                    Ok(events) => {
                        let rescan = events.iter().any(|e| e.need_rescan());
                        let mut paths: HashSet<PathBuf> = events
                            .iter()
                            .filter(|e| !matches!(e.kind, notify::EventKind::Access(_)))
                            .flat_map(|e| e.paths.iter().cloned())
                            .collect();
                        // Folders that are left out, above all Library, change all the time.
                        // An item directly in a searched folder counts even when it is left
                        // out: it may be a known one that was renamed.
                        let scope = me.scope.read().clone();
                        paths.retain(|p| {
                            scope.contains(p) || p.parent().is_some_and(|d| scope.contains(d))
                        });
                        if paths.is_empty() && !rescan {
                            return;
                        }
                        let done = if rescan {
                            me.scan(&Ctl::default()).map(|_| ())
                        } else {
                            me.refresh(&paths)
                        };
                        if let Err(e) = done {
                            tracing::warn!(error = %e, "index update failed");
                        }
                        on_change();
                    }
                    Err(errors) => tracing::warn!(?errors, "watching failed"),
                }
            },
            NoCache::new(),
        )
        .map_err(|e| CoreError::Invalid(format!("Changes cannot be watched: {e}")))?;
        for root in &self.scope.read().roots {
            if let Err(e) = debouncer.watch(root, RecursiveMode::Recursive) {
                tracing::warn!(error = %e, "folder not watched");
            }
        }
        *self.watcher.lock() = Some(debouncer);
        Ok(())
    }

    /// Stops following changes.
    pub fn unwatch(&self) {
        *self.watcher.lock() = None;
    }

    /// Deletes the whole index. Files are not touched.
    pub fn clear(&self) -> Result<()> {
        let _writing = self.writing.lock();
        self.store
            .conn
            .lock()
            .execute_batch("DELETE FROM files; DELETE FROM chunks;")?;
        self.look_again()?;
        *self.names.write() = NameIndex::default();
        self.content.clear()?;
        self.epoch.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Text of a file for AI features, from the index or read directly.
    pub fn text_of(&self, path: &Path) -> Result<String> {
        if let Some(t) = self.content.stored_text(&path.to_string_lossy())? {
            return Ok(t);
        }
        let meta = std::fs::symlink_metadata(path).map_err(|e| CoreError::io(path, e))?;
        let kind = FileKind::of(path, meta.is_dir());
        if files::is_dataless(&meta) || !extract::is_supported(path, kind, meta.len(), true) {
            return Ok(String::new());
        }
        extract::extract(path, kind, &*self.provider)
    }
}

fn walk(
    root: &Path,
    scope: &Scope,
    ctl: &Ctl,
    tx: &std::sync::mpsc::SyncSender<Rec>,
    errors: &std::sync::mpsc::Sender<PathBuf>,
) {
    if let Err(e) = std::fs::read_dir(root)
        && root.is_dir() | (e.kind() != std::io::ErrorKind::NotADirectory)
    {
        let _ = errors.send(root.into());
        return;
    }
    let filter = scope.clone();
    let top = root.to_path_buf();
    ignore::WalkBuilder::new(root)
        .standard_filters(false)
        .follow_links(false)
        .threads(std::thread::available_parallelism().map_or(4, |n| n.get().min(8)))
        .filter_entry(move |e| {
            e.path() == top
                || !filter.skips_one(e.path())
                    && e.path().parent().is_none_or(|p| !files::is_sealed(p))
        })
        .build_parallel()
        .run(|| {
            Box::new(|entry| {
                if ctl.is_cancelled() {
                    return ignore::WalkState::Quit;
                }
                match entry {
                    Ok(e) => {
                        if let Some(rec) = inspect(e.path())
                            && tx.send(rec).is_err()
                        {
                            return ignore::WalkState::Quit;
                        }
                    }
                    Err(e) => {
                        if let Some(p) = error_path(&e) {
                            let _ = errors.send(p);
                        }
                    }
                }
                ignore::WalkState::Continue
            })
        });
}

fn error_path(e: &ignore::Error) -> Option<PathBuf> {
    match e {
        ignore::Error::WithPath { path, .. } => Some(path.clone()),
        ignore::Error::WithDepth { err, .. } | ignore::Error::WithLineNumber { err, .. } => {
            error_path(err)
        }
        _ => None,
    }
}

/// Reports changes in the folders a window currently shows.
pub struct FolderWatcher {
    inner: Watcher,
    folders: HashSet<PathBuf>,
}

impl FolderWatcher {
    /// Calls `on_change` with each folder whose contents changed.
    pub fn new(on_change: impl Fn(HashSet<PathBuf>) + Send + 'static) -> Result<Self> {
        let inner = new_debouncer_opt(
            watch_config(250),
            move |result: DebounceEventResult| {
                let changed: HashSet<PathBuf> = result
                    .into_iter()
                    .flatten()
                    .filter(|e| !matches!(e.kind, notify::EventKind::Access(_)))
                    .flat_map(|e| {
                        e.paths
                            .iter()
                            .filter_map(|p| p.parent().map(Into::into))
                            .collect::<Vec<_>>()
                    })
                    .collect();
                if !changed.is_empty() {
                    on_change(changed);
                }
            },
            NoCache::new(),
        )
        .map_err(|e| CoreError::Invalid(format!("Changes cannot be watched: {e}")))?;
        Ok(Self {
            inner,
            folders: HashSet::new(),
        })
    }

    /// Watches exactly these folders.
    pub fn set(&mut self, folders: HashSet<PathBuf>) {
        for old in self.folders.difference(&folders) {
            let _ = self.inner.unwatch(old);
        }
        for new in folders.difference(&self.folders) {
            if let Err(e) = self.inner.watch(new, RecursiveMode::NonRecursive) {
                tracing::debug!(error = %e, "folder not watched");
            }
        }
        self.folders = folders;
    }
}
