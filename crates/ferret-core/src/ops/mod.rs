//! Every change to the file system goes through here: preview, confirm, journal,
//! execute, verify, undo.
//!
//! 1. [`Engine::plan`] checks a request and returns a [`Plan`] without changing anything.
//! 2. The user confirms, choosing what to do about name clashes.
//! 3. [`Engine::execute`] journals each step before running it.
//! 4. [`Engine::undo`] reverses a batch; [`Engine::recover`] repairs one that was
//!    interrupted by a crash.

mod access;
mod archive;
mod convert;
mod copy;
mod delete;
mod origin;
mod plan;
pub use plan::free_space;
mod rename;
mod run;

pub use access::{Access, Rights};
pub use archive::{Lock, lock as archive_lock};
pub use convert::{Conversion, ImageFormat, Pages};
pub use plan::is_protected;
pub use rename::{CaseChange, RenameSpec, preview as preview_rename};

use crate::journal::{Action, Journal};
use crate::platform::Platform;
use crate::tags::Tag;
use crate::{CoreError, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ts_rs::TS;

/// One explicit move, used by organizing rules.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct MovePair {
    /// Item to move.
    pub source: PathBuf,
    /// Folder to move it into. Created when missing.
    pub dest_dir: PathBuf,
    /// Why, shown in the preview.
    pub reason: String,
}

/// One file or folder to bring to an exact place, used when comparing folders.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct SyncPair {
    /// Item to copy.
    pub source: PathBuf,
    /// Path it gets. An item already there goes to the Trash if the user agrees.
    pub target: PathBuf,
}

/// A password. It is never shown in logs and never stored.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(export)]
pub struct Secret(String);

impl Secret {
    /// Wraps a password.
    pub fn new(password: impl Into<String>) -> Self {
        Self(password.into())
    }

    /// The password itself.
    pub(crate) fn reveal(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// A change the user asked for.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
#[ts(export)]
pub enum OpRequest {
    /// Copy items into a folder.
    Copy {
        /// Items.
        sources: Vec<PathBuf>,
        /// Destination folder.
        dest_dir: PathBuf,
    },
    /// Copy items next to themselves.
    Duplicate {
        /// Items.
        paths: Vec<PathBuf>,
    },
    /// Move items into a folder.
    Move {
        /// Items.
        sources: Vec<PathBuf>,
        /// Destination folder.
        dest_dir: PathBuf,
    },
    /// Move items into different folders.
    Organize {
        /// Moves.
        moves: Vec<MovePair>,
    },
    /// Rename one item.
    Rename {
        /// Item.
        path: PathBuf,
        /// New name.
        new_name: String,
    },
    /// Rename many items with one pattern.
    BulkRename {
        /// Items, in numbering order.
        paths: Vec<PathBuf>,
        /// Pattern.
        spec: RenameSpec,
    },
    /// Create a folder.
    NewFolder {
        /// Parent folder.
        parent: PathBuf,
        /// Name.
        name: String,
    },
    /// Create a zip archive.
    Compress {
        /// Items.
        sources: Vec<PathBuf>,
        /// Folder for the archive.
        dest_dir: PathBuf,
        /// Archive name; `.zip` is added when missing.
        name: String,
        /// Encrypts the contents with AES-256.
        #[serde(default)]
        #[ts(optional)]
        password: Option<Secret>,
    },
    /// Unpack an archive into a new folder.
    Extract {
        /// Archive.
        archive: PathBuf,
        /// Parent of the new folder.
        dest_dir: PathBuf,
        /// Password of an encrypted archive.
        #[serde(default)]
        #[ts(optional)]
        password: Option<Secret>,
    },
    /// Move items to the Trash.
    Trash {
        /// Items.
        paths: Vec<PathBuf>,
        /// Reason per path, for example the cleanup rule.
        #[serde(default)]
        reasons: HashMap<PathBuf, String>,
    },
    /// Move items from the Trash to where they were before.
    PutBack {
        /// Items directly in the Trash.
        paths: Vec<PathBuf>,
    },
    /// Write an alias next to each item.
    MakeAlias {
        /// Items.
        paths: Vec<PathBuf>,
    },
    /// Create a file.
    NewFile {
        /// Folder.
        parent: PathBuf,
        /// Name. A free one is used when it is taken.
        name: String,
        /// File to start from. Without one the new file is empty.
        template: Option<PathBuf>,
    },
    /// Change who may read and change items.
    SetAccess {
        /// Items.
        paths: Vec<PathBuf>,
        /// New permissions.
        access: Access,
        /// Also for everything inside folders.
        inside: bool,
    },
    /// Delete everything in the Trash for good. This cannot be undone.
    EmptyTrash,
    /// Replace Finder tags.
    SetTags {
        /// Items.
        paths: Vec<PathBuf>,
        /// New tags.
        tags: Vec<Tag>,
    },
    /// Copy chosen items from one compared folder to the other.
    Sync {
        /// Copies.
        copies: Vec<SyncPair>,
    },
    /// Write converted versions next to the originals, which stay.
    Convert {
        /// Files.
        sources: Vec<PathBuf>,
        /// What to make.
        to: Conversion,
    },
    /// Remove local copies of files that are completely in iCloud.
    Evict {
        /// Files, or folders whose files are meant.
        paths: Vec<PathBuf>,
    },
}

/// What to do when the target name is taken. There is no silent overwrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ClashPolicy {
    /// Leave both items alone.
    #[default]
    Skip,
    /// Give the new item a free name.
    KeepBoth,
    /// Move the existing item to the Trash first.
    Replace,
}

/// The item already at a target path.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Clash {
    /// True when it is a folder.
    pub is_dir: bool,
    /// Its size.
    pub size: u64,
    /// Its modification time.
    pub modified: i64,
}

/// One line of a preview.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct PlanItem {
    /// Index within the plan.
    pub id: u32,
    /// What will happen.
    pub action: Action,
    /// Item affected.
    pub source: Option<PathBuf>,
    /// Where it will go.
    pub target: Option<PathBuf>,
    /// Bytes involved.
    pub bytes: u64,
    /// Files involved.
    pub files: u64,
    /// Name clash, if any.
    pub clash: Option<Clash>,
    /// Why this item is included.
    pub reason: Option<String>,
}

/// A preview. Nothing has changed yet.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Plan {
    /// Identifier to pass to [`Engine::execute`].
    pub id: String,
    /// Description.
    pub title: String,
    /// Lines.
    pub items: Vec<PlanItem>,
    /// Total bytes.
    pub total_bytes: u64,
    /// Number of name clashes.
    pub clashes: u32,
    /// Things the user should know first.
    pub warnings: Vec<String>,
}

/// The user's answer to a preview.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Confirmation {
    /// Policy for clashes without their own answer.
    #[serde(default)]
    pub default_policy: ClashPolicy,
    /// Policy per plan item.
    #[serde(default)]
    pub policies: HashMap<u32, ClashPolicy>,
    /// Plan items to leave out.
    #[serde(default)]
    pub excluded: HashSet<u32>,
}

/// What happened to one item.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct ItemError {
    /// Item.
    pub path: PathBuf,
    /// Message.
    pub message: String,
    /// Error kind, see [`CoreError::kind`].
    pub kind: String,
}

/// Result of executing or undoing.
#[derive(Debug, Clone, Default, Serialize, TS)]
#[ts(export)]
pub struct Outcome {
    /// Journal batch, usable for undo.
    pub batch: Option<i64>,
    /// Items changed.
    pub done: u32,
    /// Items skipped because of a clash or the user's choice.
    pub skipped: u32,
    /// Items that failed. The originals were kept.
    pub failed: Vec<ItemError>,
    /// Paths that now exist because of this.
    pub created: Vec<PathBuf>,
    /// True when the user stopped it.
    pub cancelled: bool,
    /// Things the user should know, for example links that were not extracted.
    pub notes: Vec<String>,
}

impl Outcome {
    pub(crate) fn fail(&mut self, path: &Path, e: &CoreError) {
        self.failed.push(ItemError {
            path: path.to_path_buf(),
            message: e.to_string(),
            kind: e.kind().into(),
        });
    }
}

/// Identity of a source at preview time, compared again before acting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stamp {
    dev: u64,
    ino: u64,
    /// Size and modification time; only for files, since folders change freely.
    file: Option<(u64, i64, i64)>,
}

/// What an operation needs besides the items of its preview.
#[derive(Default)]
pub(crate) struct Details {
    pub tags: Vec<Tag>,
    pub conversion: Option<Conversion>,
    /// Pages for single items of a split PDF.
    pub parts: HashMap<u32, Conversion>,
    pub password: Option<Secret>,
    /// New permissions, and whether they are for everything inside too.
    pub access: Option<(Access, bool)>,
}

pub(crate) struct StoredPlan {
    pub plan: Plan,
    pub stamps: HashMap<u32, Stamp>,
    pub details: Details,
}

const MAX_OPEN_PLANS: usize = 32;

/// Plans, runs and reverses changes.
pub struct Engine {
    pub(crate) journal: Arc<Journal>,
    pub(crate) platform: Arc<dyn Platform>,
    plans: Mutex<Vec<StoredPlan>>,
    /// Only one batch changes the file system at a time.
    pub(crate) running: Mutex<()>,
}

impl Engine {
    /// Creates an engine.
    pub fn new(journal: Arc<Journal>, platform: Arc<dyn Platform>) -> Self {
        Self {
            journal,
            platform,
            plans: Mutex::default(),
            running: Mutex::default(),
        }
    }

    /// The journal.
    pub fn journal(&self) -> &Journal {
        &self.journal
    }

    pub(crate) fn keep(&self, stored: StoredPlan) -> Plan {
        let plan = stored.plan.clone();
        let mut plans = self.plans.lock();
        if plans.len() >= MAX_OPEN_PLANS {
            plans.remove(0);
        }
        plans.push(stored);
        plan
    }

    pub(crate) fn take(&self, id: &str) -> Result<StoredPlan> {
        let mut plans = self.plans.lock();
        let at = plans
            .iter()
            .position(|p| p.plan.id == id)
            .ok_or_else(|| CoreError::Invalid("This preview has expired. Try again.".into()))?;
        Ok(plans.remove(at))
    }

    /// Discards a preview the user declined.
    pub fn discard(&self, id: &str) {
        self.plans.lock().retain(|p| p.plan.id != id);
    }
}
