//! File operations: preview, confirm, undo.

use crate::error::{UiError, UiResult};
use crate::events;
use crate::state::AppState;
use ferret_core::journal::{Batch, Step};
use ferret_core::ops::{self, Confirmation, OpRequest, Outcome, Plan, RenameSpec};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use tauri::{AppHandle, State};

/// Describes what a request would do. Changes nothing.
#[tauri::command(async)]
pub fn op_plan(
    app: AppHandle,
    state: State<'_, AppState>,
    request: OpRequest,
    task: String,
) -> UiResult<Plan> {
    state.task(&app, task, |ctl| Ok(state.engine.plan(request, ctl)?))
}

/// Runs a plan the user confirmed.
#[tauri::command(async)]
pub fn op_execute(
    app: AppHandle,
    state: State<'_, AppState>,
    plan: String,
    confirmation: Confirmation,
    task: String,
) -> UiResult<Outcome> {
    let out = state.task(&app, task, |ctl| {
        Ok(state.engine.execute(&plan, &confirmation, ctl)?)
    })?;
    state.map_stale.store(true, Relaxed);
    events::send(&app, "history-changed", ());
    Ok(out)
}

#[tauri::command(async)]
pub fn op_discard(state: State<'_, AppState>, plan: String) {
    state.engine.discard(&plan);
}

/// Reverses one batch, or the latest that can be reversed.
#[tauri::command(async)]
pub fn op_undo(
    app: AppHandle,
    state: State<'_, AppState>,
    batch: Option<i64>,
    task: String,
) -> UiResult<Outcome> {
    let batch = match batch {
        Some(b) => b,
        None => {
            state
                .engine
                .journal()
                .last_undoable()?
                .ok_or_else(|| UiError::new("invalid", "There is nothing to undo."))?
                .id
        }
    };
    let out = state.task(&app, task, |ctl| Ok(state.engine.undo(batch, ctl)?))?;
    state.map_stale.store(true, Relaxed);
    events::send(&app, "history-changed", ());
    Ok(out)
}

#[tauri::command(async)]
pub fn op_history(state: State<'_, AppState>) -> UiResult<Vec<Batch>> {
    Ok(state.engine.journal().recent(200)?)
}

#[tauri::command(async)]
pub fn op_steps(state: State<'_, AppState>, batch: i64) -> UiResult<Vec<Step>> {
    Ok(state.engine.journal().steps(batch)?)
}

#[tauri::command(async)]
pub fn preview_rename(paths: Vec<PathBuf>, spec: RenameSpec) -> UiResult<Vec<PathBuf>> {
    Ok(ops::preview_rename(&paths, &spec)?)
}

#[tauri::command(async)]
pub fn cancel_task(state: State<'_, AppState>, task: String) {
    state.cancel(&task);
}
