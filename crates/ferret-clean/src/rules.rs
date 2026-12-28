//! Cleanup rules, read from `rules/*.toml`.

use crate::{CleanError, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};
use ts_rs::TS;

/// Group shown in the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Category {
    /// Caches.
    Caches,
    /// Logs.
    Logs,
    /// Developer data.
    Developer,
}

/// One rule. Either `path` (a fixed folder) or `find` (a folder name inside projects).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Unique name.
    pub id: String,
    /// Title.
    pub name: String,
    /// Group.
    pub category: Category,
    /// Why this is safe to remove, in plain words.
    pub reason: String,
    /// Folder in the home folder whose direct contents are candidates.
    pub path: Option<String>,
    /// Names to include.
    #[serde(default)]
    pub include: Vec<String>,
    /// Names to leave out.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// Folder name to look for in the user's folders.
    pub find: Option<String>,
    /// Files that must be next to it.
    #[serde(default)]
    pub beside: Vec<String>,
    /// File that must be inside it.
    pub marker: Option<String>,
    /// Only items unchanged for this many days.
    #[serde(default)]
    pub min_age_days: u32,
    /// Suggested once unused for this many days. Never suggested without it.
    pub suggest_after_days: Option<u32>,
    /// Bundle identifiers of apps that use this data.
    #[serde(default)]
    pub apps: Vec<String>,
    /// Files next to a project folder of which one is needed to restore it exactly.
    #[serde(default)]
    pub restore_from: Vec<String>,
}

#[derive(Deserialize)]
struct RuleFile {
    rule: Vec<Rule>,
}

const FILES: [(&str, &str); 3] = [
    ("caches.toml", include_str!("../../../rules/caches.toml")),
    ("logs.toml", include_str!("../../../rules/logs.toml")),
    (
        "developer.toml",
        include_str!("../../../rules/developer.toml"),
    ),
];

/// The rules shipped with Ferret.
pub fn builtin() -> Result<Vec<Rule>> {
    let mut out = Vec::new();
    for (file, text) in FILES {
        out.extend(parse(file, text)?);
    }
    Ok(out)
}

/// Reads and checks rules.
pub fn parse(file: &str, text: &str) -> Result<Vec<Rule>> {
    let parsed: RuleFile = toml::from_str(text).map_err(|e| CleanError::Rule {
        id: file.into(),
        problem: e.to_string(),
    })?;
    for r in &parsed.rule {
        r.check().map_err(|problem| CleanError::Rule {
            id: r.id.clone(),
            problem: problem.into(),
        })?;
    }
    Ok(parsed.rule)
}

impl Rule {
    fn check(&self) -> std::result::Result<(), &'static str> {
        if self.reason.trim().len() < 20 {
            return Err("needs a reason that explains why removing this is safe");
        }
        match (&self.path, &self.find) {
            (Some(p), None) => {
                let rel = p.strip_prefix("~/").ok_or("path must start with ~/")?;
                let deep = Path::new(rel).components().count() >= 2 || rel.starts_with('.');
                if !deep
                    || Path::new(rel)
                        .components()
                        .any(|c| !matches!(c, Component::Normal(_)))
                {
                    return Err("path is too broad");
                }
                if self.include.is_empty() {
                    return Err("needs include patterns");
                }
            }
            (None, Some(name)) => {
                if name.contains(['/', '*']) || self.beside.is_empty() {
                    return Err("find needs a plain folder name and a file beside it");
                }
                if self.suggest_after_days.is_some_and(|d| d < 30) {
                    return Err("project folders need at least 30 days before they are suggested");
                }
            }
            _ => return Err("needs either path or find"),
        }
        self.globs(&self.include)
            .and(self.globs(&self.exclude))
            .map(|_| ())
            .map_err(|_| "has a pattern that is not valid")
    }

    pub(crate) fn globs(
        &self,
        patterns: &[String],
    ) -> std::result::Result<GlobSet, globset::Error> {
        let mut set = GlobSetBuilder::new();
        for p in patterns {
            set.add(Glob::new(p)?);
        }
        set.build()
    }
}
