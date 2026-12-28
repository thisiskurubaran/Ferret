//! Splitting text and storing embeddings.

use crate::Result;
use crate::client::Client;
use ferret_core::index::Indexer;
use ferret_core::task::Ctl;

const PASSAGE: usize = 1400;
const OVERLAP: usize = 200;
const MAX_PASSAGES: usize = 40;
/// EmbeddingGemma is trained so that the first 256 numbers work on their own.
const DIMENSIONS: usize = 256;

/// Splits text into overlapping passages, preferring paragraph and sentence ends.
pub fn split(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() && out.len() < MAX_PASSAGES {
        let mut end = (start + PASSAGE).min(chars.len());
        if end < chars.len() {
            let tail = &chars[start + PASSAGE / 2..end];
            let cut = tail
                .iter()
                .rposition(|c| *c == '\n')
                .or_else(|| tail.windows(2).rposition(|w| w[0] == '.' && w[1] == ' '))
                .or_else(|| tail.iter().rposition(|c| c.is_whitespace()));
            if let Some(i) = cut {
                end = start + PASSAGE / 2 + i + 1;
            }
        }
        let passage: String = chars[start..end].iter().collect();
        if passage.chars().any(char::is_alphanumeric) {
            out.push(passage.trim().to_owned());
        }
        if end == chars.len() {
            break;
        }
        start = end - OVERLAP;
    }
    out
}

fn shorten(mut v: Vec<f32>) -> Vec<f32> {
    v.truncate(DIMENSIONS);
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if length > 0.0 {
        v.iter_mut().for_each(|x| *x /= length);
    }
    v
}

/// Embeds a question.
pub fn question(client: &Client, model: &str, text: &str, ctl: &Ctl) -> Result<Vec<f32>> {
    let v = client.embed(
        model,
        &[format!("task: search result | query: {text}")],
        ctl,
    )?;
    Ok(v.into_iter().next().map(shorten).unwrap_or_default())
}

/// Embeds files that need it. Returns how many were done. On battery it stops, since a model
/// uses much energy; what is left waits for the next call.
pub fn update(client: &Client, model: &str, index: &Indexer, ctl: &Ctl) -> Result<u64> {
    let mut done = 0;
    index.drop_other_vectors()?;
    loop {
        let files = index.files_without_vectors(model, 50)?;
        if files.is_empty() {
            return Ok(done);
        }
        for (path, mtime) in files {
            ctl.check()?;
            if index.saves_energy() {
                return Ok(done);
            }
            let title = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let passages = split(&index.text_of(&path).unwrap_or_default());
            let mut stored = Vec::new();
            for group in passages.chunks(16) {
                let inputs: Vec<String> = group
                    .iter()
                    .map(|p| format!("title: {title} | text: {p}"))
                    .collect();
                let vectors = client.embed(model, &inputs, ctl)?;
                stored.extend(group.iter().cloned().zip(vectors.into_iter().map(shorten)));
            }
            index.put_vectors(&path, mtime, model, &stored)?;
            done += 1;
            ctl.report(done, 0, title);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passages_cover_the_text() {
        let text = (0..900).map(|i| format!("word{i} ")).collect::<String>();
        let parts = split(&text);
        assert!(parts.len() > 3);
        for i in 0..900 {
            assert!(parts.iter().any(|p| p.contains(&format!("word{i}"))), "{i}");
        }
        assert!(split("").is_empty() && split(" \n ").is_empty());
        assert!(split(&"é".repeat(5000)).concat().chars().count() > 5000);
    }
}
