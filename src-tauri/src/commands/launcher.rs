//! The launcher: one query over apps, commands, settings, files and more.

use super::productivity::{paste_into_previous, snap_window};
use crate::error::UiResult;
use crate::events::{self, Navigate};
use crate::state::{AppState, on_main, update_index};
use crate::windows;
use ferret_core::calc;
use ferret_core::files::now;
use ferret_core::search::{self, SearchMode, SearchRequest, fuzzy};
use ferret_core::store::ClipContent;
use ferret_macos::pasteboard::{self, Content};
use ferret_macos::system::SETTINGS_PANES;
use ferret_macos::windows::Snap;
use ferret_macos::workspace::{self, AppRef};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use ts_rs::TS;

/// What choosing a result does.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum LauncherAction {
    /// Open an app or file.
    Open {
        /// Path.
        path: PathBuf,
    },
    /// Open a System Settings page.
    Pane {
        /// Name.
        name: String,
    },
    /// Copy text.
    Copy {
        /// Text.
        text: String,
    },
    /// Run one of Ferret's commands.
    Command {
        /// Identifier.
        id: String,
    },
    /// Paste a clipboard entry.
    Clip {
        /// Identifier.
        id: i64,
    },
    /// Paste a snippet.
    Snippet {
        /// Identifier.
        id: i64,
    },
    /// Show a file in Ferret.
    Reveal {
        /// Path.
        path: PathBuf,
    },
    /// Fill the search field, for example with a plugin's keyword.
    Fill {
        /// Text.
        text: String,
    },
    /// Nothing.
    None,
}

/// A launcher result.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct LauncherItem {
    /// Group.
    pub section: String,
    /// Title.
    pub title: String,
    /// Second line.
    pub subtitle: String,
    /// File whose icon to show.
    pub icon: Option<PathBuf>,
    /// Action.
    pub action: LauncherAction,
}

const COMMANDS: &[(&str, &str, &str)] = &[
    ("files", "Open Files", "finder manager browse"),
    ("search", "Search Files", "find advanced"),
    ("cleanup", "Clean Up", "junk cache disk space duplicates"),
    ("monitor", "System Monitor", "cpu memory battery activity"),
    ("clipboard", "Clipboard History", "paste copied"),
    (
        "clipboard-pause",
        "Pause or Resume Clipboard History",
        "stop private",
    ),
    ("snippets", "Snippets", "text templates"),
    ("shelf", "Shelf", "hold files"),
    ("organize", "Organize Files", "rules tidy"),
    ("history", "File Change History", "undo journal"),
    ("undo", "Undo Last File Change", "revert restore"),
    ("ask", "Ask About Your Files", "ai question"),
    ("plugins", "Plugins", "extensions"),
    ("settings", "Ferret Settings", "preferences options"),
    ("index", "Update Search Index", "rescan reindex"),
    ("snap-left", "Window: Left Half", "snap tile"),
    ("snap-right", "Window: Right Half", "snap tile"),
    ("snap-top", "Window: Top Half", "snap tile"),
    ("snap-bottom", "Window: Bottom Half", "snap tile"),
    ("snap-full", "Window: Fill Screen", "snap maximize"),
    ("snap-center", "Window: Center", "snap middle"),
];

fn apps(state: &AppState) -> Vec<AppRef> {
    let mut cache = state.apps.lock();
    if cache
        .0
        .is_none_or(|t| t.elapsed() > Duration::from_secs(60))
    {
        *cache = (Some(Instant::now()), find_apps(&state.home));
    }
    cache.1.clone()
}

fn find_apps(home: &Path) -> Vec<AppRef> {
    let mut out = vec![AppRef {
        path: "/System/Library/CoreServices/Finder.app".into(),
        name: "Finder".into(),
    }];
    let roots = [
        PathBuf::from("/Applications"),
        "/System/Applications".into(),
        "/System/Library/CoreServices/Applications".into(),
        // Safari is stored here and linked into /Applications by the system.
        "/System/Cryptexes/App/System/Applications".into(),
        home.join("Applications"),
    ];
    let mut stack: Vec<(PathBuf, u8)> = roots.into_iter().map(|r| (r, 0)).collect();
    while let Some((dir, depth)) = stack.pop() {
        for path in std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
        {
            if path.extension().is_some_and(|e| e == "app") {
                let name = path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                if !out.iter().any(|a| a.name == name) {
                    out.push(AppRef { path, name });
                }
            } else if depth < 2 && path.is_dir() {
                stack.push((path, depth + 1));
            }
        }
    }
    out
}

/// Loads slow lists before the launcher is first used.
pub fn warm_up(state: &AppState) {
    apps(state);
}

fn item(
    section: &str,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    icon: Option<PathBuf>,
    action: LauncherAction,
) -> LauncherItem {
    LauncherItem {
        section: section.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        icon,
        action,
    }
}

fn best<'a, T>(
    query: &str,
    items: &'a [T],
    text: impl Fn(&T) -> String,
    key: impl Fn(&T) -> String,
    usage: &HashMap<String, f64>,
    limit: usize,
) -> Vec<(&'a T, f64)> {
    let texts: Vec<String> = items.iter().map(text).collect();
    let mut hits: Vec<(&T, f64)> = fuzzy(query, texts.iter().map(String::as_str))
        .into_iter()
        .map(|(i, s)| {
            let used = usage.get(&key(&items[i])).copied().unwrap_or(0.0);
            (&items[i], s + 25.0 * (1.0 + used).ln())
        })
        .collect();
    hits.sort_by(|a, b| b.1.total_cmp(&a.1));
    hits.truncate(limit);
    hits
}

/// Results for what is typed. With `contents`, only slower content matches are returned.
#[tauri::command(async)]
pub fn launcher_query(
    state: State<'_, AppState>,
    text: String,
    contents: bool,
) -> UiResult<Vec<LauncherItem>> {
    let q = text.trim();
    let usage = state.store.usage()?;
    let mut out = Vec::new();
    if q.is_empty() {
        let all = apps(&state);
        let mut recent: Vec<_> = usage.iter().filter(|(k, _)| k.starts_with('/')).collect();
        recent.sort_by(|a, b| b.1.total_cmp(a.1));
        for (path, _) in recent
            .into_iter()
            .filter(|(p, _)| Path::new(p).exists())
            .take(8)
        {
            let path = PathBuf::from(path);
            let name = all.iter().find(|a| a.path == path).map_or_else(
                || {
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                },
                |a| a.name.clone(),
            );
            out.push(item(
                "Often used",
                name,
                short(&state.home, &path),
                Some(path.clone()),
                LauncherAction::Open { path },
            ));
        }
        return Ok(out);
    }
    if contents {
        let request = SearchRequest {
            text: q.into(),
            mode: SearchMode::Contents,
            limit: 6,
            ..Default::default()
        };
        for h in search::search(&state.index, &request, &usage)? {
            let line = h.snippet.unwrap_or_default().replace('\n', " ");
            out.push(item(
                "Inside files",
                h.name,
                line,
                Some(h.path.clone()),
                LauncherAction::Open { path: h.path },
            ));
        }
        return Ok(out);
    }
    if let Some(v) = calc::evaluate(q) {
        out.push(item(
            "Calculator",
            v.clone(),
            format!("{q} · press Return to copy"),
            None,
            LauncherAction::Copy { text: v },
        ));
    }
    let (word, rest) = q.split_once(' ').unwrap_or((q, ""));
    for p in state.plugins.list()?.into_iter().filter(|p| p.approved) {
        for c in &p.manifest.commands {
            if !c.keyword.eq_ignore_ascii_case(word) {
                continue;
            }
            match state.plugins.run(&p.manifest.id, &c.name, rest) {
                Ok(o) => out.extend(o.items.into_iter().take(8).map(|i| {
                    let action = match i.action {
                        Some(ferret_plugins::Action::Copy { text }) => {
                            LauncherAction::Copy { text }
                        }
                        Some(ferret_plugins::Action::Reveal { path }) => {
                            LauncherAction::Reveal { path }
                        }
                        None => LauncherAction::None,
                    };
                    item(&p.manifest.name, i.title, i.subtitle, None, action)
                })),
                Err(e) => out.push(item(
                    &p.manifest.name,
                    "The plugin failed",
                    e.to_string(),
                    None,
                    LauncherAction::None,
                )),
            }
        }
    }
    let all = apps(&state);
    for (a, _) in best(
        q,
        &all,
        |a| a.name.clone(),
        |a| a.path.to_string_lossy().into_owned(),
        &usage,
        5,
    ) {
        out.push(item(
            "Apps",
            a.name.as_str(),
            "Application",
            Some(a.path.clone()),
            LauncherAction::Open {
                path: a.path.clone(),
            },
        ));
    }
    for s in state
        .store
        .snippets()?
        .into_iter()
        .filter(|s| !s.keyword.is_empty() && s.keyword.eq_ignore_ascii_case(word))
    {
        out.push(item(
            "Snippets",
            s.name,
            s.body.replace('\n', " "),
            None,
            LauncherAction::Snippet { id: s.id },
        ));
    }
    if q.chars().count() >= 2 {
        let ai = state.settings()?.ai_enabled;
        let commands: Vec<_> = COMMANDS
            .iter()
            .copied()
            .filter(|c| ai || c.0 != "ask")
            .collect();
        for (c, _) in best(
            q,
            &commands,
            |c| format!("{} {}", c.1, c.2),
            |c| format!("cmd:{}", c.0),
            &usage,
            4,
        ) {
            out.push(item(
                "Commands",
                c.1,
                "Ferret",
                None,
                LauncherAction::Command { id: c.0.into() },
            ));
        }
        for (p, _) in best(
            q,
            SETTINGS_PANES,
            |p| format!("{} {}", p.name, p.keywords),
            |p| format!("pane:{}", p.name),
            &usage,
            3,
        ) {
            out.push(item(
                "System Settings",
                p.name,
                "System Settings",
                None,
                LauncherAction::Pane {
                    name: p.name.into(),
                },
            ));
        }
    }
    if matches!(word.to_lowercase().as_str(), "clip" | "clipboard") {
        for c in state.store.clips(rest, 8)? {
            let title = match &c.content {
                ClipContent::Text { text } => text
                    .chars()
                    .take(120)
                    .collect::<String>()
                    .replace('\n', " "),
                ClipContent::Files { paths } => paths
                    .iter()
                    .filter_map(|p| p.file_name())
                    .map(|n| n.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(", "),
                ClipContent::Image { .. } => "Picture".into(),
            };
            out.push(item(
                "Clipboard",
                title,
                c.app.unwrap_or_default(),
                None,
                LauncherAction::Clip { id: c.id },
            ));
        }
    }
    let request = SearchRequest {
        text: q.into(),
        mode: SearchMode::Names,
        limit: 8,
        ..Default::default()
    };
    for h in search::search(&state.index, &request, &usage)? {
        out.push(item(
            "Files",
            h.name,
            short(&state.home, &h.path),
            Some(h.path.clone()),
            LauncherAction::Open { path: h.path },
        ));
    }
    Ok(out)
}

fn short(home: &Path, path: &Path) -> String {
    let dir = path.parent().unwrap_or(path);
    dir.strip_prefix(home).map_or_else(
        |_| dir.display().to_string(),
        |r| {
            if r.as_os_str().is_empty() {
                "~".into()
            } else {
                format!("~/{}", r.display())
            }
        },
    )
}

/// Performs an action the user chose.
#[tauri::command(async)]
pub fn launcher_run(
    app: AppHandle,
    state: State<'_, AppState>,
    action: LauncherAction,
) -> UiResult<()> {
    let hide = |give_back: bool| {
        let handle = app.clone();
        on_main(&app, move || windows::hide_launcher(&handle, give_back))
    };
    match action {
        LauncherAction::Open { path } => {
            hide(false)?;
            let is_folder = path.is_dir() && !ferret_core::files::Entry::read(&path)?.is_package;
            if is_folder {
                on_main(&app, {
                    let (app, path) = (app.clone(), path.clone());
                    move || windows::show_paths(&app, vec![path])
                })?;
            } else {
                workspace::open(&path)?;
            }
            state.store.record_use(&path.to_string_lossy())?;
            if path.extension().is_none_or(|e| e != "app") {
                state.store.record_activity(&path, now())?;
            }
        }
        LauncherAction::Reveal { path } => {
            hide(false)?;
            let handle = app.clone();
            on_main(&app, move || windows::show_paths(&handle, vec![path]))?;
        }
        LauncherAction::Pane { name } => {
            hide(false)?;
            state.store.record_use(&format!("pane:{name}"))?;
            super::settings::open_settings_pane(name)?;
        }
        LauncherAction::Copy { text } => {
            pasteboard::write(&Content::Text(text));
            hide(true)?;
        }
        LauncherAction::Clip { id } => super::productivity::use_clip(app.clone(), state, id, true)?,
        LauncherAction::Snippet { id } => {
            if let Some(s) = state.store.snippets()?.into_iter().find(|s| s.id == id) {
                pasteboard::write(&Content::Text(s.body));
                paste_into_previous(&app)?;
            }
        }
        LauncherAction::Command { id } => {
            state.store.record_use(&format!("cmd:{id}"))?;
            command(&app, &state, &id)?;
        }
        LauncherAction::Fill { .. } | LauncherAction::None => {}
    }
    Ok(())
}

fn command(app: &AppHandle, state: &AppState, id: &str) -> UiResult<()> {
    let snap = match id {
        "snap-left" => Some(Snap::Left),
        "snap-right" => Some(Snap::Right),
        "snap-top" => Some(Snap::Top),
        "snap-bottom" => Some(Snap::Bottom),
        "snap-full" => Some(Snap::Full),
        "snap-center" => Some(Snap::Center),
        _ => None,
    };
    if let Some(s) = snap {
        return snap_window(app.clone(), s);
    }
    let handle = app.clone();
    match id {
        "clipboard-pause" => {
            let mut s = state.settings()?;
            s.clipboard_paused = !s.clipboard_paused;
            state.store.save_settings(&s)?;
            events::send(app, "settings-changed", s);
            on_main(app, move || windows::hide_launcher(&handle, true))
        }
        "index" => {
            state.index.look_again()?;
            update_index(app);
            on_main(app, move || windows::hide_launcher(&handle, true))
        }
        // Undo is shown in the window first, so the user sees what will be reversed.
        "undo" => go(app, "history"),
        page => go(app, page),
    }
}

fn go(app: &AppHandle, page: &str) -> UiResult<()> {
    let n = Navigate {
        page: page.into(),
        folder: None,
        select: vec![],
    };
    let handle = app.clone();
    on_main(app, move || {
        windows::hide_launcher(&handle, false);
        windows::show_main(&handle, Some(n));
    })
}

#[tauri::command(async)]
pub fn hide_launcher(app: AppHandle) -> UiResult<()> {
    let handle = app.clone();
    on_main(&app, move || windows::hide_launcher(&handle, true))
}

/// Closes the file manager window; Ferret stays in the menu bar.
#[tauri::command(async)]
pub fn close_main(app: AppHandle) -> UiResult<()> {
    let handle = app.clone();
    on_main(&app, move || windows::hide_main(&handle))
}

/// Tells Ferret that a window has drawn its first content.
#[tauri::command(async)]
pub fn window_ready(
    app: AppHandle,
    state: State<'_, AppState>,
    window: tauri::WebviewWindow,
) -> UiResult<()> {
    let s = state.settings()?;
    if window.label() == "main" && (s.open_window_at_start || !s.onboarded) {
        let handle = app.clone();
        on_main(&app, move || windows::show_main(&handle, None))?;
    }
    if window.label() == "launcher" {
        warm_up(&app.state::<AppState>());
    }
    Ok(())
}

/// Measures the time from the shortcut to the first drawn frame.
#[tauri::command(async)]
pub fn launcher_painted(state: State<'_, AppState>) {
    if let Some(t) = state.launcher_opened.lock().take() {
        tracing::debug!(ms = t.elapsed().as_millis() as u64, "launcher opened");
    }
}
