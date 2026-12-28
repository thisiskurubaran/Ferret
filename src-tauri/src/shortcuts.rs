//! Answers Apple's Shortcuts app. Building a shortcut is the user's approval for searching
//! and tagging; organizing asks again. Changes go through the journal like any other.

use crate::error::{UiError, UiResult};
use crate::events;
use crate::state::AppState;
use ferret_core::ops::{ClashPolicy, Confirmation, OpRequest, Outcome};
use ferret_core::organize;
use ferret_core::search::{self, SearchRequest};
use ferret_core::tags::{self, Tag};
use ferret_core::task::Ctl;
use ferret_macos::shortcuts::{Answer, Request};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// Starts answering.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    ferret_macos::shortcuts::start(move |request| {
        run(&app, request).unwrap_or_else(|e| Answer {
            error: Some(e.message),
            ..Answer::default()
        })
    });
}

fn say(message: String) -> Answer {
    Answer {
        message: Some(message),
        ..Answer::default()
    }
}

fn files(n: usize) -> String {
    if n == 1 {
        "1 file".into()
    } else {
        format!("{n} files")
    }
}

fn run(app: &AppHandle, request: Request) -> UiResult<Answer> {
    let state = app.state::<AppState>();
    match request {
        Request::Search { text, limit } => {
            if text.trim().is_empty() {
                return Err(UiError::new("invalid", "Enter the text to look for."));
            }
            let request = SearchRequest {
                text,
                limit: limit.clamp(1, 200),
                ..SearchRequest::default()
            };
            let hits = search::search(&state.index, &request, &state.store.usage()?)?;
            Ok(Answer {
                paths: Some(hits.into_iter().map(|h| h.path).collect()),
                ..Answer::default()
            })
        }
        Request::Tag { text, paths } => tag(app, &state, text.trim(), paths),
        Request::OrganizePreview => {
            let moves = organize::evaluate(&state.store.rules()?)?;
            if moves.is_empty() {
                return Ok(say("No files match your rules.".into()));
            }
            let plan = state
                .engine
                .plan(OpRequest::Organize { moves }, &Ctl::default())?;
            Ok(Answer {
                message: Some(format!(
                    "Move {} as your rules say?",
                    files(plan.items.len())
                )),
                plan: Some(plan.id),
                ..Answer::default()
            })
        }
        Request::Organize { plan } => {
            let answer = Confirmation {
                default_policy: ClashPolicy::KeepBoth,
                ..Confirmation::default()
            };
            let out = state.engine.execute(&plan, &answer, &Ctl::default())?;
            events::send(app, "history-changed", ());
            finished("Moved", &[out])
        }
    }
}

fn finished(what: &str, all: &[Outcome]) -> UiResult<Answer> {
    let done: u32 = all.iter().map(|o| o.done).sum();
    match all.iter().flat_map(|o| &o.failed).next() {
        Some(f) if done == 0 => Err(UiError::new(&f.kind, f.message.clone())),
        Some(f) => Ok(say(format!(
            "{what} {}. Some failed: {}",
            files(done as usize),
            f.message
        ))),
        None => Ok(say(format!("{what} {}.", files(done as usize)))),
    }
}

/// True for places where macOS and Shortcuts keep copies that they delete again.
fn is_temporary(path: &Path) -> bool {
    let path = path.canonicalize().unwrap_or_else(|_| path.into());
    let mut parts = path.components().map(|c| c.as_os_str());
    path.starts_with("/private/var/folders")
        || (parts.any(|p| p == "Library")
            && parts.any(|p| p == "tmp" || p == "TemporaryItems" || p == "Caches"))
}

fn tag(app: &AppHandle, state: &AppState, name: &str, paths: Vec<PathBuf>) -> UiResult<Answer> {
    if name.is_empty() || paths.is_empty() {
        return Err(UiError::new("invalid", "Choose files and a tag."));
    }
    // The tag would land on the copy and be lost, while the shortcut reports success.
    if let Some(copy) = paths.iter().find(|p| is_temporary(p)) {
        return Err(UiError::new(
            "invalid",
            format!(
                "Shortcuts passed a temporary copy of “{}”, not the file itself, so nothing was tagged.",
                copy.file_name().unwrap_or_default().to_string_lossy()
            ),
        ));
    }
    // Files that share their tags are changed, and undone, together.
    let mut groups: Vec<(Vec<Tag>, Vec<PathBuf>)> = Vec::new();
    for path in paths {
        let mut all = tags::read(&path)?;
        if all.iter().any(|t| t.name == name) {
            continue;
        }
        all.push(Tag {
            name: name.into(),
            color: 0,
        });
        match groups.iter_mut().find(|(t, _)| *t == all) {
            Some((_, p)) => p.push(path),
            None => groups.push((all, vec![path])),
        }
    }
    let mut done = Vec::new();
    for (tags, paths) in groups {
        let ctl = Ctl::default();
        let plan = state
            .engine
            .plan(OpRequest::SetTags { paths, tags }, &ctl)?;
        done.push(
            state
                .engine
                .execute(&plan.id, &Confirmation::default(), &ctl)?,
        );
    }
    events::send(app, "history-changed", ());
    finished("Tagged", &done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_temporary_copies() {
        for (path, temporary) in [
            ("/private/var/folders/ab/cd/T/photo.jpg", true),
            (
                "/Users/anna/Library/Group Containers/group.is.workflow.shortcuts/tmp/a.pdf",
                true,
            ),
            ("/Users/anna/Documents/tmp/a.pdf", false),
            (
                "/Users/anna/Library/Mobile Documents/com~apple~CloudDocs/a.pdf",
                false,
            ),
        ] {
            assert_eq!(is_temporary(Path::new(path)), temporary, "{path}");
        }
    }
}
