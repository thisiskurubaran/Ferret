//! Ferret: file manager, launcher and cleanup for macOS.
#![forbid(unsafe_code)]

mod clipboard;
mod commands;
mod error;
mod events;
mod images;
mod schedule;
mod shortcuts;
mod state;
mod windows;

use commands::{ai, cleanup, files, launcher, ops, plugins, productivity, search, settings};
use ferret_core::task::Ctl;
use state::AppState;
use std::path::PathBuf;
use tauri::{Manager, RunEvent, WindowEvent};

/// Must match `identifier` in `tauri.conf.json`.
pub const BUNDLE_ID: &str = "app.ferret.io";

fn main() {
    // FERRET_LOG=debug shows more, such as how long the launcher took to open.
    let level = std::env::var("FERRET_LOG")
        .ok()
        .and_then(|l| l.parse().ok())
        .unwrap_or(tracing::Level::WARN);
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(level)
        .init();
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            // `ferret --launcher` opens the launcher, for scripts and other hotkey tools.
            if args.iter().any(|a| a == "--launcher") {
                windows::toggle_launcher(app);
            } else {
                windows::show_main(app, None);
            }
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .menu(windows::app_menu)
        .on_menu_event(|app, e| {
            if e.id() == "app-settings" {
                windows::show_main(app, Some(windows::page("settings")));
            }
        })
        .register_asynchronous_uri_scheme_protocol("ferret-img", |ctx, request, responder| {
            images::respond(ctx.app_handle().clone(), request, responder);
        })
        .setup(|app| {
            let handle = app.handle().clone();
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            // FERRET_DATA_DIR keeps tests away from the user's own data.
            let data = std::env::var_os("FERRET_DATA_DIR")
                .map_or_else(|| app.path().app_data_dir(), |d| Ok(PathBuf::from(d)))?;
            let state = AppState::open(app.path().home_dir()?.components().collect(), data)
                .map_err(|e| e.message)?;
            let recovered = state.engine.recover(&Ctl::default())?;
            if !recovered.is_empty() {
                tracing::warn!(count = recovered.len(), "repaired interrupted file changes");
            }
            let settings = state.store.settings()?;
            app.manage(state);
            windows::build_tray(&handle)?;
            if let Err(e) = windows::apply_shortcuts(&handle, &settings) {
                tracing::warn!(message = e.message, "launcher shortcut not available");
            }
            clipboard::watch(handle.clone());
            state::start_meaning(&handle);
            state::update_index(&handle);
            let clicked = handle.clone();
            if let Err(e) = ferret_macos::notify::on_click(move |id| {
                let app = clicked.clone();
                // macOS may call from any thread; windows belong to the main one.
                let _ = clicked.run_on_main_thread(move || {
                    windows::show_main(&app, Some(windows::page(&id)));
                });
            }) {
                tracing::debug!(error = %e, "notifications are not available");
            }
            schedule::start(&handle);
            shortcuts::start(&handle);
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if window.label() == "main" {
                    windows::hide_main(window.app_handle());
                } else {
                    windows::hide_launcher(window.app_handle(), true);
                }
            }
            WindowEvent::Focused(false) if window.label() == "launcher" => {
                let _ = window.hide();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            files::list_dir,
            files::resolve_path,
            files::file_info,
            files::folder_size,
            files::package_size,
            files::places,
            files::volumes,
            files::eject,
            files::download_icloud,
            files::open_paths,
            files::open_with,
            files::apps_for,
            files::quick_look,
            files::quick_look_follow,
            files::reveal_in_finder,
            files::show_in_ferret,
            files::copy_files,
            files::copy_text,
            files::clipboard_files,
            files::start_drag,
            files::watch_folders,
            files::choose_folders,
            files::servers,
            files::connect_server,
            files::forget_server,
            files::project_info,
            files::terminals,
            files::open_terminal,
            files::compare_folders,
            files::resolve_alias,
            files::share,
            files::air_drop,
            files::checksums,
            files::archive_lock,
            files::pdf_pages,
            files::templates,
            files::templates_path,
            ops::op_plan,
            ops::op_execute,
            ops::op_discard,
            ops::op_undo,
            ops::op_history,
            ops::op_steps,
            ops::preview_rename,
            ops::cancel_task,
            search::search_files,
            search::index_status,
            search::index_update,
            search::index_rebuild,
            search::saved_searches,
            search::save_search,
            search::delete_search,
            search::trail,
            search::organize_rules,
            search::save_organize_rule,
            search::delete_organize_rule,
            search::organize_moves,
            search::organize_suggestions,
            productivity::clips,
            productivity::use_clip,
            productivity::pin_clip,
            productivity::delete_clip,
            productivity::clear_clips,
            productivity::snippets,
            productivity::save_snippet,
            productivity::delete_snippet,
            productivity::shelf,
            productivity::shelf_add,
            productivity::shelf_remove,
            settings::get_settings,
            settings::save_settings,
            settings::system_state,
            settings::request_accessibility,
            settings::set_login,
            settings::set_file_viewer,
            settings::open_settings_pane,
            settings::open_website,
            settings::restart_app,
            settings::clear_activity,
            cleanup::scan_junk,
            cleanup::scan_large,
            cleanup::scan_duplicates,
            cleanup::scan_similar,
            cleanup::scan_icloud,
            cleanup::map_disk,
            cleanup::map_view,
            cleanup::map_saved,
            cleanup::map_refresh,
            cleanup::map_growth,
            cleanup::folder_sizes,
            cleanup::scan_broken,
            cleanup::last_reminder,
            cleanup::installed_apps,
            cleanup::app_leftovers,
            cleanup::login_items_list,
            cleanup::monitor_read,
            cleanup::clamav_path,
            cleanup::scan_malware,
            plugins::plugins,
            plugins::install_plugin,
            plugins::approve_plugin,
            plugins::uninstall_plugin,
            plugins::run_plugin,
            ai::ai_status,
            ai::ai_model_size,
            ai::ai_download,
            ai::ai_search,
            ai::ai_tags,
            ai::ai_ask,
            launcher::launcher_query,
            launcher::launcher_run,
            launcher::hide_launcher,
            launcher::close_main,
            launcher::window_ready,
            launcher::launcher_painted,
        ])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|app, event| match event {
            RunEvent::Opened { urls } => {
                // Folders arrive with a slash at the end, which would leave their tab without a name.
                let paths = urls
                    .iter()
                    .filter_map(|u| Some(u.to_file_path().ok()?.components().collect()))
                    .collect();
                windows::show_paths(app, paths);
            }
            RunEvent::Reopen { .. } => windows::show_main(app, None),
            // Closing the last window must not quit the menu bar app.
            RunEvent::ExitRequested {
                api, code: None, ..
            } => api.prevent_exit(),
            _ => {}
        }),
        Err(e) => {
            eprintln!("Ferret could not start: {e}");
            std::process::exit(1);
        }
    }
}
