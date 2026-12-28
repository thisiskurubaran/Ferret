//! Decides which found items are ticked for the user, and says why.
//!
//! Only things that come back by themselves, or that clearly are a second copy, are
//! suggested. Documents never are.

use crate::rules::Rule;
use crate::scanners::DuplicateFile;
use ferret_core::files::{FileKind, extension, now};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use ts_rs::TS;

/// Attribute macOS sets on downloads, with the address they came from.
const WHERE_FROM: &str = "com.apple.metadata:kMDItemWhereFroms";

/// Whether an item is ticked for the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Suggestion {
    /// Ticked by default.
    pub suggested: bool,
    /// Why, or why not. Empty when there is nothing to say.
    pub note: String,
}

fn yes(note: impl Into<String>) -> Suggestion {
    Suggestion {
        suggested: true,
        note: note.into(),
    }
}

fn no(note: impl Into<String>) -> Suggestion {
    Suggestion {
        suggested: false,
        note: note.into(),
    }
}

fn idle_days(used: i64) -> i64 {
    ((now() - used) / 86400).max(0)
}

fn unused(days: i64) -> String {
    match days {
        0..60 => format!("Not used for {days} days"),
        60..730 => format!("Not used for {} months", days / 30),
        _ => format!("Not used for {} years", days / 365),
    }
}

/// Judges an item found by `rule`. `running` holds lower-case names and bundle
/// identifiers of open apps.
pub(crate) fn for_rule(
    rule: &Rule,
    path: &Path,
    used: i64,
    has_documents: bool,
    running: &HashSet<String>,
) -> Suggestion {
    if has_documents {
        return no("Contains documents");
    }
    let Some(after) = rule.suggest_after_days else {
        return no("Only you know if you still need this");
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    if running.contains(&name.to_lowercase())
        || rule
            .apps
            .iter()
            .any(|a| running.contains(&a.to_lowercase()))
    {
        return no("Its app is open");
    }
    let beside = path.parent().unwrap_or(path);
    if !rule.restore_from.is_empty() && !rule.restore_from.iter().any(|f| beside.join(f).is_file())
    {
        return no("No lock file, so the same versions may not come back");
    }
    let days = idle_days(used);
    if days < i64::from(after) {
        return no(match days {
            0 => "Used today".into(),
            1 => "Used yesterday".into(),
            _ => format!("Used {days} days ago"),
        });
    }
    if days < 2 {
        yes("Already used, not needed again")
    } else {
        yes(unused(days))
    }
}

/// Judges a large file: only installers from the internet that were not touched for a
/// month are suggested, because they can be downloaded again.
pub(crate) fn for_large(path: &Path, used: i64) -> Suggestion {
    let installer = matches!(extension(path).as_str(), "dmg" | "pkg" | "xip");
    let days = idle_days(used);
    let downloaded = || xattr::get(path, WHERE_FROM).is_ok_and(|v| v.is_some());
    if installer && days >= 30 && downloaded() {
        yes(format!("Downloaded installer. {}", unused(days)))
    } else {
        Suggestion::default()
    }
}

/// Whether a name looks like a second copy: `Photo copy.jpg`, `Photo copy 2.jpg` or
/// `Photo (1).jpg`.
fn is_copy_name(path: &Path) -> bool {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let number = |s: &str| !s.is_empty() && s.len() < 3 && s.bytes().all(|b| b.is_ascii_digit());
    let in_brackets = stem
        .strip_suffix(')')
        .and_then(|s| s.rsplit_once(" ("))
        .is_some_and(|(_, n)| number(n));
    let after_copy = stem.rsplit_once(" copy ").is_some_and(|(_, n)| number(n));
    in_brackets || after_copy || stem.ends_with(" copy")
}

/// Judges identical files. One with an ordinary name always stays.
pub(crate) fn for_copies(files: &mut [DuplicateFile]) {
    if files.iter().all(|f| is_copy_name(&f.path)) {
        return;
    }
    for f in files.iter_mut().filter(|f| is_copy_name(&f.path)) {
        f.suggestion = match FileKind::of(&f.path, false) {
            FileKind::Document | FileKind::Pdf => no("A copy, but documents are left to you"),
            _ => yes("Named as a copy. The original stays"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_copy_names() {
        for (name, copy) in [
            ("Photo copy.jpg", true),
            ("Photo copy 2.jpg", true),
            ("Photo (1).jpg", true),
            ("Photo.jpg", false),
            ("Holiday (2024).jpg", false),
            ("Photocopy.jpg", false),
            ("(1).jpg", false),
        ] {
            assert_eq!(is_copy_name(Path::new(name)), copy, "{name}");
        }
    }
}
