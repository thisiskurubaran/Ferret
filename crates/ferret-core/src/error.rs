//! Typed errors shared by the core.

use std::io;
use std::path::{Path, PathBuf};

/// Result alias used across the crate.
pub type Result<T, E = CoreError> = std::result::Result<T, E>;

/// Everything that can go wrong in the core.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    /// macOS or file permissions refused access.
    #[error(
        "Ferret is not allowed to access “{}”. Check the item's permissions, or allow Ferret in System Settings › Privacy & Security.",
        .path.display()
    )]
    Permission {
        /// Path that was refused.
        path: PathBuf,
    },
    /// The item is gone.
    #[error("“{}” no longer exists.", .path.display())]
    NotFound {
        /// Missing path.
        path: PathBuf,
    },
    /// Something is already there and overwriting is never implicit.
    #[error("“{}” already exists.", .path.display())]
    Exists {
        /// Occupied path.
        path: PathBuf,
    },
    /// Any other I/O failure.
    #[error("“{}”: {source}", .path.display())]
    Io {
        /// Path being worked on.
        path: PathBuf,
        /// Cause.
        source: io::Error,
    },
    /// The copy did not match the original.
    #[error("The copy of “{}” did not match the original. The original was kept.", .path.display())]
    VerifyFailed {
        /// Source path.
        path: PathBuf,
    },
    /// The item changed after the preview was made.
    #[error("“{}” changed since the preview. Nothing was done to it.", .path.display())]
    Changed {
        /// Changed path.
        path: PathBuf,
    },
    /// A location Ferret refuses to move or trash.
    #[error("“{}” is protected and cannot be moved, renamed or trashed.", .path.display())]
    Protected {
        /// Protected path.
        path: PathBuf,
    },
    /// The request itself is wrong.
    #[error("{0}")]
    Invalid(String),
    /// The archive is damaged or unsafe.
    #[error("Archive problem: {0}")]
    Archive(String),
    /// The archive is encrypted and no password was given.
    #[error("This archive is protected by a password.")]
    PasswordNeeded,
    /// The password does not open the archive.
    #[error("This is not the password of the archive.")]
    WrongPassword,
    /// The user stopped the task.
    #[error("Cancelled.")]
    Cancelled,
    /// Database failure.
    #[error("Database error: {0}")]
    Db(#[from] rusqlite::Error),
    /// Full-text index failure.
    #[error("Search index error: {0}")]
    Index(#[from] tantivy::TantivyError),
    /// Stored JSON could not be read.
    #[error("Stored data could not be read: {0}")]
    Json(#[from] serde_json::Error),
}

impl CoreError {
    /// Wraps an I/O error, giving permission and missing-file errors their own variant.
    pub fn io(path: impl AsRef<Path>, source: io::Error) -> Self {
        let path = path.as_ref().to_path_buf();
        match source.kind() {
            io::ErrorKind::PermissionDenied => Self::Permission { path },
            io::ErrorKind::NotFound => Self::NotFound { path },
            io::ErrorKind::AlreadyExists => Self::Exists { path },
            _ => Self::Io { path, source },
        }
    }

    /// Stable machine-readable name, used by the UI to pick a message or an action.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Permission { .. } => "permission",
            Self::NotFound { .. } => "not_found",
            Self::Exists { .. } => "exists",
            Self::Io { .. } => "io",
            Self::VerifyFailed { .. } => "verify_failed",
            Self::Changed { .. } => "changed",
            Self::Protected { .. } => "protected",
            Self::Invalid(_) => "invalid",
            Self::Archive(_) => "archive",
            Self::PasswordNeeded => "password_needed",
            Self::WrongPassword => "wrong_password",
            Self::Cancelled => "cancelled",
            Self::Db(_) => "database",
            Self::Index(_) => "index",
            Self::Json(_) => "json",
        }
    }
}

/// Adds a path to an [`io::Result`].
pub trait IoContext<T> {
    /// Converts the error with [`CoreError::io`].
    fn at(self, path: impl AsRef<Path>) -> Result<T>;
}

impl<T> IoContext<T> for io::Result<T> {
    fn at(self, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|e| CoreError::io(path, e))
    }
}
