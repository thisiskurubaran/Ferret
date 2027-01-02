//! Safe wrappers around the macOS APIs Ferret needs.
//!
//! This is the only crate in the workspace that may contain `unsafe` code, and every
//! block states why it is sound.
#![deny(clippy::undocumented_unsafe_blocks)]

pub mod accessibility;
pub mod alias;
mod convert;
pub mod finder;
pub mod host;
pub mod image;
pub mod login;
pub mod notify;
pub mod pasteboard;
pub mod photos;
pub mod platform;
pub mod quicklook;
pub mod servers;
pub mod share;
pub mod shortcuts;
pub mod system;
pub mod text;
pub mod windows;
pub mod workspace;

use std::path::{Path, PathBuf};

/// Errors from native calls.
#[derive(Debug, thiserror::Error)]
pub enum MacError {
    /// The system reported a failure.
    #[error("{0}")]
    System(String),
    /// Accessibility access is needed and not granted.
    #[error(
        "This feature needs Accessibility access. Allow Ferret in System Settings › Privacy & Security › Accessibility."
    )]
    AccessibilityDenied,
    /// Called from the wrong thread.
    #[error("This must run on the main thread.")]
    NotMainThread,
}

impl From<MacError> for ferret_core::CoreError {
    fn from(e: MacError) -> Self {
        Self::Invalid(e.to_string())
    }
}

/// Result alias.
pub type Result<T> = std::result::Result<T, MacError>;

fn ns_error(e: &objc2_foundation::NSError) -> MacError {
    MacError::System(e.localizedDescription().to_string())
}

fn url(path: &Path) -> objc2::rc::Retained<objc2_foundation::NSURL> {
    objc2_foundation::NSURL::fileURLWithPath(&objc2_foundation::NSString::from_str(
        &path.to_string_lossy(),
    ))
}

fn path_of(url: &objc2_foundation::NSURL) -> Option<PathBuf> {
    url.path().map(|p| PathBuf::from(p.to_string()))
}
