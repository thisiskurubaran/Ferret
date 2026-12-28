//! Photos that look nearly the same, such as several shots of one moment.

use crate::Result;
use ferret_core::files::{FileKind, unix};
use ferret_core::task::Ctl;
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use ts_rs::TS;

/// Icons and other tiny pictures are not photos.
const SMALLEST: u64 = 50 << 10;
/// Greatest distance between the contents of two photos in a group. Resized and cropped
/// copies measured up to 0.3, different scenes around 0.8.
const CONTENTS: f32 = 0.35;
/// Greatest average difference of the colors, out of 255.
const COLORS: u32 = 20;

/// How a photo looks, in numbers.
#[derive(Debug, Clone, Default)]
pub struct Look {
    /// Contents. Close vectors show the same thing.
    pub vector: Vec<f32>,
    /// Colors in a coarse grid.
    pub colors: Vec<u8>,
    /// Pixels.
    pub width: u32,
    /// Pixels.
    pub height: u32,
}

/// A photo in a group.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SimilarPhoto {
    /// Path.
    pub path: PathBuf,
    /// Bytes.
    pub bytes: u64,
    /// Last change, Unix seconds.
    pub modified: i64,
    /// Pixels.
    pub width: u32,
    /// Pixels.
    pub height: u32,
}

/// Photos that look nearly the same, the largest picture first. None is ever suggested
/// for removal, because only a person can tell which one is best.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct SimilarGroup {
    /// Photos.
    pub photos: Vec<SimilarPhoto>,
}

fn alike(a: &Look, b: &Look) -> bool {
    if a.vector.len() != b.vector.len() || a.colors.len() != b.colors.len() || a.colors.is_empty() {
        return false;
    }
    // The colors are quick to compare and rule out most pairs.
    let colors: u32 = a
        .colors
        .iter()
        .zip(&b.colors)
        .map(|(x, y)| u32::from(x.abs_diff(*y)))
        .sum();
    if colors > COLORS * a.colors.len() as u32 {
        return false;
    }
    let distance: f32 = a
        .vector
        .iter()
        .zip(&b.vector)
        .map(|(x, y)| (x - y) * (x - y))
        .sum();
    distance <= CONTENTS * CONTENTS
}

/// Groups similar photos below the roots. `look` describes one photo, or gives `None` for
/// files that cannot be read.
pub fn similar_photos(
    roots: &[PathBuf],
    look: impl Fn(&Path) -> Option<Look> + Sync,
    ctl: &Ctl,
) -> Result<Vec<SimilarGroup>> {
    let mut files = Vec::new();
    super::personal_files(roots, ctl, |path, m| {
        if m.len() >= SMALLEST && FileKind::of(&path, false) == FileKind::Image {
            files.push((path, m.len(), unix(m.modified())));
        }
    })?;
    files.sort_by(|a, b| a.2.cmp(&b.2).then(a.0.cmp(&b.0)));
    files.dedup_by(|a, b| a.0 == b.0);
    let (done, total) = (AtomicU64::new(0), files.len() as u64);
    let photos: Vec<(SimilarPhoto, Look)> = files
        .into_par_iter()
        .filter_map(|(path, bytes, modified)| {
            if ctl.is_cancelled() {
                return None;
            }
            let found = look(&path);
            ctl.report(
                done.fetch_add(1, Relaxed) + 1,
                total,
                path.to_string_lossy(),
            );
            let look = found?;
            let photo = SimilarPhoto {
                path,
                bytes,
                modified,
                width: look.width,
                height: look.height,
            };
            Some((photo, look))
        })
        .collect();
    ctl.check()?;
    ctl.report(0, 0, "Comparing photos");
    // Every photo joins the first group whose first photo it resembles, so that a chain of
    // small changes cannot connect two different scenes.
    let mut groups: Vec<(Look, Vec<SimilarPhoto>)> = Vec::new();
    for (photo, look) in photos {
        ctl.check()?;
        let at = groups
            .par_iter()
            .with_min_len(512)
            .position_first(|(first, _)| alike(first, &look));
        match at {
            Some(i) => groups[i].1.push(photo),
            None => groups.push((look, vec![photo])),
        }
    }
    let mut out: Vec<SimilarGroup> = groups
        .into_iter()
        .filter(|(_, photos)| photos.len() > 1)
        .map(|(_, mut photos)| {
            photos.sort_by_key(|p| {
                std::cmp::Reverse((u64::from(p.width) * u64::from(p.height), p.bytes))
            });
            SimilarGroup { photos }
        })
        .collect();
    let extra = |g: &SimilarGroup| g.photos.iter().skip(1).map(|p| p.bytes).sum::<u64>();
    out.sort_by_key(|g| std::cmp::Reverse(extra(g)));
    Ok(out)
}
