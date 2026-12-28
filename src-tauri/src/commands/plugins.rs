//! Plugins.

use crate::error::UiResult;
use crate::state::{AppState, expand};
use ferret_plugins::{Manifest, PluginOutput, PluginState};
use tauri::State;

#[tauri::command(async)]
pub fn plugins(state: State<'_, AppState>) -> UiResult<Vec<PluginState>> {
    Ok(state.plugins.list()?)
}

/// Copies a plugin folder into Ferret. It stays off until it is approved.
#[tauri::command(async)]
pub fn install_plugin(state: State<'_, AppState>, folder: String) -> UiResult<Manifest> {
    Ok(state.plugins.install(&expand(&state.home, folder.trim()))?)
}

#[tauri::command(async)]
pub fn approve_plugin(state: State<'_, AppState>, id: String, approved: bool) -> UiResult<()> {
    Ok(state.plugins.approve(&id, approved)?)
}

#[tauri::command(async)]
pub fn uninstall_plugin(state: State<'_, AppState>, id: String) -> UiResult<()> {
    Ok(state.plugins.uninstall(&id)?)
}

#[tauri::command(async)]
pub fn run_plugin(
    state: State<'_, AppState>,
    id: String,
    command: String,
    input: String,
) -> UiResult<PluginOutput> {
    Ok(state.plugins.run(&id, &command, &input)?)
}
