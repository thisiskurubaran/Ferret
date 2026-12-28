//! Rules and suggestions for tidying folders. They only produce requests; the
//! operations engine previews, applies and undoes them.

use crate::files::{self, Entry, FileKind, now};
use crate::ops::MovePair;
use crate::store::Store;
use crate::{CoreError, Result};
use chrono::{Datelike, Local, TimeZone};
use globset::GlobBuilder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// A user-defined rule. All conditions must match.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct OrganizeRule {
    /// Identifier; 0 for a new one.
    pub id: i64,
    /// Name.
    pub name: String,
    /// Only active rules run.
    pub enabled: bool,
    /// Folder whose direct contents are checked.
    pub folder: PathBuf,
    /// Types to match; empty means any file.
    pub kinds: Vec<FileKind>,
    /// Name pattern such as `Invoice*`; empty means any.
    pub name_glob: String,
    /// Only items not changed for this many days.
    pub older_than_days: Option<u32>,
    /// Destination, absolute or relative to `folder`. `{year}`, `{month}`, `{ext}`
    /// and `{kind}` are filled in per file.
    pub destination: String,
    /// Runs by itself for files that arrive after it was turned on.
    #[serde(default)]
    pub automatic: bool,
}

impl OrganizeRule {
    /// Checks a rule before saving.
    pub fn validate(&self) -> Result<()> {
        let problem = if self.name.trim().is_empty() {
            "A rule needs a name."
        } else if !self.folder.is_absolute() {
            "Choose a folder for this rule."
        } else if self.destination.trim().is_empty() {
            "Choose where matching files should go."
        } else if Path::new(&self.destination)
            .components()
            .any(|c| c == std::path::Component::ParentDir)
        {
            "The destination cannot contain “..”."
        } else if self.kinds.is_empty()
            && self.name_glob.trim().is_empty()
            && self.older_than_days.is_none()
        {
            "Add at least one condition, so the rule does not match everything."
        } else {
            return self.matcher().map(|_| ());
        };
        Err(CoreError::Invalid(problem.into()))
    }

    fn matcher(&self) -> Result<Option<globset::GlobMatcher>> {
        if self.name_glob.trim().is_empty() {
            return Ok(None);
        }
        GlobBuilder::new(&self.name_glob)
            .case_insensitive(true)
            .build()
            .map(|g| Some(g.compile_matcher()))
            .map_err(|e| CoreError::Invalid(format!("The name pattern is not valid: {e}")))
    }

    fn destination_for(&self, e: &Entry) -> PathBuf {
        let date = Local
            .timestamp_opt(e.modified, 0)
            .single()
            .unwrap_or_else(Local::now);
        let ext = files::extension(&e.path);
        let filled = self
            .destination
            .replace("{year}", &format!("{:04}", date.year()))
            .replace("{month}", &format!("{:02}", date.month()))
            .replace("{ext}", if ext.is_empty() { "other" } else { &ext })
            .replace("{kind}", folder_name(e.kind));
        self.folder.join(filled)
    }
}

/// A tidying idea.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export, rename = "TidySuggestion")]
pub struct Suggestion {
    /// Title, for example “Collect 14 screenshots”.
    pub title: String,
    /// Explanation.
    pub reason: String,
    /// Moves to preview.
    pub moves: Vec<MovePair>,
}

fn folder_name(k: FileKind) -> &'static str {
    match k {
        FileKind::Folder => "Folders",
        FileKind::App => "Apps",
        FileKind::Document => "Documents",
        FileKind::Pdf => "PDFs",
        FileKind::Image => "Images",
        FileKind::Video => "Videos",
        FileKind::Audio => "Audio",
        FileKind::Code => "Code",
        FileKind::Archive => "Archives",
        FileKind::Other => "Other",
    }
}

fn loose_files(folder: &Path) -> Result<Vec<Entry>> {
    Ok(files::list_dir(folder, false)?
        .into_iter()
        // Folders, links and downloads in progress stay put.
        .filter(|e| {
            !e.is_dir
                && !e.is_symlink
                && !e.in_cloud_only
                && !matches!(
                    files::extension(&e.path).as_str(),
                    "download" | "crdownload" | "part"
                )
        })
        .collect())
}

/// Moves the enabled rules would make. The first matching rule wins.
pub fn evaluate(rules: &[OrganizeRule]) -> Result<Vec<MovePair>> {
    let mut moves: Vec<MovePair> = Vec::new();
    for rule in rules.iter().filter(|r| r.enabled) {
        rule.validate()?;
        let glob = rule.matcher()?;
        for e in loose_files(&rule.folder)? {
            let old_enough = rule
                .older_than_days
                .is_none_or(|d| e.modified <= now() - i64::from(d) * 86400);
            let matches = old_enough
                && (rule.kinds.is_empty() || rule.kinds.contains(&e.kind))
                && glob.as_ref().is_none_or(|g| g.is_match(&e.name));
            if matches && !moves.iter().any(|m| m.source == e.path) {
                moves.push(MovePair {
                    dest_dir: rule.destination_for(&e),
                    source: e.path,
                    reason: format!("Rule “{}”", rule.name),
                });
            }
        }
    }
    Ok(moves)
}

/// Files an automatic rule would move that arrived since it was turned on.
#[derive(Debug, Default)]
pub struct Arrivals {
    /// Moves for files that are complete.
    pub moves: Vec<MovePair>,
    /// Some files are still being written. Look again soon.
    pub unsettled: bool,
}

/// Seconds a file must be left alone before it counts as complete.
const SETTLED: i64 = 3;

/// Moves the automatic rules would make now.
pub fn arrivals(store: &Store) -> Result<Arrivals> {
    let mut out = Arrivals::default();
    for rule in automatic(store)? {
        // One missing folder must not stop the other rules.
        let found = match evaluate(std::slice::from_ref(&rule)) {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!(error = %e, rule = rule.name, "automatic rule skipped");
                continue;
            }
        };
        for m in found {
            let Ok(meta) = std::fs::symlink_metadata(&m.source) else {
                continue;
            };
            if store.is_seen(&m.source, meta.mtime())?
                || out.moves.iter().any(|x| x.source == m.source)
            {
                continue;
            }
            if now() - meta.ctime() < SETTLED {
                out.unsettled = true;
            } else {
                out.moves.push(m);
            }
        }
    }
    Ok(out)
}

/// Rules that run by themselves.
pub fn automatic(store: &Store) -> Result<Vec<OrganizeRule>> {
    let mut rules = store.rules()?;
    rules.retain(|r| r.enabled && r.automatic);
    Ok(rules)
}

/// Makes the automatic rules leave these files alone from now on.
pub fn leave_alone(store: &Store, moves: &[MovePair]) -> Result<()> {
    let files: Vec<_> = moves
        .iter()
        .filter_map(|m| {
            let meta = std::fs::symlink_metadata(&m.source).ok()?;
            Some((m.source.clone(), meta.mtime()))
        })
        .collect();
    store.mark_seen(&files)
}

/// Looks for simple ways to tidy `folder`.
pub fn suggest(folder: &Path) -> Result<Vec<Suggestion>> {
    const ENOUGH: usize = 5;
    let mut screenshots = Vec::new();
    let mut by_kind: BTreeMap<u8, Vec<Entry>> = BTreeMap::new();
    for e in loose_files(folder)? {
        let n = e.name.to_lowercase();
        if e.kind == FileKind::Image
            && (n.starts_with("screenshot") || n.starts_with("screen shot"))
        {
            screenshots.push(e);
        } else {
            by_kind.entry(e.kind as u8).or_default().push(e);
        }
    }
    let make = |items: Vec<Entry>, what: &str, dir: &str, reason: String| Suggestion {
        title: format!("Collect {} {what}", items.len()),
        moves: items
            .into_iter()
            .map(|e| MovePair {
                source: e.path,
                dest_dir: folder.join(dir),
                reason: reason.clone(),
            })
            .collect(),
        reason,
    };
    let mut out = Vec::new();
    if screenshots.len() >= ENOUGH {
        out.push(make(
            screenshots,
            "screenshots",
            "Screenshots",
            "Many screenshots are loose in this folder.".into(),
        ));
    }
    for (kind, items) in by_kind {
        let kind = FileKind::from_u8(kind);
        if items.len() >= ENOUGH && kind != FileKind::Other {
            let name = folder_name(kind);
            let reason = format!("Many files of the same type ({name}) are loose in this folder.");
            out.push(make(items, &format!("files into “{name}”"), name, reason));
        }
    }
    Ok(out)
}
