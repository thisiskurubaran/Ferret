//! Cleanup scanners. They only find things: every removal is an operation of
//! `ferret-core`, with preview, confirmation, journal and undo.
#![forbid(unsafe_code)]

pub mod login_items;
pub mod malware;
pub mod monitor;
pub mod rules;
pub mod scanners;
pub mod suggest;
pub mod uninstaller;

/// Errors from scanners.
#[derive(Debug, thiserror::Error)]
pub enum CleanError {
    /// Error from the core, including cancellation.
    #[error(transparent)]
    Core(#[from] ferret_core::CoreError),
    /// A cleanup rule is wrong.
    #[error("Cleanup rule “{id}”: {problem}")]
    Rule {
        /// Rule or file.
        id: String,
        /// What is wrong.
        problem: String,
    },
    /// The app cannot be uninstalled.
    #[error("{0}")]
    Refused(String),
    /// ClamAV failed.
    #[error("ClamAV: {0}")]
    Clam(String),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, CleanError>;
