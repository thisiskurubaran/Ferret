//! Cancellation and progress for long-running work.

use crate::{CoreError, Result};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use ts_rs::TS;

/// A progress report.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct Progress {
    /// Units finished (bytes for file operations, items for scans).
    pub done: u64,
    /// Units expected, or 0 when unknown.
    pub total: u64,
    /// What is being worked on.
    pub message: String,
}

/// Threads that look at files. They mostly wait for the disk, so they are kept apart from
/// the ones that answer searches.
static WALKERS: LazyLock<Option<rayon::ThreadPool>> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    rayon::ThreadPoolBuilder::new()
        .num_threads(cores.min(8))
        .thread_name(|i| format!("files-{i}"))
        .build()
        .ok()
});

/// Runs `work` where its `rayon` calls use the threads meant for looking at many files.
pub fn on_walkers<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    match &*WALKERS {
        Some(pool) => pool.install(work),
        None => work(),
    }
}

type Sink = Arc<dyn Fn(Progress) + Send + Sync>;

/// Handle passed to long tasks. Cloning shares the same cancel flag.
#[derive(Clone)]
pub struct Ctl {
    cancel: Arc<AtomicBool>,
    sink: Sink,
}

impl Default for Ctl {
    fn default() -> Self {
        Self::new(|_| {})
    }
}

impl Ctl {
    /// Creates a handle that reports to `sink`.
    pub fn new(sink: impl Fn(Progress) + Send + Sync + 'static) -> Self {
        Self {
            cancel: Arc::default(),
            sink: Arc::new(sink),
        }
    }

    /// Requests cancellation.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// True once cancellation was requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Returns [`CoreError::Cancelled`] once cancellation was requested.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(CoreError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Sends a progress report.
    pub fn report(&self, done: u64, total: u64, message: impl Into<String>) {
        (self.sink)(Progress {
            done,
            total,
            message: message.into(),
        });
    }
}
