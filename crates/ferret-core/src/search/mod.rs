//! Query language, filters, matching and ranking.

mod query;

pub use query::parse;

use crate::Result;
use crate::files::{FileKind, now};
use crate::index::Indexer;
use crate::index::names::Rec;
use nucleo::pattern::{CaseMatching, Normalization, Pattern};
use nucleo::{Config, Matcher, Utf32Str};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};
use ts_rs::TS;

/// Where to look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SearchMode {
    /// Names, then contents.
    #[default]
    All,
    /// Names only.
    Names,
    /// Contents only.
    Contents,
}

/// Limits on results.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct Filters {
    /// Allowed types; empty means all.
    pub kinds: Vec<FileKind>,
    /// Allowed extensions, lower case without a dot; empty means all.
    pub exts: Vec<String>,
    /// Minimum size in bytes.
    pub min_size: Option<u64>,
    /// Maximum size in bytes.
    pub max_size: Option<u64>,
    /// Modified at or after, Unix seconds.
    pub after: Option<i64>,
    /// Modified before, Unix seconds.
    pub before: Option<i64>,
    /// Required tags.
    pub tags: Vec<String>,
    /// Only below this folder.
    pub within: Option<PathBuf>,
}

impl Filters {
    /// True when nothing is limited.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn allows(&self, r: &Rec) -> bool {
        (self.kinds.is_empty() || self.kinds.contains(&r.kind))
            && self
                .min_size
                .is_none_or(|n| r.size >= n && r.kind != FileKind::Folder)
            && self
                .max_size
                .is_none_or(|n| r.size <= n && r.kind != FileKind::Folder)
            && self.after.is_none_or(|t| r.mtime >= t)
            && self.before.is_none_or(|t| r.mtime < t)
            && (self.exts.is_empty()
                || self
                    .exts
                    .contains(&crate::files::extension(Path::new(r.name()))))
            && self.tags.iter().all(|t| {
                r.tags
                    .as_deref()
                    .is_some_and(|have| have.split('\n').any(|h| h == t.to_lowercase()))
            })
            && self
                .within
                .as_deref()
                .is_none_or(|w| Path::new(&*r.path).starts_with(w) && Path::new(&*r.path) != w)
    }
}

/// A search.
#[derive(Debug, Clone, Default, Serialize, Deserialize, TS)]
#[serde(default)]
#[ts(export)]
pub struct SearchRequest {
    /// What the user typed, including operators such as `kind:pdf`.
    pub text: String,
    /// Filters set in the interface. Operators in `text` add to them.
    pub filters: Filters,
    /// Where to look.
    pub mode: SearchMode,
    /// Maximum results; 0 means 200.
    pub limit: u32,
}

/// A result.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct Hit {
    /// Path.
    pub path: PathBuf,
    /// Name.
    pub name: String,
    /// Type.
    pub kind: FileKind,
    /// Size.
    pub size: u64,
    /// Modification time.
    pub modified: i64,
    /// Score; only comparable within one search.
    pub score: f64,
    /// Matched text for content results.
    pub snippet: Option<String>,
    /// Matched ranges in `snippet`, in UTF-16 units as JavaScript counts them.
    pub marks: Vec<(u32, u32)>,
}

impl Hit {
    fn new(r: &Rec, score: f64) -> Self {
        Self {
            path: PathBuf::from(&*r.path),
            name: r.name().to_owned(),
            kind: r.kind,
            size: r.size,
            modified: r.mtime,
            score,
            snippet: None,
            marks: vec![],
        }
    }
}

/// Orders scores in a heap; ties prefer the later index entry.
#[derive(PartialEq, PartialOrd)]
struct Scored(f64, u32);
impl Eq for Scored {}
#[allow(clippy::derive_ord_xor_partial_ord)]
impl Ord for Scored {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&o.0).then(self.1.cmp(&o.1))
    }
}

/// Whether matched letters look intended: they are close together, or every group of
/// them starts a word, as in `vscode` for "Visual Studio Code".
fn is_deliberate(text: &[char], at: &mut Vec<u32>) -> bool {
    at.sort_unstable();
    at.dedup();
    let (Some(&first), Some(&last)) = (at.first(), at.last()) else {
        return true;
    };
    if (last - first + 1) as usize <= at.len() * 2 {
        return true;
    }
    let starts_word = |i: usize| {
        i == 0
            || text.get(i - 1).is_none_or(|before| {
                !before.is_alphanumeric()
                    || (before.is_lowercase() && text.get(i).is_some_and(|c| c.is_uppercase()))
            })
    };
    at.iter()
        .enumerate()
        .all(|(n, &i)| (n > 0 && at[n - 1] + 1 == i) || starts_word(i as usize))
}

/// Scores short texts such as app names against `query`. Returns `(index, score)`,
/// best first. Letters scattered over unrelated words do not count as a match.
pub fn fuzzy<'a>(query: &str, texts: impl IntoIterator<Item = &'a str>) -> Vec<(usize, f64)> {
    let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buf = Vec::new();
    let mut at = Vec::new();
    let lower = query.to_lowercase();
    let mut out: Vec<(usize, f64)> = texts
        .into_iter()
        .enumerate()
        .filter_map(|(i, t)| {
            let score = pattern.score(Utf32Str::new(t, &mut buf), &mut matcher)?;
            let chars: Vec<char> = t.chars().collect();
            for atom in &pattern.atoms {
                at.clear();
                atom.indices(Utf32Str::Unicode(&chars), &mut matcher, &mut at)?;
                if !is_deliberate(&chars, &mut at) {
                    return None;
                }
            }
            let head = t.to_lowercase().starts_with(&lower);
            Some((i, f64::from(score) + if head { 30.0 } else { 0.0 }))
        })
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

/// Name matches among `recs`, best first.
pub fn search_names(
    recs: &[Rec],
    text: &str,
    filters: &Filters,
    usage: &HashMap<String, f64>,
    limit: usize,
) -> Vec<Hit> {
    let pattern = Pattern::parse(text, CaseMatching::Ignore, Normalization::Smart);
    let lower = text.to_lowercase();
    let no_filters = filters.is_empty();
    let time = now();
    let chunk = (recs.len() / (rayon::current_num_threads() * 4)).max(2048);
    let best = recs
        .par_chunks(chunk)
        .enumerate()
        .map(|(c, part)| {
            let mut matcher = Matcher::new(Config::DEFAULT);
            let mut buf = Vec::new();
            let mut heap: BinaryHeap<Reverse<Scored>> = BinaryHeap::with_capacity(limit + 1);
            for (i, r) in part.iter().enumerate() {
                let name = r.name();
                let base = if text.is_empty() {
                    0.0
                } else {
                    match pattern.score(Utf32Str::new(name, &mut buf), &mut matcher) {
                        Some(s) => f64::from(s),
                        None => continue,
                    }
                };
                if !no_filters && !filters.allows(r) {
                    continue;
                }
                let score = base + bonus(r, name, &lower, usage, time);
                if heap.len() < limit {
                    heap.push(Reverse(Scored(score, (c * chunk + i) as u32)));
                } else if heap.peek().is_some_and(|w| score > w.0.0) {
                    heap.pop();
                    heap.push(Reverse(Scored(score, (c * chunk + i) as u32)));
                }
            }
            heap.into_vec()
        })
        .reduce(Vec::new, |mut a, mut b| {
            a.append(&mut b);
            a
        });
    let mut best: Vec<Scored> = best.into_iter().map(|r| r.0).collect();
    best.sort_unstable_by(|a, b| b.cmp(a));
    best.truncate(limit);
    best.iter()
        .map(|s| Hit::new(&recs[s.1 as usize], s.0))
        .collect()
}

fn bonus(r: &Rec, name: &str, query: &str, usage: &HashMap<String, f64>, time: i64) -> f64 {
    let mut score = 0.0;
    if !query.is_empty()
        && name.is_char_boundary(query.len().min(name.len()))
        && name.len() >= query.len()
    {
        let head = &name[..query.len()];
        if head.eq_ignore_ascii_case(query) {
            score += 20.0;
            let rest = &name[query.len()..];
            if rest.is_empty() || rest.starts_with('.') {
                score += 40.0;
            }
        }
    }
    if let Some(u) = usage.get(&*r.path) {
        score += 25.0 * (1.0 + u).ln();
    }
    // Up to 15 points for recent changes, fading over weeks.
    let days = (time - r.mtime).max(0) as f64 / 86400.0;
    score += 15.0 / (1.0 + days / 7.0);
    // Shallow items are more often what is meant.
    score - r.path.bytes().filter(|b| *b == b'/').count() as f64 * 0.8
}

fn utf16_marks(text: &str, marks: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let at = |byte: u32| {
        text.get(..byte as usize)
            .map_or(0, |s| s.encode_utf16().count()) as u32
    };
    marks.iter().map(|(a, b)| (at(*a), at(*b))).collect()
}

/// Runs a search over names and contents.
pub fn search(
    index: &Indexer,
    request: &SearchRequest,
    usage: &HashMap<String, f64>,
) -> Result<Vec<Hit>> {
    let limit = if request.limit == 0 {
        200
    } else {
        request.limit.min(5000)
    } as usize;
    let (text, filters, mode) = parse(&request.text, request.filters.clone(), request.mode);
    if text.is_empty() && filters.is_empty() {
        return Ok(vec![]);
    }
    let names = index.names.read();
    let mut hits = if mode == SearchMode::Contents {
        vec![]
    } else {
        search_names(
            names.records(),
            &text.replace('"', ""),
            &filters,
            usage,
            limit,
        )
    };
    if mode != SearchMode::Names && !text.is_empty() {
        // Filters apply after the text search, so ask for more when there are any.
        let want = if filters.is_empty() {
            limit
        } else {
            limit * 10
        };
        let seen: HashMap<PathBuf, usize> = hits
            .iter()
            .enumerate()
            .map(|(i, h)| (h.path.clone(), i))
            .collect();
        let mut added = 0;
        for c in index.content.search(&text, want, |p| {
            names.get(p).is_some_and(|r| filters.allows(r))
        })? {
            let Some(rec) = names.get(&c.path) else {
                continue;
            };
            let marks = utf16_marks(&c.snippet, &c.marks);
            if let Some(&i) = seen.get(Path::new(&c.path)) {
                hits[i].snippet = Some(c.snippet);
                hits[i].marks = marks;
                continue;
            }
            let mut hit = Hit::new(rec, f64::from(c.score));
            hit.snippet = Some(c.snippet);
            hit.marks = marks;
            hits.push(hit);
            added += 1;
            if added >= limit {
                break;
            }
        }
    }
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scattered_letters_do_not_match() {
        let names = [
            "Folder Actions Setup",
            "Visual Studio Code",
            "Google Chrome",
            "Safari",
            "System Settings",
        ];
        let find =
            |q: &str| -> Vec<&str> { fuzzy(q, names).into_iter().map(|(i, _)| names[i]).collect() };
        assert!(find("lease").is_empty());
        assert_eq!(find("vscode"), ["Visual Studio Code"]);
        assert_eq!(find("chrm"), ["Google Chrome"]);
        assert_eq!(find("sfri"), ["Safari"]);
        assert_eq!(find("fas"), ["Folder Actions Setup"]);
        assert_eq!(find("settings system"), ["System Settings"]);
    }
}
