//! [`LexicalIndex`]: per-note document text for exact match and the SQLite FTS index, plus an
//! in-memory BM25 index. [`SearchEngine`](super::SearchEngine) builds it on first text search, and
//! BM25 only on first in-memory BM25 query: the app's search ranks through SQLite FTS5, so a
//! cached engine never pays for BM25 unless something asks for it.

use std::sync::OnceLock;

use crate::markdown::dialect::strip_comments;
use crate::model::Note;
use crate::search::bm25::Bm25Index;

pub struct LexicalIndex {
    /// Combined title+summary+body (comments stripped) per note, parallel to the corpus notes.
    documents: Vec<String>,
    /// Lowercased once at build time — search fires per keystroke, so exact match must not
    /// re-lowercase every document on every query.
    documents_lower: Vec<String>,
    bm25: OnceLock<Bm25Index>,
}

impl LexicalIndex {
    pub fn build(notes: &[Note]) -> LexicalIndex {
        let documents: Vec<String> = notes.iter().map(document_text).collect();
        let documents_lower = documents.iter().map(|d| d.to_lowercase()).collect();
        LexicalIndex {
            documents,
            documents_lower,
            bm25: OnceLock::new(),
        }
    }

    pub fn documents(&self) -> &[String] {
        &self.documents
    }

    pub fn documents_lower(&self) -> &[String] {
        &self.documents_lower
    }

    pub fn bm25(&self) -> &Bm25Index {
        self.bm25.get_or_init(|| Bm25Index::build(&self.documents))
    }

    #[cfg(test)]
    pub(crate) fn bm25_is_built(&self) -> bool {
        self.bm25.get().is_some()
    }
}

/// The text BM25 and exact match see: title, summary, and body with comments removed.
fn document_text(note: &Note) -> String {
    format!(
        "{}\n{}\n{}",
        note.title,
        note.summary,
        strip_comments(&note.body)
    )
}
