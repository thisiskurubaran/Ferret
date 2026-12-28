//! Copying with verification, and moves that never overwrite.

use crate::error::IoContext;
use crate::platform::Platform;
use crate::task::Ctl;
use crate::{CoreError, Result};
use rustix::fs::{AtFlags, CWD, CloneFlags, RenameFlags};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

/// Renames without ever replacing an existing item.
pub(super) fn rename_no_replace(from: &Path, to: &Path) -> Result<()> {
    match rustix::fs::renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Ok(()) => Ok(()),
        Err(rustix::io::Errno::EXIST) if is_same_item(from, to) => {
            // Only the letter case changes on a case-insensitive volume.
            std::fs::rename(from, to).at(from)
        }
        Err(rustix::io::Errno::NOTSUP | rustix::io::Errno::INVAL) => {
            // Some network and FAT volumes lack an exclusive rename.
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(CoreError::Exists { path: to.into() });
            }
            std::fs::rename(from, to).at(from)
        }
        Err(rustix::io::Errno::EXIST) => Err(CoreError::Exists { path: to.into() }),
        Err(e) => Err(CoreError::io(from, e.into())),
    }
}

fn is_same_item(a: &Path, b: &Path) -> bool {
    matches!((std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)),
        (Ok(a), Ok(b)) if a.dev() == b.dev() && a.ino() == b.ino())
}

/// A file or folder that was copied, with what it looked like at that moment.
pub(super) struct Copied {
    path: PathBuf,
    is_dir: bool,
    size: u64,
    mtime: (i64, i64),
}

pub(super) struct Copier<'a> {
    pub platform: &'a dyn Platform,
    pub ctl: &'a Ctl,
    /// Called with bytes written.
    pub on_bytes: &'a mut dyn FnMut(u64),
    /// Everything copied, parents before children.
    pub manifest: Vec<Copied>,
}

impl Copier<'_> {
    /// Copies `src` to the unused path `dst`, verifying every file.
    pub fn copy(&mut self, src: &Path, dst: &Path) -> Result<()> {
        self.ctl.check()?;
        let meta = std::fs::symlink_metadata(src).at(src)?;
        let kind = meta.file_type();
        self.manifest.push(Copied {
            path: src.into(),
            is_dir: meta.is_dir(),
            size: meta.len(),
            mtime: (meta.mtime(), meta.mtime_nsec()),
        });
        if kind.is_symlink() {
            let target = std::fs::read_link(src).at(src)?;
            std::os::unix::fs::symlink(target, dst).at(dst)
        } else if kind.is_dir() {
            std::fs::create_dir(dst).at(dst)?;
            for item in std::fs::read_dir(src).at(src)? {
                let item = item.at(src)?;
                self.copy(&item.path(), &dst.join(item.file_name()))?;
            }
            self.platform.copy_metadata(src, dst)
        } else if kind.is_file() {
            self.copy_file(src, dst, &meta)
        } else {
            let what = if kind.is_fifo() {
                "a pipe"
            } else {
                "a special file"
            };
            Err(CoreError::Invalid(format!(
                "“{}” is {what} and cannot be copied.",
                src.display()
            )))
        }
    }

    fn copy_file(&mut self, src: &Path, dst: &Path, meta: &std::fs::Metadata) -> Result<()> {
        // On APFS a clone is instant, shares storage and is exact.
        if self
            .platform
            .same_volume(src, dst.parent().unwrap_or(dst))?
        {
            let source = File::open(src).at(src)?;
            if rustix::fs::fclonefileat(&source, CWD, dst, CloneFlags::empty()).is_ok() {
                (self.on_bytes)(meta.len());
                return self.platform.copy_metadata(src, dst);
            }
        }
        let mut input = File::open(src).at(src)?;
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dst)
            .at(dst)?;
        let mut hash = blake3::Hasher::new();
        let mut buf = vec![0u8; 1 << 20];
        let mut copied = 0u64;
        loop {
            self.ctl.check()?;
            let n = input.read(&mut buf).at(src)?;
            if n == 0 {
                break;
            }
            output.write_all(&buf[..n]).at(dst)?;
            hash.update(&buf[..n]);
            copied += n as u64;
            (self.on_bytes)(n as u64);
        }
        output.sync_all().at(dst)?;
        drop(output);
        let after = std::fs::symlink_metadata(src).at(src)?;
        if copied != after.len()
            || after.mtime() != meta.mtime()
            || after.mtime_nsec() != meta.mtime_nsec()
        {
            return Err(CoreError::Changed { path: src.into() });
        }
        if hash_file(dst, self.ctl)? != hash.finalize() {
            return Err(CoreError::VerifyFailed { path: src.into() });
        }
        self.platform.copy_metadata(src, dst)
    }
}

/// Hashes a file in chunks so it can be cancelled.
pub(crate) fn hash_file(path: &Path, ctl: &Ctl) -> Result<blake3::Hash> {
    let mut file = File::open(path).at(path)?;
    let mut hash = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        ctl.check()?;
        let n = file.read(&mut buf).at(path)?;
        if n == 0 {
            return Ok(hash.finalize());
        }
        hash.update(&buf[..n]);
    }
}

/// Removes exactly what was copied. Anything new or changed is kept and reported.
pub(super) fn remove_copied(manifest: &[Copied]) -> Result<()> {
    for item in manifest.iter().filter(|i| !i.is_dir) {
        let m = std::fs::symlink_metadata(&item.path).at(&item.path)?;
        if m.len() != item.size || (m.mtime(), m.mtime_nsec()) != item.mtime {
            return Err(CoreError::Changed {
                path: item.path.clone(),
            });
        }
    }
    for item in manifest.iter().rev() {
        let result = if item.is_dir {
            std::fs::remove_dir(&item.path)
        } else {
            std::fs::remove_file(&item.path)
        };
        result.at(&item.path)?;
    }
    Ok(())
}

/// True when every item below `src` also exists, with the same content, below `dst`.
/// Used after a crash to decide whether finishing a move is safe.
pub(super) fn is_covered_by(src: &Path, dst: &Path, ctl: &Ctl) -> Result<bool> {
    let (Ok(a), Ok(b)) = (
        std::fs::symlink_metadata(src),
        std::fs::symlink_metadata(dst),
    ) else {
        return Ok(false);
    };
    if a.file_type() != b.file_type() {
        return Ok(false);
    }
    if a.is_symlink() {
        return Ok(std::fs::read_link(src).at(src)? == std::fs::read_link(dst).at(dst)?);
    }
    if a.is_dir() {
        for item in std::fs::read_dir(src).at(src)? {
            let item = item.at(src)?;
            if !is_covered_by(&item.path(), &dst.join(item.file_name()), ctl)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    Ok(a.len() == b.len() && hash_file(src, ctl)? == hash_file(dst, ctl)?)
}

/// Builds the removal list for a tree already known to be covered.
pub(super) fn manifest_of(path: &Path, out: &mut Vec<Copied>) -> Result<()> {
    let m = std::fs::symlink_metadata(path).at(path)?;
    out.push(Copied {
        path: path.into(),
        is_dir: m.is_dir(),
        size: m.len(),
        mtime: (m.mtime(), m.mtime_nsec()),
    });
    if m.is_dir() {
        for item in std::fs::read_dir(path).at(path)? {
            manifest_of(&item.at(path)?.path(), out)?;
        }
    }
    Ok(())
}

/// Deletes one of Ferret's own partial results. Refuses any other name.
pub(super) fn remove_partial(path: &Path) -> Result<()> {
    let ours = path
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with(super::run::PARTIAL_PREFIX));
    if !ours {
        return Err(CoreError::Invalid(format!(
            "“{}” is not a partial copy.",
            path.display()
        )));
    }
    match std::fs::symlink_metadata(path) {
        Err(_) => Ok(()),
        Ok(m) if m.is_dir() => {
            make_writable(path);
            std::fs::remove_dir_all(path).at(path)
        }
        Ok(_) => std::fs::remove_file(path).at(path),
    }
}

/// Copied folders may be read-only, which would stop their own removal.
fn make_writable(dir: &Path) {
    let _ = rustix::fs::chmodat(CWD, dir, rustix::fs::Mode::RWXU, AtFlags::empty());
    if let Ok(items) = std::fs::read_dir(dir) {
        for item in items.flatten() {
            if item.file_type().is_ok_and(|t| t.is_dir()) {
                make_writable(&item.path());
            }
        }
    }
}
