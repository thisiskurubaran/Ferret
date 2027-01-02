//! Finding junk, large and old files, duplicates and similar photos, and what fills the disk.

mod broken;
mod duplicates;
mod growth;
mod junk;
mod large;
mod map;
mod similar;

pub use broken::{BrokenLink, broken_links};
pub use duplicates::{DuplicateFile, DuplicateGroup, duplicates};
pub use growth::{Grown, Growth};
pub use junk::{Candidate, junk};
pub use large::{LargeFile, large_and_old};
pub use map::{DiskMap, MapItem, MapView, small_folders};
pub use similar::{Look, SimilarGroup, SimilarPhoto, similar_photos};

use ferret_core::files;
use ferret_core::task::Ctl;
use std::path::{Path, PathBuf};
use std::sync::mpsc::sync_channel;

/// Regular files below the roots that are on this Mac, in no particular order. Hidden items,
/// packages, links and other volumes are left out.
fn personal_files(
    roots: &[PathBuf],
    ctl: &Ctl,
    each: impl FnMut(PathBuf, std::fs::Metadata),
) -> crate::Result<()> {
    personal_items(roots, |t| t.is_file(), ctl, each)
}

/// Like [`personal_files`], for the types of items that `wanted` chooses.
fn personal_items(
    roots: &[PathBuf],
    wanted: impl Fn(std::fs::FileType) -> bool + Sync,
    ctl: &Ctl,
    mut each: impl FnMut(PathBuf, std::fs::Metadata),
) -> crate::Result<()> {
    let mut seen = 0u64;
    for root in roots {
        let walker = ignore::WalkBuilder::new(root)
            .standard_filters(false)
            .hidden(true)
            .follow_links(false)
            .same_file_system(true)
            .threads(std::thread::available_parallelism().map_or(4, |n| n.get().min(8)))
            .filter_entry(|e| e.depth() == 0 || !is_opaque(e.path()))
            .build_parallel();
        let (tx, rx) = sync_channel::<(PathBuf, std::fs::Metadata)>(8192);
        std::thread::scope(|threads| {
            let wanted = &wanted;
            threads.spawn(move || {
                walker.run(|| {
                    let tx = tx.clone();
                    let wanted = &wanted;
                    Box::new(move |entry| {
                        if ctl.is_cancelled() {
                            return ignore::WalkState::Quit;
                        }
                        if let Ok(entry) = entry
                            && let Ok(meta) = std::fs::symlink_metadata(entry.path())
                            && wanted(meta.file_type())
                            && !files::is_dataless(&meta)
                            && tx.send((entry.into_path(), meta)).is_err()
                        {
                            return ignore::WalkState::Quit;
                        }
                        ignore::WalkState::Continue
                    })
                });
            });
            for (path, meta) in rx {
                each(path, meta);
                seen += 1;
                if seen.is_multiple_of(5000) {
                    ctl.report(seen, 0, "Looking at files");
                }
            }
        });
        ctl.check()?;
    }
    Ok(())
}

/// Folders whose insides must not be picked apart.
fn is_opaque(path: &Path) -> bool {
    matches!(
        files::extension(path).as_str(),
        "app"
            | "photoslibrary"
            | "bundle"
            | "framework"
            | "xcodeproj"
            | "xcworkspace"
            | "fcpbundle"
            | "logicx"
            | "band"
            | "sparsebundle"
            | "tvlibrary"
            | "musiclibrary"
            | "pages"
            | "numbers"
            | "key"
            | "rtfd"
    ) && path.is_dir()
        || path
            .file_name()
            .is_some_and(|n| n == "Library" || n == "node_modules" || n == "target")
}
