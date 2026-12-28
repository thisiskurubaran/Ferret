use super::{Filters, SearchMode};
use crate::files::{FileKind, now};
use std::path::PathBuf;

/// Splits typed text into words and operators:
/// `kind:pdf ext:rs size:>10mb modified:<7d tag:work in:~/Documents content:word`.
/// Unknown operators stay part of the text.
pub fn parse(text: &str, mut f: Filters, mut mode: SearchMode) -> (String, Filters, SearchMode) {
    let mut words: Vec<String> = Vec::new();
    for token in tokens(text) {
        let used = token.split_once(':').is_some_and(|(key, value)| {
            let value = value.trim_matches('"');
            !value.is_empty() && apply(&key.to_lowercase(), value, &mut f, &mut mode, &mut words)
        });
        if !used {
            words.push(token);
        }
    }
    (words.join(" "), f, mode)
}

/// Splits at spaces, keeping quoted parts together.
fn tokens(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in text.chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if c.is_whitespace() && !quoted {
            out.push(String::new());
        } else if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out.retain(|t| !t.is_empty());
    out
}

fn apply(
    key: &str,
    value: &str,
    f: &mut Filters,
    mode: &mut SearchMode,
    words: &mut Vec<String>,
) -> bool {
    match key {
        "kind" | "type" => {
            let kinds: Option<Vec<_>> = value.split(',').map(kind).collect();
            let Some(kinds) = kinds else { return false };
            f.kinds.extend(kinds);
        }
        "ext" => f.exts.extend(
            value
                .split(',')
                .map(|e| e.trim_start_matches('.').to_lowercase()),
        ),
        "tag" => f.tags.push(value.to_lowercase()),
        "size" => {
            let (op, rest) = comparison(value);
            let Some(n) = size(rest) else { return false };
            if op == '<' {
                f.max_size = Some(n)
            } else {
                f.min_size = Some(n)
            }
        }
        "modified" | "date" => {
            if value == "today" {
                f.after = Some(now() - 86400);
                return true;
            }
            let (op, rest) = comparison(value);
            let Some(age) = age(rest) else { return false };
            // "<7d" and "7d" mean newer than a week, ">30d" older than a month.
            if op == '>' {
                f.before = Some(now() - age)
            } else {
                f.after = Some(now() - age)
            }
        }
        "in" => {
            let path = match (value.strip_prefix("~"), std::env::var_os("HOME")) {
                (Some(rest), Some(home)) => PathBuf::from(home).join(rest.trim_start_matches('/')),
                _ => PathBuf::from(value),
            };
            if !path.is_absolute() {
                return false;
            }
            f.within = Some(path);
        }
        "content" | "text" => {
            *mode = SearchMode::Contents;
            words.push(if value.contains(' ') {
                format!("\"{value}\"")
            } else {
                value.to_owned()
            });
        }
        "name" => {
            *mode = SearchMode::Names;
            words.push(value.to_owned());
        }
        _ => return false,
    }
    true
}

fn comparison(v: &str) -> (char, &str) {
    match v.chars().next() {
        Some(c @ ('<' | '>')) => (c, v[1..].trim_start_matches('=')),
        _ => (' ', v),
    }
}

fn kind(v: &str) -> Option<FileKind> {
    Some(match v.to_lowercase().trim_end_matches('s') {
        "folder" | "dir" => FileKind::Folder,
        "app" | "application" => FileKind::App,
        "doc" | "document" => FileKind::Document,
        "pdf" => FileKind::Pdf,
        "image" | "picture" | "photo" => FileKind::Image,
        "video" | "movie" => FileKind::Video,
        "audio" | "music" | "song" => FileKind::Audio,
        "code" | "source" => FileKind::Code,
        "archive" | "zip" => FileKind::Archive,
        "other" => FileKind::Other,
        _ => return None,
    })
}

fn size(v: &str) -> Option<u64> {
    let v = v.to_lowercase();
    let at = v.find(|c: char| c.is_alphabetic()).unwrap_or(v.len());
    let n: f64 = v[..at].parse().ok()?;
    let unit = match v[at..].trim_end_matches('b') {
        "" => 1.0,
        "k" => 1e3,
        "m" => 1e6,
        "g" => 1e9,
        "t" => 1e12,
        _ => return None,
    };
    (n >= 0.0).then_some((n * unit) as u64)
}

fn age(v: &str) -> Option<i64> {
    let unit = v.chars().last()?;
    let n: i64 = v[..v.len() - unit.len_utf8()].parse().ok()?;
    let secs = match unit {
        'h' => 3600,
        'd' => 86400,
        'w' => 7 * 86400,
        'm' => 30 * 86400,
        'y' => 365 * 86400,
        _ => return None,
    };
    n.checked_mul(secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operators_become_filters() {
        let (text, f, mode) = parse(
            "report kind:pdf,image ext:.PDF size:>10mb size:<1gb modified:<7d tag:Work in:/tmp",
            Filters::default(),
            SearchMode::All,
        );
        assert_eq!(text, "report");
        assert_eq!(f.kinds, [FileKind::Pdf, FileKind::Image]);
        assert_eq!(f.exts, ["pdf"]);
        assert_eq!(
            (f.min_size, f.max_size),
            (Some(10_000_000), Some(1_000_000_000))
        );
        assert!(f.after.is_some_and(|t| (now() - 7 * 86400 - t).abs() < 5));
        assert_eq!(f.tags, ["work"]);
        assert_eq!(f.within, Some("/tmp".into()));
        assert_eq!(mode, SearchMode::All);
    }

    #[test]
    fn unknown_operators_and_quotes_stay_text() {
        let (text, f, _) = parse(
            "foo:bar kind:nonsense \"two words\"",
            Filters::default(),
            SearchMode::All,
        );
        assert_eq!(text, "foo:bar kind:nonsense \"two words\"");
        assert!(f.is_empty());
        let (text, _, mode) = parse(
            "content:\"net profit\"",
            Filters::default(),
            SearchMode::All,
        );
        assert_eq!(
            (text.as_str(), mode),
            ("\"net profit\"", SearchMode::Contents)
        );
    }
}
