//! Search, the index, trails and organizing.

use crate::error::UiResult;
use crate::state::{AppState, update_index};
use ferret_core::index::IndexStatus;
use ferret_core::organize::{self, OrganizeRule, Suggestion};
use ferret_core::search::{self, Hit, SearchRequest};
use ferret_core::store::{SavedSearch, TrailItem};
use std::path::PathBuf;
use tauri::{AppHandle, State};

#[tauri::command(async)]
pub fn search_files(state: State<'_, AppState>, request: SearchRequest) -> UiResult<Vec<Hit>> {
    Ok(search::search(
        &state.index,
        &request,
        &state.store.usage()?,
    )?)
}

#[tauri::command(async)]
pub fn index_status(state: State<'_, AppState>) -> UiResult<IndexStatus> {
    Ok(state.index.status()?)
}

#[tauri::command(async)]
pub fn index_update(app: AppHandle, state: State<'_, AppState>) -> UiResult<()> {
    state.index.look_again()?;
    update_index(&app);
    Ok(())
}

/// Deletes the index and builds it again.
#[tauri::command(async)]
pub fn index_rebuild(app: AppHandle, state: State<'_, AppState>) -> UiResult<()> {
    state.index.clear()?;
    update_index(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn saved_searches(state: State<'_, AppState>) -> UiResult<Vec<SavedSearch>> {
    Ok(state.store.searches()?)
}

#[tauri::command(async)]
pub fn save_search(state: State<'_, AppState>, search: SavedSearch) -> UiResult<()> {
    Ok(state.store.save_search(&search)?)
}

#[tauri::command(async)]
pub fn delete_search(state: State<'_, AppState>, id: i64) -> UiResult<()> {
    Ok(state.store.delete_search(id)?)
}

/// Files used around the same time as `path`.
#[tauri::command(async)]
pub fn trail(state: State<'_, AppState>, path: PathBuf) -> UiResult<Vec<TrailItem>> {
    let mut items = state.store.trail(&path, 30 * 60, 60)?;
    items.retain(|i| i.path.exists());
    Ok(items)
}

#[tauri::command(async)]
pub fn organize_rules(state: State<'_, AppState>) -> UiResult<Vec<OrganizeRule>> {
    Ok(state.store.rules()?)
}

#[tauri::command(async)]
pub fn save_organize_rule(
    app: AppHandle,
    state: State<'_, AppState>,
    rule: OrganizeRule,
) -> UiResult<()> {
    rule.validate()?;
    if rule.enabled && rule.automatic {
        // An automatic rule is for files that arrive from now on.
        let present = organize::evaluate(std::slice::from_ref(&rule))?;
        organize::leave_alone(&state.store, &present)?;
    }
    state.store.save_rule(&rule)?;
    crate::schedule::rules_changed(&app);
    Ok(())
}

#[tauri::command(async)]
pub fn delete_organize_rule(app: AppHandle, state: State<'_, AppState>, id: i64) -> UiResult<()> {
    state.store.delete_rule(id)?;
    crate::schedule::rules_changed(&app);
    Ok(())
}

/// Moves the enabled rules would make, for preview.
#[tauri::command(async)]
pub fn organize_moves(state: State<'_, AppState>) -> UiResult<Vec<ferret_core::ops::MovePair>> {
    Ok(organize::evaluate(&state.store.rules()?)?)
}

#[tauri::command(async)]
pub fn organize_suggestions(folder: PathBuf) -> UiResult<Vec<Suggestion>> {
    Ok(organize::suggest(&folder)?)
}
