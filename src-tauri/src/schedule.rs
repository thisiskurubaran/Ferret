//! Work that starts by itself: automatic organizing rules and the weekly cleanup reminder.
//! Rules only move files the way the user approved, and every move can be undone. The
//! reminder only looks.

use crate::commands::cleanup;
use crate::error::UiResult;
use crate::events;
use crate::state::AppState;
use ferret_core::files::now;
use ferret_core::index::FolderWatcher;
use ferret_core::ops::{ClashPolicy, Confirmation, OpRequest};
use ferret_core::organize;
use ferret_core::task::Ctl;
use ferret_macos::notify;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use tauri::{AppHandle, Manager};
use ts_rs::TS;

const REMINDER: &str = "cleanup_reminder";
const WEEK: i64 = 7 * 86400;
/// Less is not worth interrupting anyone.
const WORTH_IT: u64 = 1 << 30;

/// The latest look at what could be cleaned up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Reminder {
    /// When, in Unix seconds.
    pub at: i64,
    /// Bytes the suggested items take.
    pub bytes: u64,
}

/// Files an automatic rule moved.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Organized {
    /// Batch to undo.
    pub batch: Option<i64>,
    /// Files moved.
    pub done: u32,
    /// Files that could not be moved.
    pub failed: u32,
}

/// Handle to the background thread.
#[derive(Default)]
pub struct Schedule {
    wake: Mutex<Option<Sender<()>>>,
    folders: Mutex<Option<FolderWatcher>>,
}

/// Starts the background thread.
pub fn start(app: &AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel();
    *app.state::<AppState>().schedule.wake.lock() = Some(tx);
    let handle = app.clone();
    std::thread::spawn(move || run(&handle, &rx));
    rules_changed(app);
}

/// Looks again now, for example after settings changed.
pub fn wake(app: &AppHandle) {
    if let Some(tx) = app.state::<AppState>().schedule.wake.lock().as_ref() {
        let _ = tx.send(());
    }
}

/// Follows the folders of the automatic rules.
pub fn rules_changed(app: &AppHandle) {
    let state = app.state::<AppState>();
    let folders: HashSet<PathBuf> = match organize::automatic(&state.store) {
        Ok(rules) => rules.into_iter().map(|r| r.folder).collect(),
        Err(e) => {
            tracing::warn!(error = %e, "automatic rules could not be read");
            return;
        }
    };
    let mut slot = state.schedule.folders.lock();
    if slot.is_none() && !folders.is_empty() {
        let app = app.clone();
        match FolderWatcher::new(move |_| wake(&app)) {
            Ok(w) => *slot = Some(w),
            Err(e) => tracing::warn!(error = %e, "folders of rules are not watched"),
        }
    }
    if let Some(w) = slot.as_mut() {
        w.set(folders);
    }
    drop(slot);
    wake(app);
}

fn run(app: &AppHandle, rx: &Receiver<()>) {
    let mut wait = Duration::from_secs(20);
    loop {
        match rx.recv_timeout(wait) {
            // One look is enough for everything that arrived together.
            Ok(()) => while rx.try_recv().is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let unsettled = organize_new(app).unwrap_or_else(|e| {
            tracing::warn!(message = e.message, "automatic organizing failed");
            false
        });
        if let Err(e) = remind(app) {
            tracing::warn!(message = e.message, "cleanup reminder failed");
        }
        // Rules by age need no change on the disk to apply.
        wait = Duration::from_secs(if unsettled { 4 } else { 30 * 60 });
    }
}

/// Runs the automatic rules on files that arrived. True when some are still being written.
fn organize_new(app: &AppHandle) -> UiResult<bool> {
    let state = app.state::<AppState>();
    let found = organize::arrivals(&state.store)?;
    if found.moves.is_empty() {
        return Ok(found.unsettled);
    }
    // First, so that a file the user puts back stays where it is.
    organize::leave_alone(&state.store, &found.moves)?;
    let ctl = Ctl::default();
    let moves = found.moves;
    let plan = state.engine.plan(OpRequest::Organize { moves }, &ctl)?;
    let answer = Confirmation {
        default_policy: ClashPolicy::KeepBoth,
        ..Confirmation::default()
    };
    let out = state.engine.execute(&plan.id, &answer, &ctl)?;
    events::send(app, "history-changed", ());
    events::send(
        app,
        "organized",
        Organized {
            batch: out.batch,
            done: out.done,
            failed: out.failed.len() as u32,
        },
    );
    Ok(found.unsettled)
}

fn due(last: Option<&Reminder>, now: i64) -> bool {
    // A clock that was set back must not stop the reminders.
    last.is_none_or(|r| now - r.at >= WEEK || r.at > now)
}

fn remind(app: &AppHandle) -> UiResult<()> {
    let state = app.state::<AppState>();
    if !state.settings()?.cleanup_reminders || !due(last(&state)?.as_ref(), now()) {
        return Ok(());
    }
    let items = cleanup::junk(&state, vec![], &Ctl::default())?;
    let bytes = items
        .iter()
        .filter(|c| c.suggestion.suggested)
        .map(|c| c.bytes)
        .sum();
    state.store.set(REMINDER, &Reminder { at: now(), bytes })?;
    events::send(app, "reminder-changed", ());
    if bytes >= WORTH_IT {
        notify::show(
            "cleanup",
            &format!("{} can go", gigabytes(bytes)),
            "Ferret found caches and other files that come back by themselves. Nothing was removed.",
        )?;
    }
    Ok(())
}

/// The latest look, if there was one.
pub fn last(state: &AppState) -> UiResult<Option<Reminder>> {
    Ok(state.store.get(REMINDER)?)
}

fn gigabytes(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    if gb < 10.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{gb:.0} GB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reminds_once_a_week() {
        let at = |at| Some(Reminder { at, bytes: 0 });
        let now = 100 * WEEK;
        assert!(due(None, now));
        assert!(!due(at(now - WEEK + 60).as_ref(), now));
        assert!(due(at(now - WEEK).as_ref(), now));
        assert!(due(at(now + 60).as_ref(), now));
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(gigabytes(6_240_000_000), "6.2 GB");
        assert_eq!(gigabytes(61_900_000_000), "62 GB");
    }
}
