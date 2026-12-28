//! Settings, permissions and system integration.

use crate::error::{UiError, UiResult};
use crate::state::{AppState, on_main, update_index};
use crate::windows;
use ferret_core::store::Settings;
use ferret_macos::login::{self, LoginState};
use ferret_macos::system::SETTINGS_PANES;
use ferret_macos::{accessibility, finder, workspace};
use serde::Serialize;
use tauri::{AppHandle, State};
use ts_rs::TS;

const FINDER_BEFORE: &str = "file_viewer_before";

/// State of macOS features Ferret works with.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SystemState {
    /// Accessibility access is allowed.
    pub accessibility: bool,
    /// Files of protected places can be read.
    pub full_disk_access: bool,
    /// Spotlight still uses ⌘Space.
    pub spotlight_shortcut: bool,
    /// Opening at login.
    pub login: LoginState,
    /// Ferret shows files when apps say "Reveal in Finder".
    pub file_viewer: bool,
    /// App version.
    pub version: &'static str,
}

#[tauri::command(async)]
pub fn get_settings(state: State<'_, AppState>) -> UiResult<Settings> {
    state.settings()
}

/// Saves settings and applies what changed. A shortcut that does not work is not saved.
#[tauri::command(async)]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> UiResult<()> {
    let old = state.settings()?;
    // Reports wrong exclusion patterns before anything is saved.
    ferret_core::index::Scope::new(&settings)?;
    if (settings.hotkey != old.hotkey || settings.snapping != old.snapping)
        && let Err(e) = windows::apply_shortcuts(&app, &settings)
    {
        let _ = windows::apply_shortcuts(&app, &old);
        return Err(e);
    }
    let reminders_on = settings.cleanup_reminders && !old.cleanup_reminders;
    if reminders_on && !ferret_macos::notify::request()? {
        return Err(UiError::new(
            "notifications",
            "macOS does not let Ferret show notifications. Allow them in System Settings under Notifications.",
        ));
    }
    state.store.save_settings(&settings)?;
    if reminders_on {
        crate::schedule::wake(&app);
    }
    let index_changed = settings.roots != old.roots
        || settings.exclusions != old.exclusions
        || settings.index_contents != old.index_contents
        || settings.ocr != old.ocr
        || settings.skip_generated != old.skip_generated
        || settings.onboarded != old.onboarded
        || settings.ai_enabled != old.ai_enabled
        || settings.ai_embedding_model != old.ai_embedding_model;
    if index_changed {
        update_index(&app);
    }
    crate::events::send(&app, "settings-changed", settings);
    Ok(())
}

#[tauri::command(async)]
pub fn system_state() -> UiResult<SystemState> {
    Ok(SystemState {
        accessibility: accessibility::is_trusted(),
        // This file exists on every Mac and is readable only with Full Disk Access.
        full_disk_access: std::fs::File::open("/Library/Application Support/com.apple.TCC/TCC.db")
            .is_ok(),
        spotlight_shortcut: finder::spotlight_uses_command_space(),
        login: login::state(),
        file_viewer: finder::file_viewer()?.as_deref() == Some(crate::BUNDLE_ID),
        version: env!("CARGO_PKG_VERSION"),
    })
}

/// Shows macOS's own permission prompt. Called when the user turns on a feature.
#[tauri::command(async)]
pub fn request_accessibility(app: AppHandle) -> UiResult<bool> {
    on_main(&app, accessibility::request)
}

#[tauri::command(async)]
pub fn set_login(enabled: bool) -> UiResult<LoginState> {
    Ok(login::set(enabled)?)
}

/// Makes Ferret the file viewer, or puts back what was set before.
#[tauri::command(async)]
pub fn set_file_viewer(state: State<'_, AppState>, enabled: bool) -> UiResult<()> {
    let current = finder::file_viewer()?;
    if enabled {
        if current.as_deref() != Some(crate::BUNDLE_ID) {
            state.store.set(FINDER_BEFORE, &current)?;
        }
        finder::set_file_viewer(Some(crate::BUNDLE_ID))?;
    } else if current.as_deref() == Some(crate::BUNDLE_ID) {
        let before: Option<Option<String>> = state.store.get(FINDER_BEFORE)?;
        finder::set_file_viewer(before.flatten().as_deref())?;
    }
    Ok(())
}

/// Opens a page of System Settings by the name used in the launcher.
#[tauri::command(async)]
pub fn open_settings_pane(name: String) -> UiResult<()> {
    let pane = SETTINGS_PANES
        .iter()
        .find(|p| p.name == name)
        .ok_or_else(|| UiError::new("invalid", "This settings page is not known."))?;
    Ok(workspace::open_link(pane.url)?)
}

/// Opens Ferret again. macOS applies Full Disk Access only to apps started after it was allowed.
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    app.request_restart();
}

#[tauri::command(async)]
pub fn open_website(page: String) -> UiResult<()> {
    let link = match page.as_str() {
        "ollama" => "https://ollama.com/download/mac",
        "clamav" => "https://docs.clamav.net/manual/Installing.html",
        _ => return Err(UiError::new("invalid", "This page is not known.")),
    };
    Ok(workspace::open_link(link)?)
}

/// Clears usage counts and recent trails.
#[tauri::command(async)]
pub fn clear_activity(state: State<'_, AppState>) -> UiResult<()> {
    Ok(state.store.clear_activity()?)
}
