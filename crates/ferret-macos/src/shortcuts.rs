//! Actions for Apple's Shortcuts app. The Swift part is in `swift/Intents.swift`.

use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString, c_char};
use std::path::PathBuf;
use std::sync::OnceLock;

/// What a shortcut asks Ferret to do.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    /// Find files.
    Search {
        /// Text to look for.
        text: String,
        /// Most files to return.
        limit: u32,
    },
    /// Add a tag.
    Tag {
        /// Tag name.
        text: String,
        /// Files.
        paths: Vec<PathBuf>,
    },
    /// Say what the organizing rules would do.
    OrganizePreview,
    /// Run the plan the user agreed to.
    Organize {
        /// Plan from [`Request::OrganizePreview`].
        plan: String,
    },
}

/// The answer to a shortcut.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Answer {
    /// Why it failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Text for the user.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Files found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paths: Option<Vec<PathBuf>>,
    /// Plan that needs the user's agreement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
}

type Handler = Box<dyn Fn(Request) -> Answer + Send + Sync>;
static HANDLER: OnceLock<Handler> = OnceLock::new();

unsafe extern "C" {
    fn ferret_shortcuts_start(handler: extern "C" fn(*const c_char) -> *mut c_char);
}

fn answer(json: &str) -> String {
    let answer = match (HANDLER.get(), serde_json::from_str(json)) {
        (Some(handler), Ok(request)) => {
            // A panic must not unwind into Swift.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(request)))
                .unwrap_or_else(|_| failed("Ferret had an internal error."))
        }
        (_, Err(_)) => failed("Ferret does not know this action."),
        (None, _) => failed("Ferret is still starting. Try again."),
    };
    serde_json::to_string(&answer).unwrap_or_default()
}

fn failed(why: &str) -> Answer {
    Answer {
        error: Some(why.into()),
        ..Answer::default()
    }
}

extern "C" fn called(json: *const c_char) -> *mut c_char {
    // SAFETY: Swift passes a NUL-terminated string that lives during the call.
    let json = unsafe { CStr::from_ptr(json) }.to_string_lossy();
    let text = CString::new(answer(&json)).unwrap_or_default();
    // SAFETY: the string is NUL-terminated. Swift frees the copy with `free`.
    unsafe { libc::strdup(text.as_ptr()) }
}

/// Answers shortcuts with `handler`, which is called from background threads. Call once
/// at start.
pub fn start(handler: impl Fn(Request) -> Answer + Send + Sync + 'static) {
    let _ = HANDLER.set(Box::new(handler));
    // SAFETY: the function only stores the pointer, which is valid for the whole run.
    unsafe { ferret_shortcuts_start(called) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_and_reports_errors() {
        start(|r| match r {
            Request::Search { text, limit } => Answer {
                message: Some(format!("{text} {limit}")),
                ..Answer::default()
            },
            _ => panic!("internal"),
        });
        assert_eq!(
            answer(r#"{"action":"search","text":"a","limit":3}"#),
            r#"{"message":"a 3"}"#
        );
        assert!(answer(r#"{"action":"organize_preview"}"#).contains("internal error"));
        assert!(answer(r#"{"action":"delete"}"#).contains("does not know"));
        assert!(answer("junk").contains("error"));
    }
}
