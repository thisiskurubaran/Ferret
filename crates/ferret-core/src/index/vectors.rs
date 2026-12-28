//! Text passages with embedding vectors, for questions and meaning-based search.

use super::Indexer;
use crate::Result;
use crate::files::FileKind;
use rusqlite::params;
use std::path::PathBuf;

/// A stored passage that matches a question.
#[derive(Debug, Clone)]
pub struct Passage {
    /// File it comes from.
    pub path: PathBuf,
    /// Text.
    pub text: String,
    /// Similarity, at most 1.
    pub score: f32,
}

/// Only what people write and read is prepared for questions about meaning. There is far more
/// code than that in most home folders, and it is found by its words.
const MEANINGFUL: [FileKind; 3] = [FileKind::Document, FileKind::Pdf, FileKind::Image];

impl Indexer {
    /// Drops passages of files that are no longer prepared for questions.
    pub fn drop_other_vectors(&self) -> Result<()> {
        let [a, b, c] = MEANINGFUL.map(|k| k as u8);
        self.store.conn.lock().execute(
            "DELETE FROM chunks WHERE path IN (SELECT path FROM files WHERE kind NOT IN (?,?,?))",
            params![a, b, c],
        )?;
        Ok(())
    }

    /// Documents, PDF files and pictures with indexed text whose passages are missing or out of date for `model`.
    pub fn files_without_vectors(&self, model: &str, limit: u32) -> Result<Vec<(PathBuf, i64)>> {
        let c = self.store.conn.lock();
        let mut q = c.prepare_cached(
            "SELECT f.path, f.mtime FROM files f
             LEFT JOIN chunks c ON c.path=f.path AND c.n=0
             WHERE f.kind IN (?3,?4,?5) AND f.content_mtime=f.mtime AND (c.path IS NULL OR c.mtime<>f.mtime OR c.model<>?1)
             ORDER BY f.mtime DESC LIMIT ?2",
        )?;
        let [a, b, d] = MEANINGFUL.map(|k| k as u8);
        let rows = q.query_map(params![model, limit, a, b, d], |r| {
            Ok((PathBuf::from(r.get::<_, String>(0)?), r.get(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Replaces the passages of a file. A file without passages is remembered too, so
    /// it is not tried again until it changes.
    pub fn put_vectors(
        &self,
        path: &std::path::Path,
        mtime: i64,
        model: &str,
        passages: &[(String, Vec<f32>)],
    ) -> Result<()> {
        let mut c = self.store.conn.lock();
        let t = c.transaction()?;
        let path = path.to_string_lossy();
        t.execute("DELETE FROM chunks WHERE path=?", [&path])?;
        let nothing = [(String::new(), Vec::new())];
        let passages = if passages.is_empty() {
            &nothing[..]
        } else {
            passages
        };
        for (n, (text, vec)) in passages.iter().enumerate() {
            let raw: Vec<u8> = vec.iter().flat_map(|v| v.to_le_bytes()).collect();
            t.prepare_cached("INSERT INTO chunks VALUES(?,?,?,?,?,?)")?
                .execute(params![path, n as i64, mtime, model, text, raw])?;
        }
        Ok(t.commit()?)
    }

    /// The passages closest to `query`, best first. Vectors must have length 1.
    pub fn nearest(&self, model: &str, query: &[f32], limit: usize) -> Result<Vec<Passage>> {
        let c = self.store.conn.lock();
        let mut best: Vec<(f32, String, i64)> = Vec::new();
        {
            let mut q = c.prepare_cached("SELECT path,n,vec FROM chunks WHERE model=?")?;
            let mut rows = q.query([model])?;
            while let Some(r) = rows.next()? {
                let raw = r.get_ref(2)?.as_blob().map_err(rusqlite::Error::from)?;
                if raw.len() != query.len() * 4 {
                    continue;
                }
                let score: f32 = raw
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(query)
                    .map(|(b, q)| f32::from_le_bytes(*b) * q)
                    .sum();
                if best.len() < limit || best.last().is_some_and(|b| score > b.0) {
                    let at = best.partition_point(|b| b.0 >= score);
                    best.insert(at, (score, r.get(0)?, r.get(1)?));
                    best.truncate(limit);
                }
            }
        }
        best.into_iter()
            .map(|(score, path, n)| {
                let text = c.query_row(
                    "SELECT text FROM chunks WHERE path=? AND n=?",
                    params![path, n],
                    |r| r.get(0),
                )?;
                Ok(Passage {
                    path: path.into(),
                    text,
                    score,
                })
            })
            .collect()
    }
}
