//! Fixtures shared by the search cache's test modules (overlap, placement, import duplicates).

use super::{CacheScope, SearchCorpusCache};
use crate::embeddings::repository::write_test_sidecars;
use crate::model::Note;
use crate::storage::Book;

/// Save `note` and write its sidecar (as the embedding worker would), telling the cache.
pub(super) fn save_embedded_note(book: &Book, cache: &SearchCorpusCache, note: &Note) {
    book.save_note(note).unwrap();
    write_test_sidecars(book, std::slice::from_ref(note));
    cache.invalidate(CacheScope::note(&note.id));
}
