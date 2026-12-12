//! The open book's `_derived/search.sqlite` connection, kept by [`SearchCorpusCache`] so a search
//! does not reopen the file, re-apply `secure_delete` and re-check the schema every time.
//! [`SearchCorpusCache::invalidate_all`] (book close, relock, memory trim) drops it.

use std::path::{Path, PathBuf};

use super::SearchCorpusCache;
use crate::error::CoreResult;
use crate::search::sqlite_index::SQLITE_SEARCH_DB;
use crate::search::SqliteSearchIndex;
use crate::storage::{layout, Book};

pub(super) struct CachedSearchIndex {
    book_root: PathBuf,
    index: SqliteSearchIndex,
}

impl SearchCorpusCache {
    /// Run `use_index` on `book`'s search index, opening it if no connection for this book is
    /// held. A failed call drops the connection, so the next search starts from a fresh open.
    pub fn with_search_index<T>(
        &self,
        book: &Book,
        use_index: impl FnOnce(&mut SqliteSearchIndex) -> CoreResult<T>,
    ) -> CoreResult<T> {
        let mut slot = self
            .search_index
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let derived_dir = layout::derived_dir(&book.root);
        let reusable = slot
            .as_ref()
            .is_some_and(|cached| held_connection_is_current(cached, &book.root, &derived_dir));
        if !reusable {
            *slot = None;
            *slot = Some(CachedSearchIndex {
                book_root: book.root.clone(),
                index: SqliteSearchIndex::open(&derived_dir)?,
            });
        }
        let cached = slot.as_mut().expect("search index was opened above");
        let outcome = use_index(&mut cached.index);
        if outcome.is_err() {
            *slot = None;
        }
        outcome
    }

    pub(super) fn drop_search_index(&self) {
        *self
            .search_index
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }
}

/// Same book, and its file is still there: a connection to a deleted file would keep writing
/// note text into an unlinked inode that purges (which open by path) can no longer reach.
fn held_connection_is_current(
    cached: &CachedSearchIndex,
    book_root: &Path,
    derived_dir: &Path,
) -> bool {
    cached.book_root == book_root && derived_dir.join(SQLITE_SEARCH_DB).exists()
}
