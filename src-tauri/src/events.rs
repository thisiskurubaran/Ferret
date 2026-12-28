//! Events sent to the interface.

use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};
use ts_rs::TS;

/// Progress of a running command.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TaskProgress {
    /// Name the interface gave the task.
    pub task: String,
    /// Values.
    pub progress: ferret_core::task::Progress,
}

/// A piece of an AI answer.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AnswerPart {
    /// Name the interface gave the task.
    pub task: String,
    /// Text to append.
    pub text: String,
}

/// Asks the main window to show a page.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Navigate {
    /// Page name.
    pub page: String,
    /// Folder to show.
    pub folder: Option<PathBuf>,
    /// Items to select.
    pub select: Vec<PathBuf>,
}

pub fn send<T: Serialize + Clone>(app: &AppHandle, name: &str, payload: T) {
    if let Err(e) = app.emit(name, payload) {
        tracing::warn!(error = %e, name, "event was not sent");
    }
}
