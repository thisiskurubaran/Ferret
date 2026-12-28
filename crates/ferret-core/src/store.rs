//! Local storage for settings, history, clipboard, snippets, shelf and saved searches.

use crate::files::now;
use crate::organize::OrganizeRule;
use crate::{CoreError, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// User settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Settings {
    /// Onboarding was completed. Nothing is indexed before that.
    pub onboarded: bool,
    /// Launcher shortcut.
    pub hotkey: String,
    /// Open the file manager when the app starts.
    pub open_window_at_start: bool,
    /// `system`, `light` or `dark`.
    pub theme: String,
    /// Folders to index.
    pub roots: Vec<PathBuf>,
    /// Glob patterns or folder names to leave out.
    pub exclusions: Vec<String>,
    /// Index file contents.
    pub index_contents: bool,
    /// Read text in pictures on this Mac.
    pub ocr: bool,
    /// Find code that tools wrote or downloaded only by name.
    pub skip_generated: bool,
    /// Show hidden files in the file manager.
    pub show_hidden: bool,
    /// Keep a clipboard history.
    pub clipboard_enabled: bool,
    /// Clipboard history is paused.
    pub clipboard_paused: bool,
    /// Bundle identifiers whose copies are never recorded.
    pub clipboard_ignored_apps: Vec<String>,
    /// Entries to keep.
    pub clipboard_limit: u32,
    /// Window snapping shortcuts are active.
    pub snapping: bool,
    /// Local AI features are active.
    pub ai_enabled: bool,
    /// Look for junk every week and say how much space it uses.
    pub cleanup_reminders: bool,
    /// App for “Open in Terminal”; Apple's Terminal when empty.
    pub terminal: Option<PathBuf>,
    /// Chat model chosen by the user.
    pub ai_model: Option<String>,
    /// Embedding model chosen by the user.
    pub ai_embedding_model: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            onboarded: false,
            hotkey: "Command+Space".into(),
            open_window_at_start: true,
            theme: "system".into(),
            roots: vec![],
            exclusions: [
                "node_modules",
                ".git",
                "target",
                "DerivedData",
                "Library",
                ".Trash",
            ]
            .map(String::from)
            .to_vec(),
            index_contents: true,
            ocr: true,
            skip_generated: true,
            show_hidden: false,
            clipboard_enabled: false,
            clipboard_paused: false,
            clipboard_ignored_apps: vec![],
            clipboard_limit: 500,
            snapping: false,
            ai_enabled: false,
            cleanup_reminders: false,
            terminal: None,
            ai_model: None,
            ai_embedding_model: None,
        }
    }
}

/// Contents of a clipboard entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum ClipContent {
    /// Text.
    Text {
        /// The text.
        text: String,
    },
    /// Files.
    Files {
        /// Paths.
        paths: Vec<PathBuf>,
    },
    /// PNG picture, loaded separately with [`Store::clip_image`].
    Image {
        /// Size in bytes.
        bytes: u64,
    },
}

/// Clipboard history entry.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Clip {
    /// Identifier.
    pub id: i64,
    /// Contents.
    pub content: ClipContent,
    /// App it was copied from.
    pub app: Option<String>,
    /// Time, Unix seconds.
    pub created: i64,
    /// Kept when the history is trimmed or cleared.
    pub pinned: bool,
}

/// Reusable text.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Snippet {
    /// Identifier; 0 for a new one.
    pub id: i64,
    /// Name.
    pub name: String,
    /// Keyword typed in the launcher.
    pub keyword: String,
    /// Text.
    pub body: String,
}

/// A stored search.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SavedSearch {
    /// Identifier; 0 for a new one.
    pub id: i64,
    /// Name.
    pub name: String,
    /// Search request.
    pub request: crate::search::SearchRequest,
}

/// Main application database.
pub struct Store {
    pub(crate) conn: Mutex<Connection>,
}

const SCHEMA: &str = "
PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS files(
  path TEXT PRIMARY KEY, kind INTEGER NOT NULL, size INTEGER NOT NULL,
  mtime INTEGER NOT NULL, tags TEXT, gen INTEGER NOT NULL,
  content_mtime INTEGER) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS files_mtime ON files(mtime);
CREATE TABLE IF NOT EXISTS usage(key TEXT PRIMARY KEY, count REAL NOT NULL, last INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS activity(path TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS activity_at ON activity(at);
CREATE INDEX IF NOT EXISTS activity_path ON activity(path);
CREATE TABLE IF NOT EXISTS clips(
  id INTEGER PRIMARY KEY AUTOINCREMENT, hash TEXT UNIQUE NOT NULL, content TEXT NOT NULL,
  image BLOB, app TEXT, created INTEGER NOT NULL, pinned INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS snippets(
  id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, keyword TEXT NOT NULL, body TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS shelf(path TEXT PRIMARY KEY, added INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS searches(
  id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, request TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS rules(
  id INTEGER PRIMARY KEY AUTOINCREMENT, rule TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS auto_seen(
  path TEXT NOT NULL, mtime INTEGER NOT NULL, PRIMARY KEY(path, mtime));
CREATE TABLE IF NOT EXISTS chunks(
  path TEXT NOT NULL, n INTEGER NOT NULL, mtime INTEGER NOT NULL, model TEXT NOT NULL,
  text TEXT NOT NULL, vec BLOB NOT NULL, PRIMARY KEY(path, n)) WITHOUT ROWID;
";

impl Store {
    /// Opens or creates the database.
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// A database that is never written to disk.
    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Reads a JSON value.
    pub fn get<T: for<'a> Deserialize<'a>>(&self, key: &str) -> Result<Option<T>> {
        let raw: Option<String> = self
            .conn
            .lock()
            .query_row("SELECT value FROM kv WHERE key=?", [key], |r| r.get(0))
            .optional()?;
        Ok(raw.map(|s| serde_json::from_str(&s)).transpose()?)
    }

    /// Writes a JSON value.
    pub fn set<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        self.conn.lock().execute(
            "INSERT INTO kv VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
            params![key, serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    /// Current settings.
    pub fn settings(&self) -> Result<Settings> {
        Ok(self.get("settings")?.unwrap_or_default())
    }

    /// Saves settings.
    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        self.set("settings", s)
    }

    // ---- Usage and activity ----

    /// Counts a use of `key` (a path or a command) for ranking.
    pub fn record_use(&self, key: &str) -> Result<()> {
        let c = self.conn.lock();
        let old: Option<(f64, i64)> = c
            .query_row("SELECT count,last FROM usage WHERE key=?", [key], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let t = now();
        let count = old.map_or(0.0, |(n, last)| decay(n, t - last)) + 1.0;
        c.execute(
            "INSERT OR REPLACE INTO usage VALUES(?,?,?)",
            params![key, count, t],
        )?;
        Ok(())
    }

    /// Usage scores, higher for frequent and recent use.
    pub fn usage(&self) -> Result<HashMap<String, f64>> {
        let c = self.conn.lock();
        let t = now();
        let mut q = c.prepare("SELECT key,count,last FROM usage")?;
        let rows = q.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                decay(r.get(1)?, t - r.get::<_, i64>(2)?),
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Notes that a file was opened, for recent trails.
    pub fn record_activity(&self, path: &Path, at: i64) -> Result<()> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO activity VALUES(?,?)",
            params![path.to_string_lossy(), at],
        )?;
        c.execute("DELETE FROM activity WHERE at<?", [at - 180 * 86400])?;
        Ok(())
    }

    /// Files used within `window` seconds of the times `path` was used, best match first.
    pub fn trail(&self, path: &Path, window: i64, limit: u32) -> Result<Vec<TrailItem>> {
        let c = self.conn.lock();
        let mut q = c.prepare(
            "WITH events(path,at) AS (
               SELECT path,at FROM activity UNION SELECT path,mtime FROM files WHERE kind<>0),
             mine(at) AS (SELECT at FROM events WHERE path=?1 ORDER BY at DESC LIMIT 50)
             SELECT e.path, COUNT(DISTINCT m.at), MIN(ABS(e.at-m.at)), MAX(e.at)
             FROM mine m JOIN events e ON e.at BETWEEN m.at-?2 AND m.at+?2
             WHERE e.path<>?1 GROUP BY e.path ORDER BY 2 DESC, 3 ASC LIMIT ?3",
        )?;
        let rows = q.query_map(params![path.to_string_lossy(), window, limit], |r| {
            Ok(TrailItem {
                path: PathBuf::from(r.get::<_, String>(0)?),
                times: r.get(1)?,
                gap: r.get(2)?,
                at: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Clears usage counts and activity.
    pub fn clear_activity(&self) -> Result<()> {
        self.conn
            .lock()
            .execute_batch("DELETE FROM activity; DELETE FROM usage;")?;
        Ok(())
    }

    // ---- Clipboard ----

    /// Adds an entry, or moves an identical one to the top.
    pub fn add_clip(
        &self,
        content: &ClipContent,
        image: Option<&[u8]>,
        app: Option<&str>,
        limit: u32,
    ) -> Result<()> {
        let json = serde_json::to_string(content)?;
        let hash = blake3::hash(image.unwrap_or(json.as_bytes()))
            .to_hex()
            .to_string();
        let c = self.conn.lock();
        // Re-inserting gives the entry a new id, which orders entries copied in the same second.
        let pinned: bool = c
            .query_row("SELECT pinned FROM clips WHERE hash=?", [&hash], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(false);
        c.execute("DELETE FROM clips WHERE hash=?", [&hash])?;
        c.execute(
            "INSERT INTO clips(hash,content,image,app,created,pinned) VALUES(?,?,?,?,?,?)",
            params![hash, json, image, app, now(), pinned],
        )?;
        c.execute(
            "DELETE FROM clips WHERE pinned=0 AND id NOT IN
             (SELECT id FROM clips WHERE pinned=0 ORDER BY id DESC LIMIT ?)",
            [limit],
        )?;
        Ok(())
    }

    /// Entries, newest first, optionally containing `filter`.
    pub fn clips(&self, filter: &str, limit: u32) -> Result<Vec<Clip>> {
        let c = self.conn.lock();
        let mut q = c.prepare(
            "SELECT id,content,app,created,pinned FROM clips
             WHERE ?1='' OR instr(lower(content),lower(?1))>0
             ORDER BY pinned DESC, id DESC LIMIT ?2",
        )?;
        let rows = q.query_map(params![filter, limit], |r| {
            Ok((
                r.get(0)?,
                r.get::<_, String>(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?;
        rows.map(|row| {
            let (id, content, app, created, pinned) = row?;
            Ok(Clip {
                id,
                content: serde_json::from_str(&content)?,
                app,
                created,
                pinned,
            })
        })
        .collect()
    }

    /// One entry.
    pub fn clip(&self, id: i64) -> Result<ClipContent> {
        let raw: Option<String> = self
            .conn
            .lock()
            .query_row("SELECT content FROM clips WHERE id=?", [id], |r| r.get(0))
            .optional()?;
        let raw = raw.ok_or_else(|| CoreError::Invalid("This clipboard entry is gone.".into()))?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// PNG data of a picture entry.
    pub fn clip_image(&self, id: i64) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .lock()
            .query_row("SELECT image FROM clips WHERE id=?", [id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    /// Pins or unpins an entry.
    pub fn pin_clip(&self, id: i64, pinned: bool) -> Result<()> {
        self.conn
            .lock()
            .execute("UPDATE clips SET pinned=? WHERE id=?", params![pinned, id])?;
        Ok(())
    }

    /// Deletes one entry.
    pub fn delete_clip(&self, id: i64) -> Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM clips WHERE id=?", [id])?;
        Ok(())
    }

    /// Clears the history. Data is overwritten on disk.
    pub fn clear_clips(&self, include_pinned: bool) -> Result<()> {
        let c = self.conn.lock();
        c.execute_batch("PRAGMA secure_delete=ON;")?;
        c.execute("DELETE FROM clips WHERE pinned=0 OR ?", [include_pinned])?;
        c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    // ---- Snippets, shelf, searches, rules ----

    /// All snippets by name.
    pub fn snippets(&self) -> Result<Vec<Snippet>> {
        let c = self.conn.lock();
        let mut q =
            c.prepare("SELECT id,name,keyword,body FROM snippets ORDER BY name COLLATE NOCASE")?;
        let rows = q.query_map([], |r| {
            Ok(Snippet {
                id: r.get(0)?,
                name: r.get(1)?,
                keyword: r.get(2)?,
                body: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Creates (`id` 0) or updates a snippet.
    pub fn save_snippet(&self, s: &Snippet) -> Result<i64> {
        if s.name.trim().is_empty() || s.body.is_empty() {
            return Err(CoreError::Invalid(
                "A snippet needs a name and text.".into(),
            ));
        }
        let c = self.conn.lock();
        c.execute(
            "INSERT OR REPLACE INTO snippets VALUES(NULLIF(?,0),?,?,?)",
            params![s.id, s.name, s.keyword, s.body],
        )?;
        Ok(c.last_insert_rowid())
    }

    /// Deletes a snippet.
    pub fn delete_snippet(&self, id: i64) -> Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM snippets WHERE id=?", [id])?;
        Ok(())
    }

    /// Items on the shelf that still exist, oldest first.
    pub fn shelf(&self) -> Result<Vec<PathBuf>> {
        let c = self.conn.lock();
        let mut q = c.prepare("SELECT path FROM shelf ORDER BY added, path")?;
        let rows = q.query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?;
        let all: Vec<PathBuf> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(all
            .into_iter()
            .filter(|p| std::fs::symlink_metadata(p).is_ok())
            .collect())
    }

    /// Puts items on the shelf. The files stay where they are.
    pub fn shelf_add(&self, paths: &[PathBuf]) -> Result<()> {
        let c = self.conn.lock();
        for p in paths {
            c.execute(
                "INSERT OR IGNORE INTO shelf VALUES(?,?)",
                params![p.to_string_lossy(), now()],
            )?;
        }
        Ok(())
    }

    /// Takes items off the shelf; all of them when `paths` is empty.
    pub fn shelf_remove(&self, paths: &[PathBuf]) -> Result<()> {
        let c = self.conn.lock();
        if paths.is_empty() {
            c.execute("DELETE FROM shelf", [])?;
        }
        for p in paths {
            c.execute("DELETE FROM shelf WHERE path=?", [p.to_string_lossy()])?;
        }
        Ok(())
    }

    /// Saved searches.
    pub fn searches(&self) -> Result<Vec<SavedSearch>> {
        let c = self.conn.lock();
        let mut q =
            c.prepare("SELECT id,name,request FROM searches ORDER BY name COLLATE NOCASE")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)))?;
        rows.map(|r| {
            let (id, name, raw) = r?;
            Ok(SavedSearch {
                id,
                name,
                request: serde_json::from_str(&raw)?,
            })
        })
        .collect()
    }

    /// Creates or updates a saved search.
    pub fn save_search(&self, s: &SavedSearch) -> Result<()> {
        if s.name.trim().is_empty() {
            return Err(CoreError::Invalid("A name is required.".into()));
        }
        self.conn.lock().execute(
            "INSERT OR REPLACE INTO searches VALUES(NULLIF(?,0),?,?)",
            params![s.id, s.name, serde_json::to_string(&s.request)?],
        )?;
        Ok(())
    }

    /// Deletes a saved search.
    pub fn delete_search(&self, id: i64) -> Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM searches WHERE id=?", [id])?;
        Ok(())
    }

    /// Organizing rules.
    pub fn rules(&self) -> Result<Vec<OrganizeRule>> {
        let c = self.conn.lock();
        let mut q = c.prepare("SELECT id,rule FROM rules ORDER BY id")?;
        let rows = q.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))?;
        rows.map(|r| {
            let (id, raw) = r?;
            let mut rule: OrganizeRule = serde_json::from_str(&raw)?;
            rule.id = id;
            Ok(rule)
        })
        .collect()
    }

    /// Creates or updates a rule.
    pub fn save_rule(&self, rule: &OrganizeRule) -> Result<()> {
        rule.validate()?;
        self.conn.lock().execute(
            "INSERT OR REPLACE INTO rules VALUES(NULLIF(?,0),?)",
            params![rule.id, serde_json::to_string(rule)?],
        )?;
        Ok(())
    }

    /// Remembers files, so automatic rules leave them where they are from now on. This
    /// covers files that were there before a rule and moves the user has undone.
    pub fn mark_seen(&self, files: &[(PathBuf, i64)]) -> Result<()> {
        let mut c = self.conn.lock();
        let tx = c.transaction()?;
        for (path, mtime) in files {
            tx.execute(
                "INSERT OR REPLACE INTO auto_seen VALUES(?,?)",
                params![path.to_string_lossy(), mtime],
            )?;
        }
        tx.execute(
            "DELETE FROM auto_seen WHERE rowid<=(SELECT MAX(rowid) FROM auto_seen)-20000",
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// True when an automatic rule must not touch this file.
    pub fn is_seen(&self, path: &Path, mtime: i64) -> Result<bool> {
        Ok(self.conn.lock().query_row(
            "SELECT EXISTS(SELECT 1 FROM auto_seen WHERE path=? AND mtime=?)",
            params![path.to_string_lossy(), mtime],
            |r| r.get(0),
        )?)
    }

    /// Deletes a rule.
    pub fn delete_rule(&self, id: i64) -> Result<()> {
        self.conn
            .lock()
            .execute("DELETE FROM rules WHERE id=?", [id])?;
        Ok(())
    }
}

/// Halves a count every 14 days.
fn decay(count: f64, age: i64) -> f64 {
    count * 0.5f64.powf(age.max(0) as f64 / (14.0 * 86400.0))
}

/// A file used around the same time as another.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TrailItem {
    /// Path.
    pub path: PathBuf,
    /// How many times they were used together.
    pub times: u32,
    /// Shortest time between them, in seconds.
    pub gap: i64,
    /// Last use, Unix seconds.
    pub at: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_deduplicates_trims_and_clears() -> Result<()> {
        let s = Store::in_memory()?;
        let text = |t: &str| ClipContent::Text { text: t.into() };
        for t in ["one", "two", "three", "one"] {
            s.add_clip(&text(t), None, None, 3)?;
        }
        let all = s.clips("", 10)?;
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].content, text("one"));
        s.pin_clip(all[2].id, true)?;
        for t in ["four", "five", "six", "seven"] {
            s.add_clip(&text(t), None, None, 3)?;
        }
        assert_eq!(s.clips("", 10)?.len(), 4, "pinned entries survive trimming");
        assert_eq!(s.clips("SEV", 10)?.len(), 1);
        s.clear_clips(false)?;
        assert_eq!(s.clips("", 10)?.len(), 1);
        s.clear_clips(true)?;
        assert!(s.clips("", 10)?.is_empty());
        Ok(())
    }

    #[test]
    fn trail_finds_files_used_together() -> Result<()> {
        let s = Store::in_memory()?;
        for (p, at) in [
            ("/a", 1000),
            ("/b", 1100),
            ("/c", 9000),
            ("/a", 20000),
            ("/b", 20010),
            ("/d", 20020),
        ] {
            s.record_activity(Path::new(p), at)?;
        }
        let t = s.trail(Path::new("/a"), 600, 10)?;
        let paths: Vec<_> = t
            .iter()
            .map(|i| i.path.to_string_lossy().into_owned())
            .collect();
        assert_eq!(paths, ["/b", "/d"]);
        assert_eq!(t[0].times, 2);
        Ok(())
    }

    #[test]
    fn keeps_searches_snippets_and_shelf() -> Result<()> {
        let s = Store::in_memory()?;
        let request = crate::search::SearchRequest {
            text: "lease modified:<7d".into(),
            ..Default::default()
        };
        s.save_search(&SavedSearch {
            id: 0,
            name: "Leases".into(),
            request,
        })?;
        let saved = s.searches()?;
        assert_eq!(saved[0].request.text, "lease modified:<7d");
        s.delete_search(saved[0].id)?;
        assert!(s.searches()?.is_empty());

        let mut snippet = Snippet {
            id: 0,
            name: "Address".into(),
            keyword: "addr".into(),
            body: "1 Main St".into(),
        };
        snippet.id = s.save_snippet(&snippet)?;
        snippet.body = "2 Main St".into();
        s.save_snippet(&snippet)?;
        let all = s.snippets()?;
        assert_eq!((all.len(), all[0].body.as_str()), (1, "2 Main St"));
        s.delete_snippet(snippet.id)?;
        assert!(s.snippets()?.is_empty());

        let dir = tempfile::tempdir().expect("temporary folder");
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::write(&a, "").expect("file");
        std::fs::write(&b, "").expect("file");
        s.shelf_add(&[a.clone(), b.clone()])?;
        s.shelf_add(std::slice::from_ref(&a))?;
        assert_eq!(s.shelf()?.len(), 2);
        s.shelf_remove(&[a])?;
        assert_eq!(s.shelf()?, std::slice::from_ref(&b));
        // Files deleted elsewhere are not shown.
        std::fs::remove_file(&b).expect("delete");
        assert!(s.shelf()?.is_empty());
        s.shelf_remove(&[])?;
        assert!(s.shelf()?.is_empty());
        Ok(())
    }

    #[test]
    fn settings_survive_missing_fields() -> Result<()> {
        let s = Store::in_memory()?;
        s.set("settings", &serde_json::json!({"onboarded": true}))?;
        let got = s.settings()?;
        assert!(got.onboarded);
        assert_eq!(got.hotkey, "Command+Space");
        Ok(())
    }
}
