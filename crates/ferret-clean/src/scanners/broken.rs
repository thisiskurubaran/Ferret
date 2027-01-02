use crate::Result;
use ferret_core::files::is_alias;
use ferret_core::task::Ctl;
use serde::Serialize;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// A link or alias whose original is gone.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct BrokenLink {
    /// Path.
    pub path: PathBuf,
    /// Where a link leads. An alias does not say.
    pub target: Option<PathBuf>,
    /// Its own size.
    pub bytes: u64,
    /// When it was made or changed, Unix seconds.
    pub modified: i64,
}

/// The original may be on a disk that is not connected now.
fn on_missing_disk(target: &Path) -> bool {
    let mut parts = target.components().skip(1);
    parts.next().is_some_and(|p| p.as_os_str() == "Volumes")
        && parts
            .next()
            .is_some_and(|disk| !Path::new("/Volumes").join(disk).exists())
}

/// Where a link leads if nothing is there. Links that merely cannot be followed, for example
/// for lack of permission, are not broken.
fn broken_target(link: &Path) -> Option<PathBuf> {
    let target = std::fs::read_link(link).ok()?;
    let error = std::fs::metadata(link).err()?;
    let gone = error.kind() == std::io::ErrorKind::NotFound
        || error.kind() == std::io::ErrorKind::NotADirectory;
    let full = link.parent()?.join(&target);
    (gone && !on_missing_disk(&full)).then_some(target)
}

/// Links and aliases below `roots` that lead nowhere. `alias_is_broken` answers for aliases,
/// which only the system can read.
pub fn broken_links(
    roots: &[PathBuf],
    alias_is_broken: impl Fn(&Path) -> bool,
    ctl: &Ctl,
) -> Result<Vec<BrokenLink>> {
    let mut out = Vec::new();
    let kind = |t: std::fs::FileType| t.is_symlink() || t.is_file();
    super::personal_items(roots, kind, ctl, |path, meta| {
        let target = if meta.is_symlink() {
            let Some(target) = broken_target(&path) else {
                return;
            };
            Some(target)
        } else if is_alias(&path, &meta) && alias_is_broken(&path) {
            None
        } else {
            return;
        };
        out.push(BrokenLink {
            target,
            bytes: meta.len(),
            modified: ferret_core::files::unix(meta.modified()),
            path,
        });
    })?;
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    Ok(out)
}
