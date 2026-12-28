//! Records the clipboard while the user has history turned on.

use crate::events;
use crate::state::AppState;
use ferret_core::store::ClipContent;
use ferret_macos::pasteboard::{self, Content};
use ferret_macos::workspace;
use std::time::Duration;
use tauri::{AppHandle, Manager};

const MAX_TEXT: usize = 1 << 20;
const MAX_IMAGE: usize = 10 << 20;

/// macOS has no clipboard event, so the change counter is checked twice a second.
/// While history is off or paused, contents are not read at all.
pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut seen = pasteboard::change_count();
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let count = pasteboard::change_count();
            if count == seen {
                continue;
            }
            seen = count;
            if let Err(e) = record(&app) {
                tracing::warn!(error = %e, "clipboard entry not saved");
            }
        }
    });
}

fn record(app: &AppHandle) -> ferret_core::Result<()> {
    let state = app.state::<AppState>();
    let s = state.store.settings()?;
    if !s.clipboard_enabled || s.clipboard_paused {
        return Ok(());
    }
    let front = workspace::frontmost();
    if front
        .as_ref()
        .is_some_and(|f| s.clipboard_ignored_apps.contains(&f.bundle_id))
    {
        return Ok(());
    }
    let (content, image) = match pasteboard::read_recordable() {
        Some(Content::Text(text)) if text.len() <= MAX_TEXT => (ClipContent::Text { text }, None),
        Some(Content::Files(paths)) => (ClipContent::Files { paths }, None),
        Some(Content::Image(png)) if png.len() <= MAX_IMAGE => (
            ClipContent::Image {
                bytes: png.len() as u64,
            },
            Some(png),
        ),
        _ => return Ok(()),
    };
    let name = front.map(|f| f.name).filter(|n| !n.is_empty());
    state.store.add_clip(
        &content,
        image.as_deref(),
        name.as_deref(),
        s.clipboard_limit,
    )?;
    events::send(app, "clipboard-changed", ());
    Ok(())
}
