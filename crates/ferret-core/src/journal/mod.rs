//! Durable record of every change Ferret makes, used for undo and crash recovery.

use crate::Result;
use crate::files::now;
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// What a journal step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Action {
    /// Copied `src` to `dst`.
    Copy,
    /// Moved or renamed `src` to `dst`.
    Move,
    /// Created folder `dst`.
    CreateFolder,
    /// Wrote archive `dst`.
    Compress,
    /// Unpacked archive `src` into folder `dst`.
    Extract,
    /// Moved `src` to the Trash at `dst`.
    Trash,
    /// Changed tags of `src`; the old tags are in `meta`.
    SetTags,
    /// Wrote converted file `dst`.
    Convert,
    /// Removed the local copy of `src`; the file stays in iCloud.
    Evict,
    /// Deleted `src` from the Trash for good.
    Delete,
    /// Wrote alias `dst` that leads to `src`.
    MakeAlias,
    /// Created file `dst`, from template `src` if there is one.
    CreateFile,
    /// Changed who may read or change `src`; the old permissions are in `meta`.
    SetAccess,
}

/// Progress of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum StepState {
    /// Started. After a crash this means the outcome must be checked.
    Running,
    /// Verified copy is in place; the source of a cross-volume move remains.
    Placed,
    /// Finished.
    Done,
    /// Failed and cleaned up.
    Failed,
    /// Reversed.
    Undone,
    /// Was in the Trash and has been deleted from there, so it cannot be put back.
    Gone,
}

/// Progress of a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BatchState {
    /// In progress, or the app stopped while it was.
    Running,
    /// All steps finished.
    Done,
    /// Some steps failed.
    Partial,
    /// Stopped by the user.
    Cancelled,
    /// The app stopped during the batch; recovery made it consistent.
    Interrupted,
    /// Reversed.
    Undone,
    /// Reversed except for items that had changed.
    PartlyUndone,
}

/// A user-visible change made of one or more steps.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Batch {
    /// Identifier.
    pub id: i64,
    /// Description, for example “Move 3 items”.
    pub title: String,
    /// Start time, Unix seconds.
    pub created: i64,
    /// State.
    pub state: BatchState,
    /// Number of steps recorded.
    pub steps: u32,
    /// True when undo makes sense.
    pub can_undo: bool,
}

/// One recorded change.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Step {
    /// Identifier.
    pub id: i64,
    /// What happened.
    pub action: Action,
    /// Original path.
    pub src: Option<PathBuf>,
    /// Resulting path.
    pub dst: Option<PathBuf>,
    /// Temporary path used while copying.
    pub partial: Option<PathBuf>,
    /// State.
    pub state: StepState,
    /// Action-specific JSON.
    pub meta: Option<String>,
    /// Failure message.
    pub error: Option<String>,
}

/// The journal database. Writes are synced to disk before the change they describe.
pub struct Journal {
    conn: Mutex<Connection>,
}

fn enc<T: Serialize>(v: T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn dec<T: for<'a> Deserialize<'a>>(s: String, fallback: T) -> T {
    serde_json::from_value(serde_json::Value::String(s)).unwrap_or(fallback)
}

fn text(p: Option<&Path>) -> Option<String> {
    p.map(|p| p.to_string_lossy().into_owned())
}

impl Journal {
    /// Opens or creates the journal.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON;
             PRAGMA fullfsync=ON;
             CREATE TABLE IF NOT EXISTS batches(
               id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL,
               created INTEGER NOT NULL, state TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS steps(
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               batch INTEGER NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
               action TEXT NOT NULL, src TEXT, dst TEXT, partial TEXT,
               state TEXT NOT NULL, meta TEXT, error TEXT);
             CREATE INDEX IF NOT EXISTS steps_batch ON steps(batch);
             CREATE INDEX IF NOT EXISTS steps_dst ON steps(dst);",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Starts a batch.
    pub fn begin(&self, title: &str) -> Result<i64> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO batches(title,created,state) VALUES(?,?,?)",
            params![title, now(), enc(BatchState::Running)],
        )?;
        Ok(c.last_insert_rowid())
    }

    /// Records that a step is about to run.
    pub fn start_step(
        &self,
        batch: i64,
        action: Action,
        src: Option<&Path>,
        dst: Option<&Path>,
        partial: Option<&Path>,
        meta: Option<&str>,
    ) -> Result<i64> {
        let c = self.conn.lock();
        c.execute(
            "INSERT INTO steps(batch,action,src,dst,partial,state,meta) VALUES(?,?,?,?,?,?,?)",
            params![
                batch,
                enc(action),
                text(src),
                text(dst),
                text(partial),
                enc(StepState::Running),
                meta
            ],
        )?;
        Ok(c.last_insert_rowid())
    }

    /// Updates a step's state.
    pub fn set_step(&self, step: i64, state: StepState, error: Option<&str>) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE steps SET state=?, error=? WHERE id=?",
            params![enc(state), error, step],
        )?;
        Ok(())
    }

    /// Records where a step's result ended up, with optional metadata.
    pub fn set_result(&self, step: i64, dst: Option<&Path>, meta: Option<&str>) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE steps SET dst=COALESCE(?,dst), meta=COALESCE(?,meta) WHERE id=?",
            params![text(dst), meta, step],
        )?;
        Ok(())
    }

    /// Records that `path` was deleted from the Trash, also for the step that put it there.
    pub fn set_deleted(&self, step: i64, path: &Path) -> Result<()> {
        let mut c = self.conn.lock();
        let t = c.transaction()?;
        t.execute(
            "UPDATE steps SET state=? WHERE id=?",
            params![enc(StepState::Done), step],
        )?;
        t.execute(
            "UPDATE steps SET state=? WHERE action=? AND dst=? AND state=?",
            params![
                enc(StepState::Gone),
                enc(Action::Trash),
                text(Some(path)),
                enc(StepState::Done)
            ],
        )?;
        Ok(t.commit()?)
    }

    /// Where the item that is now at `path` in the Trash was before. `inode` tells it from
    /// another one that got the same name later.
    pub fn trashed_from(&self, path: &Path, inode: u64) -> Result<Option<PathBuf>> {
        let c = self.conn.lock();
        let found: Option<(Option<String>, Option<String>)> = c
            .query_row(
                "SELECT src,meta FROM steps WHERE dst=? AND action=? AND state IN ('done','undone')
                 ORDER BY id DESC LIMIT 1",
                params![text(Some(path)), enc(Action::Trash)],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(found.and_then(|(src, meta)| {
            // Older versions of Ferret did not note the inode.
            let same = meta.is_none_or(|m| m == inode.to_string());
            src.filter(|_| same).map(PathBuf::from)
        }))
    }

    /// Records that the item at `path` left the Trash, so that undoing the step that put it
    /// there has nothing to do any more.
    pub fn set_returned(&self, path: &Path) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE steps SET state=? WHERE dst=? AND action=? AND state=?",
            params![
                enc(StepState::Undone),
                text(Some(path)),
                enc(Action::Trash),
                enc(StepState::Done)
            ],
        )?;
        Ok(())
    }

    /// Updates a batch's state.
    pub fn set_batch(&self, batch: i64, state: BatchState) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE batches SET state=? WHERE id=?",
            params![enc(state), batch],
        )?;
        Ok(())
    }

    fn row_to_batch(r: &rusqlite::Row<'_>) -> rusqlite::Result<Batch> {
        let state = dec(r.get(3)?, BatchState::Interrupted);
        let undoable: u32 = r.get(5)?;
        Ok(Batch {
            id: r.get(0)?,
            title: r.get(1)?,
            created: r.get(2)?,
            state,
            steps: r.get(4)?,
            can_undo: undoable > 0 && state != BatchState::Running,
        })
    }

    const BATCH_SQL: &'static str = "SELECT b.id,b.title,b.created,b.state,
        (SELECT COUNT(*) FROM steps s WHERE s.batch=b.id),
        (SELECT COUNT(*) FROM steps s WHERE s.batch=b.id AND s.state IN ('done','placed')
          AND s.action<>'delete')
        FROM batches b";

    /// Most recent batches first.
    pub fn recent(&self, limit: u32) -> Result<Vec<Batch>> {
        let c = self.conn.lock();
        let mut q = c.prepare(&format!("{} ORDER BY b.id DESC LIMIT ?", Self::BATCH_SQL))?;
        let rows = q.query_map([limit], Self::row_to_batch)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One batch.
    pub fn batch(&self, id: i64) -> Result<Option<Batch>> {
        let c = self.conn.lock();
        Ok(c.query_row(
            &format!("{} WHERE b.id=?", Self::BATCH_SQL),
            [id],
            Self::row_to_batch,
        )
        .optional()?)
    }

    /// The newest batch that can still be undone.
    pub fn last_undoable(&self) -> Result<Option<Batch>> {
        Ok(self.recent(50)?.into_iter().find(|b| b.can_undo))
    }

    /// Steps of a batch in the order they ran.
    pub fn steps(&self, batch: i64) -> Result<Vec<Step>> {
        let c = self.conn.lock();
        let mut q = c.prepare(
            "SELECT id,action,src,dst,partial,state,meta,error FROM steps WHERE batch=? ORDER BY id",
        )?;
        let rows = q.query_map([batch], |r| {
            let path = |i| -> rusqlite::Result<Option<PathBuf>> {
                Ok(r.get::<_, Option<String>>(i)?.map(PathBuf::from))
            };
            Ok(Step {
                id: r.get(0)?,
                action: dec(r.get(1)?, Action::Move),
                src: path(2)?,
                dst: path(3)?,
                partial: path(4)?,
                state: dec(r.get(5)?, StepState::Failed),
                meta: r.get(6)?,
                error: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Batches that were running when the app stopped.
    pub fn unfinished(&self) -> Result<Vec<i64>> {
        let c = self.conn.lock();
        let mut q = c.prepare("SELECT id FROM batches WHERE state='running'")?;
        let rows = q.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Forgets finished batches older than `before` (Unix seconds).
    pub fn prune(&self, before: i64) -> Result<usize> {
        Ok(self.conn.lock().execute(
            "DELETE FROM batches WHERE created<? AND state<>'running'",
            [before],
        )?)
    }
}
