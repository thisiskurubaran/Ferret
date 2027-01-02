//! Hooks for native behaviour the core needs but cannot implement safely itself.

use crate::ops::Conversion;
use crate::task::Ctl;
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Moments inside an operation where a crash would matter. Used by tests to
/// simulate one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checkpoint {
    /// The partial copy is complete but not yet at its final name.
    BeforePlace,
    /// The item is at its final name but the journal does not know yet.
    AfterPlace,
    /// A cross-volume copy is verified and journaled; the source still exists.
    BeforeRemoveSource,
}

/// Where the contents of a file are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudState {
    /// Not an iCloud file.
    Local,
    /// Only in iCloud.
    OnlyInCloud,
    /// On this Mac, and iCloud does not have the latest version yet.
    NotUploaded,
    /// Both on this Mac and in iCloud.
    Both,
}

/// A moment in the change history of a disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moment {
    /// Number of the latest change.
    pub event: u64,
    /// Identifies the history. It changes when the system starts a new one.
    pub history: String,
}

/// A folder in which something changed.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Change {
    /// The folder.
    pub folder: PathBuf,
    /// Folders below it may have changed too, without a mention of their own.
    pub below: bool,
}

/// What the index asks of the system it runs on. The defaults suit any system.
pub trait Host: Send + Sync {
    /// The present moment, if the system keeps a dependable history for all of `roots`.
    fn moment(&self, _roots: &[PathBuf]) -> Option<Moment> {
        None
    }

    /// Folders below `roots` in which something changed since `then`. `None` when the
    /// history has gaps, so that everything has to be looked at.
    fn changed_since(&self, _roots: &[PathBuf], _then: &Moment) -> Option<Vec<Change>> {
        None
    }

    /// True on battery or in Low Power Mode.
    fn saves_energy(&self) -> bool {
        false
    }

    /// Lets the user's own work go before the calling thread. `least` also keeps it on
    /// the processor cores that use the least energy.
    fn yield_thread(&self, _least: bool) {}
}

/// A host without special abilities.
pub struct PlainHost;

impl Host for PlainHost {}

fn foreign(path: &Path, inside: bool) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !m.is_dir() {
        return false;
    }
    let writable = rustix::fs::access(path, rustix::fs::Access::WRITE_OK).is_ok();
    if m.uid() != rustix::process::getuid().as_raw() && !writable {
        return true;
    }
    inside
        && std::fs::read_dir(path)
            .into_iter()
            .flatten()
            .flatten()
            .any(|i| i.file_type().is_ok_and(|t| t.is_dir()) && foreign(&i.path(), true))
}

/// Native file system services.
pub trait Platform: Send + Sync {
    /// Moves `path` to the Trash and returns where it ended up.
    fn trash(&self, path: &Path) -> Result<PathBuf>;

    /// The folders that together are the user's Trash: one per disk, and one in iCloud Drive.
    fn trash_folders(&self) -> Vec<PathBuf> {
        vec![]
    }

    /// True when `path` is a folder of another owner, such as an app from the App Store, that
    /// this user may not move. With `inside`, folders below it count too.
    fn is_foreign(&self, path: &Path, inside: bool) -> bool {
        foreign(path, inside)
    }

    /// Makes the user the owner of `paths` and everything in them. The system asks for an
    /// administrator's password.
    fn take_ownership(&self, _paths: &[PathBuf]) -> Result<()> {
        Err(CoreError::Invalid(
            "An administrator has to allow this.".into(),
        ))
    }

    /// Copies permissions, extended attributes, ACLs and dates from `src` to `dst`.
    fn copy_metadata(&self, src: &Path, dst: &Path) -> Result<()>;

    /// True when both paths live on the same volume, so a rename is possible.
    fn same_volume(&self, a: &Path, b: &Path) -> Result<bool> {
        use crate::error::IoContext;
        use std::os::unix::fs::MetadataExt;
        let a_dev = std::fs::symlink_metadata(a).at(a)?.dev();
        let b_dev = std::fs::symlink_metadata(b).at(b)?.dev();
        Ok(a_dev == b_dev)
    }

    /// Says whether a file is in iCloud.
    fn cloud_state(&self, _path: &Path) -> Result<CloudState> {
        Ok(CloudState::Local)
    }

    /// Removes the local copy of a file that is completely in iCloud.
    fn evict(&self, _path: &Path) -> Result<()> {
        Err(CoreError::Invalid("iCloud is not available.".into()))
    }

    /// Starts downloading a file from iCloud.
    fn download(&self, _path: &Path) -> Result<()> {
        Err(CoreError::Invalid("iCloud is not available.".into()))
    }

    /// Writes a converted version of `sources` to the unused path `out`.
    fn convert(
        &self,
        _sources: &[PathBuf],
        _to: &Conversion,
        _out: &Path,
        _ctl: &Ctl,
    ) -> Result<()> {
        Err(CoreError::Invalid("Files cannot be converted here.".into()))
    }

    /// Number of pages of a PDF.
    fn pdf_pages(&self, _path: &Path) -> Result<u32> {
        Err(CoreError::Invalid("PDF files cannot be read here.".into()))
    }

    /// Writes an alias that leads to `original` to the unused path `out`.
    fn make_alias(&self, original: &Path, out: &Path) -> Result<()> {
        use crate::error::IoContext;
        std::os::unix::fs::symlink(original, out).at(out)
    }

    /// Called at each [`Checkpoint`]. Does nothing outside tests.
    fn checkpoint(&self, _point: Checkpoint) {}
}

/// A platform that trashes into a chosen directory and copies metadata with
/// portable calls. Meant for tests and tools that must never touch the real Trash.
#[derive(Debug, Clone)]
pub struct DirPlatform {
    trash_dir: PathBuf,
}

impl DirPlatform {
    /// Uses `trash_dir` as the Trash. It is created on first use.
    pub fn new(trash_dir: impl Into<PathBuf>) -> Self {
        Self {
            trash_dir: trash_dir.into(),
        }
    }
}

impl Platform for DirPlatform {
    fn trash(&self, path: &Path) -> Result<PathBuf> {
        use crate::error::IoContext;
        std::fs::create_dir_all(&self.trash_dir).at(&self.trash_dir)?;
        let name = path
            .file_name()
            .ok_or_else(|| crate::CoreError::Invalid("Path has no name.".into()))?;
        let dest = crate::files::unique_path(&self.trash_dir.join(name));
        std::fs::rename(path, &dest).at(path)?;
        Ok(dest)
    }

    fn trash_folders(&self) -> Vec<PathBuf> {
        vec![self.trash_dir.clone()]
    }

    fn copy_metadata(&self, src: &Path, dst: &Path) -> Result<()> {
        use crate::error::IoContext;
        let meta = std::fs::symlink_metadata(src).at(src)?;
        for name in xattr::list(src).at(src)? {
            if let Some(value) = xattr::get(src, &name).at(src)? {
                // Some system attributes are read-only; losing them is not data loss.
                let _ = xattr::set(dst, &name, &value);
            }
        }
        std::fs::set_permissions(dst, meta.permissions()).at(dst)?;
        let times = std::fs::FileTimes::new()
            .set_accessed(meta.accessed().at(src)?)
            .set_modified(meta.modified().at(src)?);
        std::fs::set_times(dst, times).at(dst)
    }
}
