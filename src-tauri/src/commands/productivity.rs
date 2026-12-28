//! Clipboard history, snippets, shelf and window snapping.

use crate::error::{UiError, UiResult};
use crate::state::{AppState, on_main};
use crate::windows;
use ferret_core::store::{Clip, ClipContent, Snippet};
use ferret_macos::pasteboard::{self, Content};
use ferret_macos::windows::Snap;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, State};

#[tauri::command(async)]
pub fn clips(state: State<'_, AppState>, filter: String) -> UiResult<Vec<Clip>> {
    Ok(state.store.clips(&filter, 1000)?)
}

/// Copies an entry; `paste` also types it into the app that was in front.
#[tauri::command(async)]
pub fn use_clip(app: AppHandle, state: State<'_, AppState>, id: i64, paste: bool) -> UiResult<()> {
    let content = match state.store.clip(id)? {
        ClipContent::Text { text } => Content::Text(text),
        ClipContent::Files { paths } => Content::Files(paths),
        ClipContent::Image { .. } => Content::Image(
            state
                .store
                .clip_image(id)?
                .ok_or_else(|| UiError::new("invalid", "This clipboard entry is gone."))?,
        ),
    };
    pasteboard::write(&content);
    if paste {
        paste_into_previous(&app)
    } else {
        Ok(())
    }
}

/// Gives the previous app the focus back, then presses ⌘V.
pub fn paste_into_previous(app: &AppHandle) -> UiResult<()> {
    let handle = app.clone();
    on_main(app, move || windows::hide_launcher(&handle, true))?;
    std::thread::sleep(Duration::from_millis(150));
    Ok(ferret_macos::accessibility::paste()?)
}

#[tauri::command(async)]
pub fn pin_clip(state: State<'_, AppState>, id: i64, pinned: bool) -> UiResult<()> {
    Ok(state.store.pin_clip(id, pinned)?)
}

#[tauri::command(async)]
pub fn delete_clip(state: State<'_, AppState>, id: i64) -> UiResult<()> {
    Ok(state.store.delete_clip(id)?)
}

#[tauri::command(async)]
pub fn clear_clips(state: State<'_, AppState>, include_pinned: bool) -> UiResult<()> {
    Ok(state.store.clear_clips(include_pinned)?)
}

#[tauri::command(async)]
pub fn snippets(state: State<'_, AppState>) -> UiResult<Vec<Snippet>> {
    Ok(state.store.snippets()?)
}

#[tauri::command(async)]
pub fn save_snippet(state: State<'_, AppState>, snippet: Snippet) -> UiResult<i64> {
    Ok(state.store.save_snippet(&snippet)?)
}

#[tauri::command(async)]
pub fn delete_snippet(state: State<'_, AppState>, id: i64) -> UiResult<()> {
    Ok(state.store.delete_snippet(id)?)
}

#[tauri::command(async)]
pub fn shelf(state: State<'_, AppState>) -> UiResult<Vec<ferret_core::files::Entry>> {
    Ok(state
        .store
        .shelf()?
        .iter()
        .filter_map(|p| ferret_core::files::Entry::read(p).ok())
        .collect())
}

#[tauri::command(async)]
pub fn shelf_add(state: State<'_, AppState>, paths: Vec<PathBuf>) -> UiResult<()> {
    Ok(state.store.shelf_add(&paths)?)
}

/// Takes items off the shelf; an empty list clears it. Files are not changed.
#[tauri::command(async)]
pub fn shelf_remove(state: State<'_, AppState>, paths: Vec<PathBuf>) -> UiResult<()> {
    Ok(state.store.shelf_remove(&paths)?)
}

/// Moves the window of the app that was in front.
pub fn snap_window(app: AppHandle, snap: Snap) -> UiResult<()> {
    let handle = app.clone();
    on_main(&app, move || windows::hide_launcher(&handle, true))?;
    std::thread::sleep(Duration::from_millis(150));
    Ok(on_main(&app, move || ferret_macos::windows::snap(snap))??)
}
