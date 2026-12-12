//! [`LexicalIndex`]: per-note document text for exact match and the SQLite FTS index, plus an
//! in-memory BM25 index. [`SearchEngine`](super::SearchEngine) builds it on first text search, and
//! BM25 only on first in-memory BM25 query: the app's search ranks through SQLite FTS5, so a
//! cached engine never pays for BM25 unless something asks for it.
//!
//! Each note's document is shared (`Arc`) with the engine it was refreshed from while the note is
//! unchanged, so a refresh after one edit formats, lowercases and hashes only the edited notes.

use std::sync::{Arc, OnceLock};

use sha2::{Digest, Sha256};

use crate::markdown::dialect::strip_comments;
use crate::model::Note;
use crate::search::bm25::Bm25Index;
use crate::search::semantic_corpus::SemanticCorpus;

/// What exact match, BM25 and the FTS row see for one note.
pub struct LexicalDocument {
    /// Title, summary and body with comments removed.
    text: String,
    /// Lowercased once at build time — search fires per keystroke, so exact match must not
    /// re-lowercase every document on every query.
    text_lower: String,
    /// SHA-256 of everything the note's FTS row holds (title, summary, text), so the SQLite index
    /// rewrites a note only when that changed.
    content_hash: [u8; 32],
}

impl LexicalDocument {
    fn for_note(note: &Note) -> LexicalDocument {
        let text = format!(
            "{}\n{}\n{}",
            note.title,
            note.summary,
            strip_comments(&note.body)
        );
        let mut hasher = Sha256::new();
        for field in [note.title.as_str(), note.summary.as_str(), text.as_str()] {
            // Length prefixes keep field boundaries apart ("ab"+"c" vs "a"+"bc").
            hasher.update((field.len() as u64).to_le_bytes());
            hasher.update(field.as_bytes());
        }
        LexicalDocument {
            text_lower: text.to_lowercase(),
            text,
            content_hash: hasher.finalize().into(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn text_lower(&self) -> &str {
        &self.text_lower
    }

    pub fn content_hash(&self) -> &[u8; 32] {
        &self.content_hash
    }
}

pub struct LexicalIndex {
    /// Parallel to the corpus notes.
    documents: Vec<Arc<LexicalDocument>>,
    bm25: OnceLock<Bm25Index>,
}

impl LexicalIndex {
    pub fn build(notes: &[Arc<Note>]) -> LexicalIndex {
        LexicalIndex::from_documents(
            notes
                .iter()
                .map(|note| Arc::new(LexicalDocument::for_note(note)))
                .collect(),
        )
    }

    /// The index for `notes`, reusing `previous`'s document for every note that is the very same
    /// `Arc` the previous corpus held (an unchanged note carried over by a cache refresh).
    pub fn refreshed(
        previous: &LexicalIndex,
        previous_corpus: &SemanticCorpus,
        notes: &[Arc<Note>],
    ) -> LexicalIndex {
        LexicalIndex::from_documents(
            notes
                .iter()
                .map(|note| {
                    previous_corpus
                        .index_of(note.id.as_str())
                        .filter(|&index| Arc::ptr_eq(&previous_corpus.notes()[index], note))
                        .map(|index| Arc::clone(&previous.documents[index]))
                        .unwrap_or_else(|| Arc::new(LexicalDocument::for_note(note)))
                })
                .collect(),
        )
    }

    fn from_documents(documents: Vec<Arc<LexicalDocument>>) -> LexicalIndex {
        LexicalIndex {
            documents,
            bm25: OnceLock::new(),
        }
    }

    pub fn documents(&self) -> &[Arc<LexicalDocument>] {
        &self.documents
    }

    pub fn bm25(&self) -> &Bm25Index {
        self.bm25.get_or_init(|| {
            Bm25Index::build_from_texts(self.documents.iter().map(|document| document.text()))
        })
    }

    #[cfg(test)]
    pub(crate) fn bm25_is_built(&self) -> bool {
        self.bm25.get().is_some()
    }
}
