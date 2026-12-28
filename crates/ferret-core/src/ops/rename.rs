use crate::files::{split_name, validate_name};
use crate::{CoreError, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use ts_rs::TS;

/// Letter case for bulk rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CaseChange {
    /// Leave as is.
    #[default]
    Keep,
    /// lower case
    Lower,
    /// UPPER CASE
    Upper,
    /// Title Case
    Title,
}

/// Pattern for bulk rename. Applied to the name without its extension, in field order.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct RenameSpec {
    /// Text or regular expression to find. Empty means none.
    pub find: String,
    /// Replacement; `$1` works with regular expressions.
    pub replace: String,
    /// Treat `find` as a regular expression.
    pub regex: bool,
    /// Letter case.
    pub case: CaseChange,
    /// Added in front.
    pub prefix: String,
    /// Added at the end, before the extension.
    pub suffix: String,
    /// Append a number.
    pub number: bool,
    /// First number.
    pub start: u32,
    /// Minimum digits.
    pub pad: u8,
}

/// Computes new names, in order. Fails when two items would get the same name.
pub fn preview(paths: &[PathBuf], spec: &RenameSpec) -> Result<Vec<PathBuf>> {
    let re = if spec.find.is_empty() {
        None
    } else {
        let source = if spec.regex {
            spec.find.clone()
        } else {
            regex::escape(&spec.find)
        };
        Some(
            regex::RegexBuilder::new(&source)
                .size_limit(1 << 20)
                .build()
                .map_err(|e| CoreError::Invalid(format!("The pattern is not valid: {e}")))?,
        )
    };
    let mut used = HashSet::new();
    paths
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let name = path
                .file_name()
                .ok_or_else(|| CoreError::Protected { path: path.clone() })?
                .to_string_lossy();
            let (stem, ext) = split_name(&name);
            let mut stem = match &re {
                Some(re) if spec.regex => re.replace_all(stem, spec.replace.as_str()).into_owned(),
                Some(re) => re
                    .replace_all(stem, regex::NoExpand(&spec.replace))
                    .into_owned(),
                None => stem.to_owned(),
            };
            stem = match spec.case {
                CaseChange::Keep => stem,
                CaseChange::Lower => stem.to_lowercase(),
                CaseChange::Upper => stem.to_uppercase(),
                CaseChange::Title => title_case(&stem),
            };
            stem = format!("{}{stem}{}", spec.prefix, spec.suffix);
            if spec.number {
                let n = spec.start as usize + i;
                let gap = if stem.is_empty() { "" } else { " " };
                stem = format!("{stem}{gap}{n:0width$}", width = spec.pad as usize);
            }
            let new = format!("{stem}{ext}");
            validate_name(&new)?;
            let target = path.with_file_name(&new);
            // Most Mac volumes ignore case, so treat names that differ only by case as equal.
            if !used.insert(target.to_string_lossy().to_lowercase()) {
                return Err(CoreError::Invalid(format!(
                    "Two items would be named “{new}”."
                )));
            }
            Ok(target)
        })
        .collect()
}

fn title_case(s: &str) -> String {
    let mut start = true;
    s.chars()
        .flat_map(|c| {
            let out: Vec<char> = if start {
                c.to_uppercase().collect()
            } else {
                c.to_lowercase().collect()
            };
            start = !c.is_alphanumeric();
            out
        })
        .collect()
}

/// Renames to perform, using temporary names where items trade names with each other.
pub(super) fn steps(paths: &[PathBuf], spec: &RenameSpec) -> Result<Vec<(PathBuf, PathBuf)>> {
    let targets = preview(paths, spec)?;
    let mut pending: Vec<(PathBuf, PathBuf)> = paths
        .iter()
        .cloned()
        .zip(targets)
        .filter(|(a, b)| a != b)
        .collect();
    let mut out = Vec::new();
    // Run renames whose target is free first; what remains is made of cycles.
    loop {
        let sources: HashMap<String, usize> = pending
            .iter()
            .enumerate()
            .map(|(i, (a, _))| (a.to_string_lossy().to_lowercase(), i))
            .collect();
        let (ready, blocked): (Vec<_>, Vec<_>) =
            pending
                .iter()
                .cloned()
                .enumerate()
                .partition(|(i, (_, to))| {
                    sources
                        .get(&to.to_string_lossy().to_lowercase())
                        .is_none_or(|j| j == i)
                });
        let progressed = !ready.is_empty();
        out.extend(ready.into_iter().map(|(_, s)| s));
        pending = blocked.into_iter().map(|(_, s)| s).collect();
        if pending.is_empty() {
            return Ok(out);
        }
        if !progressed {
            let (from, to) = pending.remove(0);
            let temp = from.with_file_name(format!(".ferret-rename-{}", uuid::Uuid::new_v4()));
            out.push((from, temp.clone()));
            pending.push((temp, to));
        }
    }
}
