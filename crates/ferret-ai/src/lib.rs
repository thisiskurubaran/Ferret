//! Local AI through Ollama on this Mac.
//!
//! Nothing is sent to a cloud service: the client only talks to a loopback address and
//! refuses Ollama's cloud models. Text from files is untrusted; answers are shown as
//! text and never start an action.
#![forbid(unsafe_code)]

pub mod ask;
pub mod client;
pub mod embed;
pub mod models;

/// AI errors.
#[derive(Debug, thiserror::Error)]
pub enum AiError {
    /// Error from the core, including cancellation.
    #[error(transparent)]
    Core(#[from] ferret_core::CoreError),
    /// Ollama does not answer.
    #[error("Ollama is not running on this Mac.")]
    NotRunning,
    /// The model runs in the cloud.
    #[error("“{0}” runs in Ollama's cloud. Ferret only uses models on this Mac.")]
    CloudModel(String),
    /// The model configuration is wrong.
    #[error("models.toml: {0}")]
    Config(String),
    /// Not enough space for a download.
    #[error("“{model}” needs {need} GB of free disk space; {free} GB are free.")]
    DiskSpace {
        /// Model.
        model: String,
        /// Required.
        need: u64,
        /// Available.
        free: u64,
    },
    /// Ollama or the registry reported a problem.
    #[error("Ollama: {0}")]
    Ollama(String),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, AiError>;
