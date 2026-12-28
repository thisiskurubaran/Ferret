//! Showing and hiding the two windows, the menu bar item and shortcuts.

use crate::error::{UiError, UiResult};
use crate::events::{self, Navigate};
use crate::state::AppState;
use ferret_core::store::Settings;
use ferret_macos::windows::Snap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{ActivationPolicy, AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub const SNAP_KEYS: [(&str, Snap); 10] = [
    ("Control+Alt+ArrowLeft", Snap::Left),
    ("Control+Alt+ArrowRight", Snap::Right),
    ("Control+Alt+ArrowUp", Snap::Top),
    ("Control+Alt+ArrowDown", Snap::Bottom),
    ("Control+Alt+KeyU", Snap::TopLeft),
    ("Control+Alt+KeyI", Snap::TopRight),
    ("Control+Alt+KeyJ", Snap::BottomLeft),
    ("Control+Alt+KeyK", Snap::BottomRight),
    ("Control+Alt+Enter", Snap::Full),
    ("Control+Alt+KeyC", Snap::Center),
];

/// The index changed while the main window was hidden.
static MAIN_MISSED: AtomicBool = AtomicBool::new(false);

/// Tells the windows that are open about a new index. A hidden one would only search again
/// for nobody: the launcher starts afresh when it opens, the main window is told then.
pub fn index_changed(app: &AppHandle) {
    for label in ["main", "launcher"] {
        let open = app
            .get_webview_window(label)
            .is_some_and(|w| w.is_visible().unwrap_or(true));
        if !open {
            if label == "main" {
                MAIN_MISSED.store(true, Ordering::Relaxed);
            }
        } else if let Err(e) = app.emit_to(label, "index-changed", ()) {
            tracing::warn!(error = %e, "event was not sent");
        }
    }
}

/// Shows the launcher, or hides it when it is open.
pub fn toggle_launcher(app: &AppHandle) {
    let Some(w) = app.get_webview_window("launcher") else {
        return;
    };
    if w.is_visible().unwrap_or(false) {
        hide_launcher(app, true);
        return;
    }
    *app.state::<AppState>().launcher_opened.lock() = Some(std::time::Instant::now());
    if let Some(front) = ferret_macos::workspace::frontmost() {
        app.state::<AppState>()
            .previous_app
            .store(front.pid, Ordering::Relaxed);
    }
    let _ = w.center();
    let _ = w.show();
    let _ = w.set_focus();
    events::send(app, "launcher-shown", ());
}

/// Hides the launcher; `give_back` returns to the app that was in front.
pub fn hide_launcher(app: &AppHandle, give_back: bool) {
    if let Some(w) = app.get_webview_window("launcher") {
        let _ = w.hide();
    }
    let previous = app.state::<AppState>().previous_app.load(Ordering::Relaxed);
    if give_back && previous != 0 && previous != std::process::id() as i32 {
        ferret_macos::workspace::activate(previous);
    }
}

/// Shows the file manager and optionally a page or folder in it.
pub fn show_main(app: &AppHandle, to: Option<Navigate>) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let _ = app.set_activation_policy(ActivationPolicy::Regular);
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
    if MAIN_MISSED.swap(false, Ordering::Relaxed) {
        index_changed(app);
    }
    if let Some(n) = to {
        events::send(app, "navigate", n);
    }
}

/// Hides the file manager and leaves only the menu bar item.
pub fn hide_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    let _ = app.set_activation_policy(ActivationPolicy::Accessory);
}

pub fn page(name: &str) -> Navigate {
    Navigate {
        page: name.into(),
        folder: None,
        select: vec![],
    }
}

/// Opens folders as they are and shows other items in their folder.
pub fn show_paths(app: &AppHandle, paths: Vec<PathBuf>) {
    let Some(first) = paths.first() else { return };
    let as_folder =
        paths.len() == 1 && first.is_dir() && first.extension().is_none_or(|e| e != "app");
    let n = if as_folder {
        Navigate {
            page: "files".into(),
            folder: Some(first.clone()),
            select: vec![],
        }
    } else {
        Navigate {
            page: "files".into(),
            folder: first.parent().map(Into::into),
            select: paths,
        }
    };
    show_main(app, Some(n));
}

/// The menu bar menus. ⌘W is left to the interface, where it closes a tab.
pub fn app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let settings = MenuItem::with_id(app, "app-settings", "Settings…", true, Some("Command+,"))?;
    let line = || PredefinedMenuItem::separator(app);
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                "Ferret",
                true,
                &[
                    &PredefinedMenuItem::about(app, None, None)?,
                    &line()?,
                    &settings,
                    &line()?,
                    &PredefinedMenuItem::hide(app, None)?,
                    &PredefinedMenuItem::hide_others(app, None)?,
                    &PredefinedMenuItem::show_all(app, None)?,
                    &line()?,
                    &PredefinedMenuItem::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &PredefinedMenuItem::undo(app, None)?,
                    &PredefinedMenuItem::redo(app, None)?,
                    &line()?,
                    &PredefinedMenuItem::cut(app, None)?,
                    &PredefinedMenuItem::copy(app, None)?,
                    &PredefinedMenuItem::paste(app, None)?,
                    &PredefinedMenuItem::select_all(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Window",
                true,
                &[
                    &PredefinedMenuItem::minimize(app, None)?,
                    &PredefinedMenuItem::fullscreen(app, None)?,
                ],
            )?,
        ],
    )
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("launcher", "Open Launcher")?,
            &item("files", "Open Files")?,
            &PredefinedMenuItem::separator(app)?,
            &item("clipboard", "Clipboard History")?,
            &item("shelf", "Shelf")?,
            &item("cleanup", "Cleanup")?,
            &PredefinedMenuItem::separator(app)?,
            &item("settings", "Settings…")?,
            &item("quit", "Quit Ferret")?,
        ],
    )?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
    TrayIconBuilder::with_id("ferret")
        .icon_templated(icon)
        .tooltip("Ferret")
        .menu(&menu)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "launcher" => toggle_launcher(app),
            "quit" => app.exit(0),
            name => show_main(app, Some(page(name))),
        })
        .build(app)?;
    Ok(())
}

/// Registers the launcher and window shortcuts from the settings.
pub fn apply_shortcuts(app: &AppHandle, settings: &Settings) -> UiResult<()> {
    let keys = app.global_shortcut();
    let bad = |e: tauri_plugin_global_shortcut::Error| {
        UiError::new(
            "shortcut",
            format!("The shortcut cannot be used. Another app may have taken it. ({e})"),
        )
    };
    keys.unregister_all().map_err(bad)?;
    if settings.snapping {
        for (key, snap) in SNAP_KEYS {
            let result = keys.on_shortcut(key, move |app, _, e| {
                if e.state == ShortcutState::Pressed
                    && let Err(e) = ferret_macos::windows::snap(snap)
                {
                    events::send(app, "notice", UiError::from(e));
                }
            });
            if let Err(e) = result {
                tracing::warn!(error = %e, key, "window shortcut not available");
            }
        }
    }
    keys.on_shortcut(settings.hotkey.as_str(), |app, _, e| {
        if e.state == ShortcutState::Pressed {
            toggle_launcher(app);
        }
    })
    .map_err(bad)
}
