use crate::Result;
use crate::rules::{Category, Rule};
use crate::suggest::{self, Suggestion};
use ferret_core::files::{self, FileKind, now, unix};
use ferret_core::task::{Ctl, on_walkers};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// Something a rule found.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Candidate {
    /// Path.
    pub path: PathBuf,
    /// Bytes.
    pub bytes: u64,
    /// Files.
    pub files: u64,
    /// Newest change inside, Unix seconds.
    pub modified: i64,
    /// Rule.
    pub rule_id: String,
    /// Rule title.
    pub rule_name: String,
    /// Group.
    pub category: Category,
    /// Why it can go.
    pub reason: String,
    /// Suggested for removal and why, or why not. Never suggested when documents are inside.
    pub suggestion: Suggestion,
    /// Documents were found inside.
    pub has_documents: bool,
}

#[derive(Default)]
struct Totals {
    bytes: u64,
    files: u64,
    newest: i64,
    /// Newest change or use of anything inside, folders included.
    used: i64,
    documents: bool,
}

impl Totals {
    fn add(&mut self, o: Self) {
        self.bytes += o.bytes;
        self.files += o.files;
        self.newest = self.newest.max(o.newest);
        self.used = self.used.max(o.used);
        self.documents |= o.documents;
    }

    fn add_file(&mut self, path: &Path, m: &std::fs::Metadata, packages: bool) {
        let changed = unix(m.modified());
        self.files += 1;
        self.bytes += m.len();
        self.newest = self.newest.max(changed);
        self.used = self.used.max(changed).max(unix(m.accessed()));
        // Packages and build results come with their own notes and manuals.
        let ext = files::extension(path);
        let plain_text = matches!(ext.as_str(), "log" | "txt")
            || packages
                && matches!(
                    ext.as_str(),
                    "md" | "markdown" | "rst" | "rtf" | "csv" | "tex"
                );
        self.documents |= matches!(
            FileKind::of(path, false),
            FileKind::Document | FileKind::Pdf
        ) && !plain_text;
    }

    fn add_folder(&mut self, dir: &Path, packages: bool, ctl: &Ctl) -> Result<()> {
        ctl.check()?;
        let Ok(items) = std::fs::read_dir(dir) else {
            // Unknown contents: assume the worst.
            self.documents = true;
            return Ok(());
        };
        let mut folders = Vec::new();
        for item in items.flatten() {
            let Ok(m) = item.metadata() else { continue };
            if m.is_dir() {
                self.used = self.used.max(unix(m.modified()));
                folders.push(item.path());
            } else {
                self.add_file(&item.path(), &m, packages);
            }
        }
        let inside = folders
            .par_iter()
            .map(|f| {
                let mut t = Self::default();
                t.add_folder(f, packages, ctl).map(|()| t)
            })
            .try_reduce(Self::default, |mut a, b| {
                a.add(b);
                Ok(a)
            })?;
        self.add(inside);
        Ok(())
    }
}

/// Adds up a tree without following links.
fn measure(path: &Path, packages: bool, ctl: &Ctl) -> Result<Totals> {
    let mut t = Totals::default();
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return Ok(t);
    };
    if m.is_dir() {
        t.used = unix(m.modified());
        t.add_folder(path, packages, ctl)?;
    } else {
        t.add_file(path, &m, packages);
    }
    if t.files == 0 {
        t.newest = unix(m.modified());
    }
    Ok(t)
}

/// When someone last worked on the project around `found`: the newest change to its
/// own files or to its Git state. Very large projects count as in use.
fn project_used(found: &Path, ctl: &Ctl) -> Result<i64> {
    let Some(project) = found.parent() else {
        return Ok(now());
    };
    let changed = |p: &Path| std::fs::symlink_metadata(p).map_or(0, |m| unix(m.modified()));
    let mut newest = [".git/index", ".git/HEAD", ".git/logs/HEAD"]
        .iter()
        .map(|f| changed(&project.join(f)))
        .max()
        .unwrap_or(0);
    let mut stack = vec![project.to_path_buf()];
    let mut seen = 0;
    while let Some(dir) = stack.pop() {
        ctl.check()?;
        for item in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = item.file_name();
            let skip = name == ".DS_Store"
                || name == ".git"
                || ["node_modules", "target"].iter().any(|n| name == *n);
            if skip {
                continue;
            }
            seen += 1;
            if seen > 20_000 {
                return Ok(now());
            }
            if item.file_type().is_ok_and(|t| t.is_dir()) {
                stack.push(item.path());
            } else {
                newest = newest.max(changed(&item.path()));
            }
        }
    }
    Ok(newest)
}

fn candidate(
    rule: &Rule,
    path: PathBuf,
    running: &HashSet<String>,
    ctl: &Ctl,
) -> Result<Option<Candidate>> {
    let t = measure(&path, rule.category == Category::Developer, ctl)?;
    if t.newest > now() - i64::from(rule.min_age_days) * 86400 && rule.min_age_days > 0 {
        return Ok(None);
    }
    let mut used = t.used;
    if rule.find.is_some() && rule.suggest_after_days.is_some() {
        used = used.max(project_used(&path, ctl)?);
    }
    let suggestion = suggest::for_rule(rule, &path, used, t.documents, running);
    Ok(Some(Candidate {
        path,
        bytes: t.bytes,
        files: t.files,
        modified: t.newest,
        rule_id: rule.id.clone(),
        rule_name: rule.name.clone(),
        category: rule.category,
        reason: rule.reason.clone(),
        suggestion,
        has_documents: t.documents,
    }))
}

/// Looks at everything found, several items at a time.
fn candidates(
    found: Vec<(&Rule, PathBuf)>,
    running: &HashSet<String>,
    ctl: &Ctl,
) -> Result<Vec<Candidate>> {
    let all: Vec<Option<Candidate>> = found
        .into_par_iter()
        .map(|(rule, path)| candidate(rule, path, running, ctl))
        .collect::<Result<_>>()?;
    Ok(all.into_iter().flatten().collect())
}

/// Finds what the rules describe. `projects` are the folders searched for build
/// output, `running` the open apps. Symbolic links are never followed or offered.
pub fn junk(
    rules: &[Rule],
    home: &Path,
    projects: &[PathBuf],
    running: &HashSet<String>,
    ctl: &Ctl,
) -> Result<Vec<Candidate>> {
    on_walkers(|| junk_inner(rules, home, projects, running, ctl))
}

fn junk_inner(
    rules: &[Rule],
    home: &Path,
    projects: &[PathBuf],
    running: &HashSet<String>,
    ctl: &Ctl,
) -> Result<Vec<Candidate>> {
    let mut out = Vec::new();
    let Ok(home) = home.canonicalize() else {
        return Ok(out);
    };
    for (i, rule) in rules.iter().enumerate() {
        ctl.check()?;
        ctl.report(i as u64, rules.len() as u64, rule.name.as_str());
        if let Some(rel) = rule.path.as_deref().and_then(|p| p.strip_prefix("~/")) {
            let scope = home.join(rel);
            // A link anywhere on the way would lead out of the rule's scope.
            if scope.canonicalize().ok().as_deref() != Some(&scope) {
                continue;
            }
            out.extend(candidates(fixed(rule, &scope)?, running, ctl)?);
        }
    }
    let finders: Vec<&Rule> = rules.iter().filter(|r| r.find.is_some()).collect();
    if !finders.is_empty() {
        for root in projects {
            ctl.report(0, 0, "Looking for build folders");
            out.extend(candidates(in_projects(&finders, root, ctl)?, running, ctl)?);
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(c.bytes));
    out.dedup_by(|a, b| a.path == b.path);
    Ok(out)
}

/// What a rule for one folder describes.
fn fixed<'a>(rule: &'a Rule, scope: &Path) -> Result<Vec<(&'a Rule, PathBuf)>> {
    let mut out = Vec::new();
    let bad = |e: globset::Error| crate::CleanError::Rule {
        id: rule.id.clone(),
        problem: e.to_string(),
    };
    let (include, exclude) = (
        rule.globs(&rule.include).map_err(bad)?,
        rule.globs(&rule.exclude).map_err(bad)?,
    );
    let Ok(items) = std::fs::read_dir(scope) else {
        return Ok(out);
    };
    for item in items.flatten() {
        let name = item.file_name();
        let is_link = item.file_type().is_ok_and(|t| t.is_symlink());
        if is_link || !include.is_match(&name) || exclude.is_match(&name) || name == ".DS_Store" {
            continue;
        }
        out.push((rule, item.path()));
    }
    Ok(out)
}

/// Build output below `root` that the rules describe.
fn in_projects<'a>(rules: &[&'a Rule], root: &Path, ctl: &Ctl) -> Result<Vec<(&'a Rule, PathBuf)>> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        ctl.check()?;
        let Ok(items) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in items.flatten() {
            // `file_type` does not follow links, so linked folders are skipped.
            if !item.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = item.file_name();
            let path = item.path();
            let hit = rules.iter().find(|r| {
                r.find.as_deref().is_some_and(|f| name == f)
                    && r.beside.iter().all(|b| dir.join(b).is_file())
                    && r.marker.as_deref().is_none_or(|m| path.join(m).is_file())
            });
            if let Some(rule) = hit {
                out.push((*rule, path));
            } else if depth < 12
                && !name.to_string_lossy().starts_with('.')
                && !["Library", "node_modules"].iter().any(|n| name == *n)
                && files::extension(&path) != "app"
            {
                stack.push((path, depth + 1));
            }
        }
    }
    Ok(out)
}
