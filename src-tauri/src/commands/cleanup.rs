//! Scanners. Removing anything goes through `op_plan` and `op_execute`.

use crate::error::{UiError, UiResult};
use crate::schedule::Reminder;
use crate::state::AppState;
use ferret_clean::login_items::{self, LoginItem};
use ferret_clean::malware::{self, ScanReport};
use ferret_clean::monitor::{Monitor, Reading};
use ferret_clean::rules;
use ferret_clean::scanners::{
    self, Candidate, DiskMap, DuplicateGroup, LargeFile, Look, MapView, SimilarGroup,
};
use ferret_clean::suggest::Suggestion;
use ferret_clean::uninstaller::{self, InstalledApp, Leftover};
use ferret_core::platform::{CloudState, Platform};
use ferret_core::task::Ctl;
use ferret_macos::host::MacHost;
use ferret_macos::platform::MacPlatform;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};

/// Folders to look in: the user's choice, or the usual personal folders.
fn folders(state: &AppState, chosen: Vec<PathBuf>) -> UiResult<Vec<PathBuf>> {
    if !chosen.is_empty() {
        return Ok(chosen);
    }
    let roots = state.settings()?.roots;
    if !roots.is_empty() {
        return Ok(roots);
    }
    Ok([
        "Desktop",
        "Documents",
        "Downloads",
        "Movies",
        "Music",
        "Pictures",
    ]
    .iter()
    .map(|d| state.home.join(d))
    .filter(|p| p.exists())
    .collect())
}

#[tauri::command(async)]
pub fn scan_junk(
    app: AppHandle,
    state: State<'_, AppState>,
    projects: Vec<PathBuf>,
    task: String,
) -> UiResult<Vec<Candidate>> {
    state.task(&app, task, |ctl| junk(&state, projects, ctl))
}

/// Finds junk in the home folder and in projects below `projects`.
pub fn junk(state: &AppState, projects: Vec<PathBuf>, ctl: &Ctl) -> UiResult<Vec<Candidate>> {
    Ok(scanners::junk(
        &rules::builtin()?,
        &state.home,
        &folders(state, projects)?,
        &uninstaller::running_apps(),
        ctl,
    )?)
}

/// What the weekly look found last, if reminders are on and it ran.
#[tauri::command(async)]
pub fn last_reminder(state: State<'_, AppState>) -> UiResult<Option<Reminder>> {
    crate::schedule::last(&state)
}

/// Measures a disk or folder and shows its top level.
#[tauri::command(async)]
pub fn map_disk(
    app: AppHandle,
    state: State<'_, AppState>,
    root: PathBuf,
    task: String,
) -> UiResult<MapView> {
    let mut map = state.task(&app, task, |ctl| Ok(DiskMap::new(&root, &MacHost, ctl)?))?;
    let top = map.view(&root);
    keep_map(&state, map);
    top.ok_or_else(|| UiError::new("invalid", "This folder cannot be shown."))
}

fn map_file(state: &AppState) -> PathBuf {
    state.data.join("map.json")
}

/// Keeps the map for later, also after Ferret was closed.
fn keep_map(state: &AppState, map: DiskMap) {
    if let Err(e) = map.save(&map_file(state)) {
        tracing::warn!(error = %e, "the disk map was not saved");
    }
    *state.map.lock() = Some(map);
}

/// The latest map as it was left, or nothing when none was made yet.
#[tauri::command(async)]
pub fn map_saved(state: State<'_, AppState>) -> Option<MapView> {
    let mut map = state.map.lock();
    if map.is_none() {
        *map = DiskMap::load(&map_file(&state));
    }
    map.as_mut()?.last_view()
}

/// Brings the latest map up to date by measuring only what changed. Nothing when macOS
/// cannot say what that is.
#[tauri::command(async)]
pub fn map_refresh(
    app: AppHandle,
    state: State<'_, AppState>,
    task: String,
) -> UiResult<Option<MapView>> {
    // A copy, so that the map can be used in the meantime.
    let Some(old) = state.map.lock().clone() else {
        return Ok(None);
    };
    let fresh = state.task(&app, task, |ctl| Ok(old.refreshed(&MacHost, ctl)?))?;
    let Some(mut fresh) = fresh else {
        return Ok(None);
    };
    let mut map = state.map.lock();
    if let Some(now) = map.as_mut() {
        // Another map was made in the meantime.
        if !now.is_same(&old) {
            return Ok(now.last_view());
        }
        fresh.show_as(now);
    }
    drop(map);
    let view = fresh.last_view();
    keep_map(&state, fresh);
    Ok(view)
}

/// A folder of the latest map, or nothing when it is not part of it.
#[tauri::command(async)]
pub fn map_view(state: State<'_, AppState>, path: PathBuf) -> Option<MapView> {
    state.map.lock().as_mut()?.view(&path)
}

/// Photos that look nearly the same.
#[tauri::command(async)]
pub fn scan_similar(
    app: AppHandle,
    state: State<'_, AppState>,
    roots: Vec<PathBuf>,
    task: String,
) -> UiResult<Vec<SimilarGroup>> {
    let roots = folders(&state, roots)?;
    let look = |path: &Path| match ferret_macos::photos::print(path) {
        Ok(p) => p.map(|p| Look {
            vector: p.vector,
            colors: p.colors,
            width: p.width,
            height: p.height,
        }),
        Err(e) => {
            tracing::debug!(error = %e, "photo skipped");
            None
        }
    };
    state.task(&app, task, |ctl| {
        Ok(scanners::similar_photos(&roots, look, ctl)?)
    })
}

/// Files that take space here although iCloud has them completely.
#[tauri::command(async)]
pub fn scan_icloud(
    app: AppHandle,
    state: State<'_, AppState>,
    min_bytes: u64,
    task: String,
) -> UiResult<Vec<LargeFile>> {
    let drive = state
        .home
        .join("Library/Mobile Documents/com~apple~CloudDocs");
    let roots: Vec<PathBuf> = [
        drive,
        state.home.join("Desktop"),
        state.home.join("Documents"),
    ]
    .into_iter()
    .filter(|p| p.exists())
    .collect();
    state.task(&app, task, |ctl| {
        let mut out = Vec::new();
        for mut f in scanners::large_and_old(&roots, min_bytes, 0, usize::MAX, ctl)? {
            ctl.check()?;
            if MacPlatform
                .cloud_state(&f.path)
                .is_ok_and(|s| s == CloudState::Both)
            {
                f.suggestion = Suggestion::default();
                out.push(f);
            }
            if out.len() == 2000 {
                break;
            }
        }
        Ok(out)
    })
}

#[tauri::command(async)]
pub fn scan_large(
    app: AppHandle,
    state: State<'_, AppState>,
    roots: Vec<PathBuf>,
    min_bytes: u64,
    min_age_days: u32,
    task: String,
) -> UiResult<Vec<LargeFile>> {
    let roots = folders(&state, roots)?;
    state.task(&app, task, |ctl| {
        Ok(scanners::large_and_old(
            &roots,
            min_bytes,
            min_age_days,
            2000,
            ctl,
        )?)
    })
}

#[tauri::command(async)]
pub fn scan_duplicates(
    app: AppHandle,
    state: State<'_, AppState>,
    roots: Vec<PathBuf>,
    min_bytes: u64,
    task: String,
) -> UiResult<Vec<DuplicateGroup>> {
    let roots = folders(&state, roots)?;
    state.task(&app, task, |ctl| {
        Ok(scanners::duplicates(&roots, min_bytes, ctl)?)
    })
}

fn all_apps(state: &AppState) -> Vec<InstalledApp> {
    uninstaller::installed_apps(&["/Applications".into(), state.home.join("Applications")])
}

#[tauri::command(async)]
pub fn installed_apps(state: State<'_, AppState>) -> Vec<InstalledApp> {
    all_apps(&state)
}

#[tauri::command(async)]
pub fn app_leftovers(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    task: String,
) -> UiResult<Vec<Leftover>> {
    let target = uninstaller::read_app(&path)
        .ok_or_else(|| UiError::new("invalid", "This is not an app."))?;
    let others = all_apps(&state);
    state.task(&app, task, |ctl| {
        Ok(uninstaller::leftovers(&target, &others, &state.home, ctl)?)
    })
}

#[tauri::command(async)]
pub fn login_items_list(state: State<'_, AppState>) -> Vec<LoginItem> {
    login_items::list(&state.home, Path::new("/"))
}

#[tauri::command(async)]
pub fn monitor_read(state: State<'_, AppState>) -> UiResult<Reading> {
    let mut slot = state.monitor.lock();
    if slot.is_none() {
        *slot = Some(Monitor::new()?);
    }
    slot.as_mut()
        .map(Monitor::read)
        .ok_or_else(|| UiError::new("system", "System readings are not available."))
}

/// Path of the user's ClamAV, if it is installed.
#[tauri::command(async)]
pub fn clamav_path() -> Option<PathBuf> {
    malware::find_clamscan()
}

#[tauri::command(async)]
pub fn scan_malware(
    app: AppHandle,
    state: State<'_, AppState>,
    targets: Vec<PathBuf>,
    task: String,
) -> UiResult<ScanReport> {
    let clam = malware::find_clamscan()
        .ok_or_else(|| UiError::new("clamav", "ClamAV is not installed."))?;
    if targets.is_empty() {
        return Err(UiError::new("invalid", "Choose a folder to scan."));
    }
    state.task(&app, task, |ctl| Ok(malware::scan(&clam, &targets, ctl)?))
}
