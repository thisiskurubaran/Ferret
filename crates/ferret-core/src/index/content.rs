//! Full-text index built on tantivy.

use crate::error::IoContext;
use crate::{CoreError, Result};
use parking_lot::Mutex;
use rayon::prelude::*;
use std::path::Path;
use tantivy::collector::TopDocs;
use tantivy::directory::MmapDirectory;
use tantivy::query::QueryParser;
use tantivy::schema::{Field, STORED, STRING, Schema, TEXT, Value};
use tantivy::snippet::SnippetGenerator;
use tantivy::store::{Compressor, ZstdCompressor};
use tantivy::{Index, IndexReader, IndexSettings, IndexWriter, TantivyDocument, Term, doc};

/// A content match.
#[derive(Debug, Clone)]
pub struct ContentHit {
    /// Path.
    pub path: String,
    /// Relevance.
    pub score: f32,
    /// Text around the match.
    pub snippet: String,
    /// Byte ranges of the matched words in `snippet`.
    pub marks: Vec<(u32, u32)>,
}

/// The full-text index.
pub struct ContentIndex {
    index: Index,
    reader: IndexReader,
    /// Only there while something is written, since it takes threads and memory.
    writer: Mutex<Option<IndexWriter>>,
    path: Field,
    name: Field,
    body: Field,
}

impl ContentIndex {
    /// Opens the index in `dir`. The flag is true when it is new, or was unreadable
    /// and had to be started again; it only holds data that can be rebuilt.
    pub fn open(dir: &Path) -> Result<(Self, bool)> {
        std::fs::create_dir_all(dir).at(dir)?;
        let mut fresh = !dir.join("meta.json").exists();
        let made = match Self::open_at(dir) {
            Ok(i) => i,
            Err(e) => {
                tracing::warn!(error = %e, "text index is unreadable and will be rebuilt");
                std::fs::remove_dir_all(dir).at(dir)?;
                std::fs::create_dir_all(dir).at(dir)?;
                fresh = true;
                Self::open_at(dir)?
            }
        };
        Ok((made, fresh))
    }

    fn open_at(dir: &Path) -> Result<Self> {
        let mut schema = Schema::builder();
        let path = schema.add_text_field("path", STRING | STORED);
        let name = schema.add_text_field("name", TEXT);
        let body = schema.add_text_field("body", TEXT | STORED);
        let store = MmapDirectory::open(dir).map_err(tantivy::TantivyError::from)?;
        let settings = IndexSettings {
            // Most of the index is the text itself, kept for previews.
            docstore_compression: Compressor::Zstd(ZstdCompressor {
                compression_level: Some(6),
            }),
            docstore_blocksize: 64 << 10,
            ..IndexSettings::default()
        };
        let index = Index::builder()
            .schema(schema.build())
            .settings(settings.clone())
            .open_or_create(store)?;
        if *index.settings() != settings {
            return Err(CoreError::Invalid(
                "The text index was written by an older version.".into(),
            ));
        }
        let reader = index.reader()?;
        Ok(Self {
            index,
            reader,
            writer: Mutex::default(),
            path,
            name,
            body,
        })
    }

    /// Runs `work` with the writer, which is made when there is none.
    fn write<T>(&self, work: impl FnOnce(&mut IndexWriter) -> Result<T>) -> Result<T> {
        let mut slot = self.writer.lock();
        let writer = match slot.take() {
            Some(w) => w,
            None => self.index.writer_with_num_threads(2, 64 << 20)?,
        };
        work(slot.insert(writer))
    }

    /// Lets go of the writer after everything was saved and merged.
    pub fn rest(&self) -> Result<()> {
        let mut slot = self.writer.lock();
        if let Some(writer) = slot.take() {
            writer.wait_merging_threads()?;
            self.reader.reload()?;
        }
        Ok(())
    }

    /// Adds or replaces documents given as `(path, mtime, text)`. They are found and kept
    /// after [`ContentIndex::commit`].
    pub fn add(&self, docs: &[(String, i64, String)]) -> Result<()> {
        self.write(|w| {
            for (path, _, text) in docs {
                w.delete_term(Term::from_field_text(self.path, path));
                if !text.trim().is_empty() {
                    let name = path.rsplit('/').next().unwrap_or(path);
                    w.add_document(
                        doc!(self.path => path.as_str(), self.name => name, self.body => text.as_str()),
                    )?;
                }
            }
            Ok(())
        })
    }

    /// Saves what was added. Each call writes new files that are merged later, so it is
    /// better called rarely.
    pub fn commit(&self) -> Result<()> {
        self.write(|w| Ok(w.commit()?))?;
        self.reader.reload()?;
        Ok(())
    }

    /// Removes documents.
    pub fn remove<'a>(&self, paths: impl Iterator<Item = &'a str>) -> Result<()> {
        let mut paths = paths.peekable();
        if paths.peek().is_none() {
            return Ok(());
        }
        self.write(|w| {
            for p in paths {
                w.delete_term(Term::from_field_text(self.path, p));
            }
            Ok(w.commit()?)
        })?;
        self.reader.reload()?;
        Ok(())
    }

    /// Removes everything.
    pub fn clear(&self) -> Result<()> {
        self.write(|w| {
            w.delete_all_documents()?;
            Ok(w.commit()?)
        })?;
        self.reader.reload()?;
        Ok(())
    }

    /// Finds documents containing all words for which `keep` is true, given their path.
    /// Quotes search for a phrase. At most `limit` are looked at, best first.
    pub fn search(
        &self,
        text: &str,
        limit: usize,
        keep: impl Fn(&str) -> bool + Sync,
    ) -> Result<Vec<ContentHit>> {
        if text.trim().is_empty() || limit == 0 {
            return Ok(vec![]);
        }
        let mut parser = QueryParser::for_index(&self.index, vec![self.name, self.body]);
        parser.set_conjunction_by_default();
        // Lenient parsing: whatever the user types is a search, never an error.
        let (query, _) = parser.parse_query_lenient(&plain(text));
        let searcher = self.reader.searcher();
        let top = searcher.search(&query, &TopDocs::with_limit(limit).order_by_score())?;
        let mut snippets = SnippetGenerator::create(&searcher, &*query, self.body)?;
        snippets.set_max_num_chars(180);
        // Unpacking and cutting the text takes most of the time, so all cores share it.
        let hits: Vec<Option<ContentHit>> = top
            .into_par_iter()
            .map(|(score, at)| {
                let doc: TantivyDocument = searcher.doc(at)?;
                let path = doc
                    .get_first(self.path)
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                if !keep(path) {
                    return Ok(None);
                }
                let snippet = snippets.snippet_from_doc(&doc);
                Ok(Some(ContentHit {
                    path: path.to_owned(),
                    score,
                    marks: snippet
                        .highlighted()
                        .iter()
                        .map(|r| (r.start as u32, r.end as u32))
                        .collect(),
                    snippet: snippet.fragment().to_owned(),
                }))
            })
            .collect::<Result<_>>()?;
        Ok(hits.into_iter().flatten().collect())
    }

    /// The stored text of a file.
    pub fn stored_text(&self, path: &str) -> Result<Option<String>> {
        let searcher = self.reader.searcher();
        let query = tantivy::query::TermQuery::new(
            Term::from_field_text(self.path, path),
            tantivy::schema::IndexRecordOption::Basic,
        );
        let top = searcher.search(&query, &TopDocs::with_limit(1).order_by_score())?;
        let Some((_, at)) = top.first() else {
            return Ok(None);
        };
        let doc: TantivyDocument = searcher.doc(*at)?;
        Ok(doc
            .get_first(self.body)
            .and_then(|v| v.as_str())
            .map(str::to_owned))
    }
}

/// Keeps words and quotes, dropping query syntax people do not expect.
fn plain(text: &str) -> String {
    let mut s: String = text
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '"' || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();
    if s.matches('"').count() % 2 == 1 {
        s = s.replace('"', " ");
    }
    // Upper-case words such as AND would be operators.
    s.to_lowercase()
}
