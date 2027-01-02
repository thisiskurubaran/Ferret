//! Browsing, opening and previewing.

use crate::error::{UiError, UiResult};
use crate::state::{AppState, expand, on_main};
use crate::{events, windows};
use ferret_core::CoreError;
use ferret_core::checksum::{self, Checksums};
use ferret_core::compare::{self, Comparison};
use ferret_core::files::{self, Entry, FileInfo, now};
use ferret_core::git::{self, Project};
use ferret_core::index::FolderWatcher;
use ferret_core::ops::{self, Lock, Secret};
use ferret_core::platform::Platform;
use ferret_core::task::Ctl;
use ferret_macos::pasteboard::{self, Content};
use ferret_macos::platform::MacPlatform;
use ferret_macos::workspace::{self, AppRef, Volume};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, State};
use ts_rs::TS;

const SERVERS: &str = "servers";

/// A sidebar location.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Place {
    /// Name.
    pub name: String,
    /// Folder.
    pub path: PathBuf,
}

/// A file that new files can start from.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Template {
    /// File name.
    pub name: String,
    /// File.
    pub path: PathBuf,
}

/// Size of a folder.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct TreeSize {
    /// Bytes.
    pub bytes: u64,
    /// Files.
    pub files: u64,
}

#[tauri::command(async)]
pub fn list_dir(path: PathBuf, show_hidden: bool) -> UiResult<Vec<Entry>> {
    let mut out = files::list_dir(&path, show_hidden)?;
    for folder in other_trash(&path) {
        // A disk without a Trash has none of these folders.
        out.extend(files::list_dir(&folder, show_hidden).unwrap_or_default());
    }
    Ok(out)
}

/// The Trash of iCloud Drive and of other disks, when `path` is the user's own. As in Finder,
/// they are shown as one.
fn other_trash(path: &Path) -> Vec<PathBuf> {
    if !path.ends_with(".Trash") {
        return vec![];
    }
    let mut all = MacPlatform.trash_folders();
    if all.first().is_none_or(|own| own != path) {
        return vec![];
    }
    all.split_off(1)
}

/// Resolves a typed path such as `~/Documents`.
#[tauri::command(async)]
pub fn resolve_path(state: State<'_, AppState>, path: String) -> UiResult<Entry> {
    Ok(Entry::read(&expand(&state.home, path.trim()))?)
}

#[tauri::command(async)]
pub fn file_info(path: PathBuf) -> UiResult<FileInfo> {
    Ok(files::info(&path)?)
}

#[tauri::command(async)]
pub fn folder_size(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    task: String,
) -> UiResult<TreeSize> {
    state.task(&app, task, |ctl| {
        let (bytes, files) = files::tree_size(&path, ctl)?;
        Ok(TreeSize { bytes, files })
    })
}

/// Size of an app or another package. Known sizes are used again for a while, since the date
/// of a package says little about changes deep inside.
#[tauri::command(async)]
pub fn package_size(state: State<'_, AppState>, path: PathBuf) -> UiResult<u64> {
    const FRESH: Duration = Duration::from_secs(600);
    // Safari and others are links to where the system keeps them.
    let real = path.canonicalize().map_err(|e| CoreError::io(&path, e))?;
    let changed = Entry::read(&real)?.modified;
    if let Some((date, at, bytes)) = state.sizes.lock().get(&real)
        && *date == changed
        && at.elapsed() < FRESH
    {
        return Ok(*bytes);
    }
    let (bytes, _) = files::tree_size(&real, &Ctl::default())?;
    let mut sizes = state.sizes.lock();
    sizes.retain(|_, (_, at, _)| at.elapsed() < FRESH);
    sizes.insert(real, (changed, Instant::now(), bytes));
    Ok(bytes)
}

#[tauri::command(async)]
pub fn places(state: State<'_, AppState>) -> Vec<Place> {
    let place = |name: &str, rel: &str| Place {
        name: name.into(),
        path: state.home.join(rel),
    };
    [
        // Joining an empty path would leave a slash at the end.
        Place {
            name: "Home".into(),
            path: state.home.clone(),
        },
        place("Desktop", "Desktop"),
        place("Documents", "Documents"),
        place("Downloads", "Downloads"),
        place("Pictures", "Pictures"),
        place("Movies", "Movies"),
        place("Music", "Music"),
        place(
            "iCloud Drive",
            "Library/Mobile Documents/com~apple~CloudDocs",
        ),
        Place {
            name: "Applications".into(),
            path: "/Applications".into(),
        },
    ]
    .into_iter()
    .filter(|p| p.path.exists())
    .collect()
}

#[tauri::command(async)]
pub fn volumes() -> Vec<Volume> {
    workspace::volumes()
}

#[tauri::command(async)]
pub fn eject(path: PathBuf) -> UiResult<()> {
    Ok(workspace::eject(&path)?)
}

#[tauri::command(async)]
pub fn download_icloud(path: PathBuf) -> UiResult<()> {
    Ok(workspace::download_from_icloud(&path)?)
}

/// Opens items with their default apps and remembers the use for ranking and trails.
#[tauri::command(async)]
pub fn open_paths(state: State<'_, AppState>, paths: Vec<PathBuf>) -> UiResult<()> {
    for p in &paths {
        workspace::open(p)?;
        state.store.record_use(&p.to_string_lossy())?;
        state.store.record_activity(p, now())?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn open_with(
    state: State<'_, AppState>,
    paths: Vec<PathBuf>,
    app_path: PathBuf,
) -> UiResult<()> {
    workspace::open_with(&paths, &app_path)?;
    for p in &paths {
        state.store.record_activity(p, now())?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn apps_for(path: PathBuf) -> Vec<AppRef> {
    workspace::apps_for(&path)
}

/// Shows or updates Quick Look; an empty list closes it.
#[tauri::command(async)]
pub fn quick_look(app: AppHandle, paths: Vec<PathBuf>, toggle: bool) -> UiResult<()> {
    on_main(&app, move || {
        let paths = if toggle && ferret_macos::quicklook::is_open() {
            vec![]
        } else {
            paths
        };
        ferret_macos::quicklook::show(&paths)
    })??;
    Ok(())
}

/// Shows another item in Quick Look when it is already open.
#[tauri::command(async)]
pub fn quick_look_follow(app: AppHandle, paths: Vec<PathBuf>) -> UiResult<()> {
    on_main(&app, move || {
        if ferret_macos::quicklook::is_open() {
            ferret_macos::quicklook::show(&paths)
        } else {
            Ok(())
        }
    })??;
    Ok(())
}

/// Shows items in Finder.
#[tauri::command(async)]
pub fn reveal_in_finder(paths: Vec<PathBuf>) {
    workspace::reveal(&paths);
}

/// Shows items in Ferret's own window.
#[tauri::command(async)]
pub fn show_in_ferret(app: AppHandle, paths: Vec<PathBuf>) {
    windows::hide_launcher(&app, false);
    windows::show_paths(&app, paths);
}

/// Puts files on the clipboard, for pasting here or in other apps.
#[tauri::command(async)]
pub fn copy_files(paths: Vec<PathBuf>) {
    pasteboard::write(&Content::Files(paths));
}

#[tauri::command(async)]
pub fn copy_text(text: String) {
    pasteboard::write(&Content::Text(text));
}

/// Files on the clipboard.
#[tauri::command(async)]
pub fn clipboard_files() -> Vec<PathBuf> {
    match pasteboard::read_recordable() {
        Some(Content::Files(f)) => f,
        _ => vec![],
    }
}

/// Starts dragging files out of the window, to Ferret itself or any other app.
#[tauri::command(async)]
pub fn start_drag(
    app: AppHandle,
    window: tauri::WebviewWindow,
    paths: Vec<PathBuf>,
) -> UiResult<()> {
    let Some(first) = paths.first() else {
        return Ok(());
    };
    let icon = ferret_macos::image::icon(first, 64)?;
    on_main(&app, move || {
        drag::start_drag(
            &window,
            drag::DragItem::Files(paths),
            drag::Image::Raw(icon),
            |_, _| {},
            drag::Options::default(),
        )
    })?
    .map_err(|e| UiError::new("drag", e.to_string()))
}

/// Follows changes in the folders on screen.
#[tauri::command(async)]
pub fn watch_folders(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<PathBuf>,
) -> UiResult<()> {
    let mut slot = state.folders.lock();
    if slot.is_none() {
        *slot = Some(FolderWatcher::new(move |changed| {
            events::send(
                &app,
                "folders-changed",
                changed.into_iter().collect::<Vec<_>>(),
            );
        })?);
    }
    if let Some(w) = slot.as_mut() {
        let trash: Vec<PathBuf> = paths.iter().flat_map(|p| other_trash(p)).collect();
        w.set(paths.into_iter().chain(trash).collect());
    }
    Ok(())
}

/// Shows Apple's folder chooser. Returns an empty list when cancelled.
#[tauri::command(async)]
pub fn choose_folders(app: AppHandle, title: String, multiple: bool) -> Vec<PathBuf> {
    use tauri_plugin_dialog::DialogExt;
    let dialog = app
        .dialog()
        .file()
        .set_title(title)
        .set_can_create_directories(true);
    let picked = if multiple {
        dialog.blocking_pick_folders().unwrap_or_default()
    } else {
        dialog.blocking_pick_folder().into_iter().collect()
    };
    picked
        .into_iter()
        .filter_map(|p| p.into_path().ok())
        .collect()
}

/// Servers the user connected to before.
#[tauri::command(async)]
pub fn servers(state: State<'_, AppState>) -> UiResult<Vec<String>> {
    Ok(state.store.get(SERVERS)?.unwrap_or_default())
}

/// Connects to a file server, remembers its address and returns its folder. macOS asks for
/// the name and password.
#[tauri::command(async)]
pub fn connect_server(state: State<'_, AppState>, address: String) -> UiResult<PathBuf> {
    let address = ferret_core::servers::address(&address)?;
    let folder = ferret_macos::servers::connect(&address)?;
    let mut all = servers(state.clone())?;
    if !all.contains(&address) {
        all.push(address);
        state.store.set(SERVERS, &all)?;
    }
    Ok(folder)
}

/// Removes a server from the list. A connected one stays connected.
#[tauri::command(async)]
pub fn forget_server(state: State<'_, AppState>, address: String) -> UiResult<()> {
    let mut all = servers(state.clone())?;
    all.retain(|a| *a != address);
    Ok(state.store.set(SERVERS, &all)?)
}

/// The Git project a folder belongs to.
#[tauri::command(async)]
pub fn project_info(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    task: String,
) -> UiResult<Option<Project>> {
    state.task(&app, task, |ctl| Ok(git::project(&path, ctl)?))
}

/// Installed terminal apps.
#[tauri::command(async)]
pub fn terminals() -> Vec<AppRef> {
    workspace::terminals()
}

/// Opens a folder in the chosen terminal, or in Apple's.
#[tauri::command(async)]
pub fn open_terminal(state: State<'_, AppState>, path: PathBuf) -> UiResult<()> {
    let all = workspace::terminals();
    let chosen = state.settings()?.terminal;
    // Only a terminal from the list, whatever the settings say.
    let terminal = all
        .iter()
        .find(|t| Some(&t.path) == chosen.as_ref())
        .or(all.first())
        .ok_or_else(|| UiError::new("system", "No terminal app was found."))?;
    let folder = if path.is_dir() {
        path.as_path()
    } else {
        path.parent().unwrap_or(&path)
    };
    Ok(workspace::open_with(&[folder.into()], &terminal.path)?)
}

/// Finds the differences between two folders.
#[tauri::command(async)]
pub fn compare_folders(
    app: AppHandle,
    state: State<'_, AppState>,
    left: PathBuf,
    right: PathBuf,
    contents: bool,
    task: String,
) -> UiResult<Comparison> {
    state.task(&app, task, |ctl| {
        Ok(compare::compare(&left, &right, contents, ctl)?)
    })
}

/// The original of an alias.
#[tauri::command(async)]
pub fn resolve_alias(path: PathBuf) -> UiResult<Entry> {
    Ok(Entry::read(&ferret_macos::alias::original(&path)?)?)
}

/// Opens the share menu of macOS at a point of the window.
#[tauri::command(async)]
pub fn share(app: AppHandle, paths: Vec<PathBuf>, x: f64, y: f64) -> UiResult<()> {
    on_main(&app, move || ferret_macos::share::show(&paths, x, y))??;
    Ok(())
}

/// Opens the AirDrop window.
#[tauri::command(async)]
pub fn air_drop(app: AppHandle, paths: Vec<PathBuf>) -> UiResult<()> {
    on_main(&app, move || ferret_macos::share::air_drop(&paths))??;
    Ok(())
}

/// Checksums of a file.
#[tauri::command(async)]
pub fn checksums(
    app: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    task: String,
) -> UiResult<Checksums> {
    state.task(&app, task, |ctl| Ok(checksum::of(&path, ctl)?))
}

/// Whether an archive has a password, and whether the given one fits.
#[tauri::command(async)]
pub fn archive_lock(path: PathBuf, password: Option<Secret>) -> UiResult<Lock> {
    Ok(ops::archive_lock(&path, password.as_ref())?)
}

/// Number of pages of a PDF.
#[tauri::command(async)]
pub fn pdf_pages(path: PathBuf) -> UiResult<u32> {
    Ok(MacPlatform.pdf_pages(&path)?)
}

fn templates_folder(state: &AppState) -> UiResult<PathBuf> {
    let folder = state.data.join("Templates");
    std::fs::create_dir_all(&folder).map_err(|e| CoreError::io(&folder, e))?;
    Ok(folder)
}

/// The user's own templates.
#[tauri::command(async)]
pub fn templates(state: State<'_, AppState>) -> UiResult<Vec<Template>> {
    let mut all: Vec<Template> = files::list_dir(&templates_folder(&state)?, false)?
        .into_iter()
        .filter(|e| !e.is_dir)
        .map(|e| Template {
            name: e.name,
            path: e.path,
        })
        .collect();
    all.sort_by_key(|t| t.name.to_lowercase());
    Ok(all)
}

/// Folder where the user puts templates.
#[tauri::command(async)]
pub fn templates_path(state: State<'_, AppState>) -> UiResult<PathBuf> {
    templates_folder(&state)
}
