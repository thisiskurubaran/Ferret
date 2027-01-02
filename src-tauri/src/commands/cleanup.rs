//! Scanners. Removing anything goes through `op_plan` and `op_execute`.

use crate::error::{UiError, UiResult};
use crate::events;
use crate::schedule::Reminder;
use crate::state::AppState;
use ferret_clean::login_items::{self, LoginItem};
use ferret_clean::malware::{self, ScanReport};
use ferret_clean::monitor::{Monitor, Reading};
use ferret_clean::rules;
use ferret_clean::scanners::{
    self, BrokenLink, Candidate, DiskMap, DuplicateGroup, Growth, LargeFile, Look, MapView,
    SimilarGroup,
};
use ferret_clean::suggest::Suggestion;
use ferret_clean::uninstaller::{self, InstalledApp, Leftover};
use ferret_core::platform::{CloudState, Platform};
use ferret_core::task::Ctl;
use ferret_macos::host::MacHost;
use ferret_macos::platform::MacPlatform;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use ts_rs::TS;

/// Space taken by the folders in a folder.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct FolderSizes {
    /// Bytes by folder name. Folders whose size is not known are missing.
    pub sizes: HashMap<String, u64>,
    /// False when no disk map covers this folder.
    pub mapped: bool,
}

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
    events::send(&app, "map-changed", ());
    top.ok_or_else(|| UiError::new("invalid", "This folder cannot be shown."))
}

fn map_file(state: &AppState) -> PathBuf {
    state.data.join("map.json")
}

fn notes(state: &AppState) -> PathBuf {
    state.data.join("map-history")
}

/// Notes today's sizes, to see later what grew.
fn note(state: &AppState, map: &DiskMap) {
    if let Err(e) = map.note(&notes(state)) {
        tracing::warn!(error = %e, "the sizes of today were not noted");
    }
}

/// The latest map, read from the disk when Ferret was closed since it was made.
fn latest(state: &AppState) -> parking_lot::MutexGuard<'_, Option<DiskMap>> {
    let mut map = state.map.lock();
    if map.is_none() {
        *map = DiskMap::load(&map_file(state));
        if let Some(map) = map.as_ref() {
            note(state, map);
        }
    }
    map
}

/// Keeps the map for later, also after Ferret was closed.
fn keep_map(state: &AppState, map: DiskMap) {
    if let Err(e) = map.save(&map_file(state)) {
        tracing::warn!(error = %e, "the disk map was not saved");
    }
    note(state, &map);
    *state.map.lock() = Some(map);
}

/// The latest map as it was left, or nothing when none was made yet.
#[tauri::command(async)]
pub fn map_saved(state: State<'_, AppState>) -> Option<MapView> {
    latest(&state).as_mut()?.last_view()
}

/// Brings the latest map up to date by measuring only what changed. Nothing when macOS
/// cannot say what that is.
#[tauri::command(async)]
pub fn map_refresh(
    app: AppHandle,
    state: State<'_, AppState>,
    task: String,
) -> UiResult<Option<MapView>> {
    state.task(&app, task, |ctl| refresh(&state, ctl))
}

fn refresh(state: &AppState, ctl: &Ctl) -> UiResult<Option<MapView>> {
    // A copy, so that the map can be used in the meantime.
    let Some(old) = state.map.lock().clone() else {
        return Ok(None);
    };
    state.map_stale.store(false, Relaxed);
    let fresh = old.refreshed(&MacHost, ctl)?;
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
    keep_map(state, fresh);
    Ok(view)
}

/// Brings the map up to date in the background when it is old, or when Ferret changed files.
fn refresh_later(app: &AppHandle) {
    let state = app.state::<AppState>();
    let hurry = !state.index.saves_energy() && state.map_stale.load(Relaxed);
    let wait = Duration::from_secs(if state.index.saves_energy() {
        1800
    } else if hurry {
        20
    } else {
        300
    });
    // Locked while another refresh runs.
    let Some(age) = state
        .map_refreshed
        .try_lock()
        .map(|t| t.map(|t| t.elapsed()))
    else {
        return;
    };
    let left = age.map_or(Duration::ZERO, |age| wait.saturating_sub(age));
    if !left.is_zero() && !hurry {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let Some(mut last) = state.map_refreshed.try_lock() else {
            return;
        };
        // Several changes shortly after each other are measured together.
        std::thread::sleep(left);
        match refresh(&state, &Ctl::default()) {
            Ok(Some(_)) => events::send(&app, "map-changed", ()),
            Ok(None) => {}
            Err(e) => tracing::warn!(message = e.message, "the disk map was not refreshed"),
        }
        *last = Some(Instant::now());
    });
}

/// Space taken by the folders in `path`, from the latest disk map.
#[tauri::command(async)]
pub fn folder_sizes(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    task: String,
) -> UiResult<FolderSizes> {
    let (known, covers) = match latest(&state).as_ref() {
        Some(map) => (map.sizes(&path), map.covers(&path)),
        None => (None, false),
    };
    if !covers {
        return Ok(FolderSizes::default());
    }
    refresh_later(&app);
    let mut sizes = known.unwrap_or_default();
    let small = state.task(&app, task, |ctl| {
        Ok(scanners::small_folders(&path, &sizes, ctl)?)
    })?;
    sizes.extend(small.unwrap_or_default());
    Ok(FolderSizes {
        sizes,
        mapped: true,
    })
}

/// What grew since an earlier day, or since about a week ago. Nothing without a map.
#[tauri::command(async)]
pub fn map_growth(state: State<'_, AppState>, since: Option<i64>) -> Option<Growth> {
    // A copy, so that reading the notes does not hold up the map.
    let map = latest(&state).clone()?;
    Some(map.growth(&notes(&state), since))
}

/// Links and aliases that lead nowhere.
#[tauri::command(async)]
pub fn scan_broken(
    app: AppHandle,
    state: State<'_, AppState>,
    roots: Vec<PathBuf>,
    task: String,
) -> UiResult<Vec<BrokenLink>> {
    let roots = folders(&state, roots)?;
    let gone = |p: &Path| ferret_macos::alias::resolve(p) == ferret_macos::alias::Leads::Nowhere;
    state.task(&app, task, |ctl| {
        Ok(scanners::broken_links(&roots, gone, ctl)?)
    })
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
