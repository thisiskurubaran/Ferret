//! Errors sent to the interface.

use serde::Serialize;
use ts_rs::TS;

/// An error the interface can show. `kind` selects help such as a settings button.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct UiError {
    /// Stable name.
    pub kind: String,
    /// Message for the user.
    pub message: String,
}

/// Result of a command.
pub type UiResult<T> = Result<T, UiError>;

impl UiError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            kind: kind.into(),
            message: message.into(),
        }
    }
}

impl From<ferret_core::CoreError> for UiError {
    fn from(e: ferret_core::CoreError) -> Self {
        Self::new(e.kind(), e.to_string())
    }
}

impl From<ferret_macos::MacError> for UiError {
    fn from(e: ferret_macos::MacError) -> Self {
        let kind = match e {
            ferret_macos::MacError::AccessibilityDenied => "accessibility",
            _ => "system",
        };
        Self::new(kind, e.to_string())
    }
}

impl From<ferret_clean::CleanError> for UiError {
    fn from(e: ferret_clean::CleanError) -> Self {
        match e {
            ferret_clean::CleanError::Core(e) => e.into(),
            e => Self::new("cleanup", e.to_string()),
        }
    }
}

impl From<ferret_plugins::PluginError> for UiError {
    fn from(e: ferret_plugins::PluginError) -> Self {
        match e {
            ferret_plugins::PluginError::Core(e) => e.into(),
            ferret_plugins::PluginError::NotApproved(_) => Self::new("not_approved", e.to_string()),
            e => Self::new("plugin", e.to_string()),
        }
    }
}

impl From<ferret_ai::AiError> for UiError {
    fn from(e: ferret_ai::AiError) -> Self {
        match e {
            ferret_ai::AiError::Core(e) => e.into(),
            e => Self::new("ai", e.to_string()),
        }
    }
}

impl From<tauri::Error> for UiError {
    fn from(e: tauri::Error) -> Self {
        Self::new("app", e.to_string())
    }
}
