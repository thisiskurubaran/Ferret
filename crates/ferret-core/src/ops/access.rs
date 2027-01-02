//! Who may read and change an item.

use crate::error::IoContext;
use crate::task::Ctl;
use crate::{CoreError, Result};
use rustix::fs::{AtFlags, CWD, Mode, chmodat};
use serde::{Deserialize, Serialize};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// More items than this are refused, because all old values are kept for undo.
const MOST: usize = 200_000;

/// What one group of people may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Rights {
    /// See the contents.
    pub read: bool,
    /// Change the contents.
    pub write: bool,
}

/// New permissions of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Access {
    /// The owner.
    pub owner: Rights,
    /// Members of the item's group.
    pub group: Rights,
    /// Everyone else.
    pub others: Rights,
    /// Whether a file can be run as a program. `None` leaves that as it is.
    pub run: Option<bool>,
}

impl Access {
    /// The new mode for an item that has `old`. A folder can be opened by those who may read
    /// it. Special bits stay.
    fn mode(&self, old: u32, is_dir: bool) -> u32 {
        let mut mode = old & 0o7000;
        for (rights, shift) in [(self.owner, 6), (self.group, 3), (self.others, 0)] {
            let run = match self.run {
                _ if is_dir => true,
                Some(run) => run,
                // Someone who could not read it before may run it if the owner may.
                None => old & 0o100 != 0,
            };
            let bits = u32::from(rights.read) << 2
                | u32::from(rights.write) << 1
                | u32::from(rights.read && run);
            mode |= bits << shift;
        }
        mode
    }
}

/// One changed item: its path below the chosen one, the old and the new mode.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Changed(PathBuf, u32, u32);

fn mode_of(path: &Path) -> Result<u32> {
    let m = std::fs::symlink_metadata(path).at(path)?;
    Ok(m.permissions().mode() & 0o7777)
}

fn set(path: &Path, mode: u32) -> Result<()> {
    // Never follows a link that took the place of the item.
    let bits = Mode::from_raw_mode(mode as _);
    chmodat(CWD, path, bits, AtFlags::SYMLINK_NOFOLLOW).map_err(|e| CoreError::io(path, e.into()))
}

/// What would change at `path`, and with `inside` also below it. Also says how many folders
/// could not be opened. Folders come after what they hold, so that taking away the right to
/// open one does not get in the way.
pub(super) fn changes(
    path: &Path,
    access: &Access,
    inside: bool,
    ctl: &Ctl,
) -> Result<(Vec<Changed>, usize)> {
    let top = std::fs::symlink_metadata(path).at(path)?;
    if top.is_symlink() {
        return Err(CoreError::Invalid(format!(
            "“{}” is a link. Change the permissions of the original.",
            path.display()
        )));
    }
    let (mut out, mut closed) = (vec![], 0);
    let mut open = vec![(PathBuf::new(), top)];
    while let Some((rel, meta)) = open.pop() {
        ctl.check()?;
        let old = meta.permissions().mode() & 0o7777;
        let new = access.mode(old, meta.is_dir());
        if meta.is_dir() && inside {
            let dir = if rel.as_os_str().is_empty() {
                path.to_path_buf()
            } else {
                path.join(&rel)
            };
            match std::fs::read_dir(&dir) {
                Ok(items) => {
                    for item in items.flatten() {
                        let Ok(m) = item.metadata() else { continue };
                        if m.is_dir() || m.is_file() {
                            open.push((rel.join(item.file_name()), m));
                        }
                    }
                }
                Err(_) => closed += 1,
            }
        }
        if old != new {
            out.push(Changed(rel, old, new));
        }
        if out.len() + open.len() > MOST {
            return Err(CoreError::Invalid(
                "This folder holds too many items to change at once. Choose a smaller one.".into(),
            ));
        }
    }
    out.reverse();
    Ok((out, closed))
}

fn full(path: &Path, rel: &Path) -> PathBuf {
    if rel.as_os_str().is_empty() {
        path.to_path_buf()
    } else {
        path.join(rel)
    }
}

/// Makes all changes, or none when one fails.
pub(super) fn apply(path: &Path, all: &[Changed], ctl: &Ctl) -> Result<()> {
    for (n, Changed(rel, _, new)) in all.iter().enumerate() {
        if let Err(e) = ctl.check().and_then(|()| set(&full(path, rel), *new)) {
            for Changed(rel, old, _) in all[..n].iter().rev() {
                set(&full(path, rel), *old)?;
            }
            return Err(e);
        }
    }
    Ok(())
}

/// Brings back the old permissions, unless someone changed them since.
pub(super) fn restore(path: &Path, all: &[Changed]) -> Result<()> {
    // Folders first: they may have to be opened to reach what is in them.
    let mut problem = None;
    for Changed(rel, old, new) in all.iter().rev() {
        let item = full(path, rel);
        let result = mode_of(&item).and_then(|now| {
            if now == *old {
                Ok(()) // also after a crash halfway
            } else if now == *new {
                set(&item, *old)
            } else {
                Err(CoreError::Changed { path: item.clone() })
            }
        });
        if let Err(e) = result {
            problem.get_or_insert(e);
        }
    }
    problem.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        let r = |read, write| Rights { read, write };
        let a = |run| Access {
            owner: r(true, true),
            group: r(true, false),
            others: r(false, false),
            run,
        };
        assert_eq!(a(None).mode(0o777, true), 0o750);
        assert_eq!(a(None).mode(0o600, false), 0o640);
        assert_eq!(a(None).mode(0o755, false), 0o750);
        assert_eq!(a(Some(false)).mode(0o755, false), 0o640);
        assert_eq!(a(Some(true)).mode(0o4600, false), 0o4750);
    }
}
