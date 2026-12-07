//! A lane's open `Book`, kept between jobs. `Book::open` reads and parses every note and
//! commentary file, so opening per job made a re-embed sweep N × N reads.
//!
//! The cached book stays valid without per-job rescans because the store reads note files live
//! through its id index, and category flags are re-read on every gate check. What it holds in
//! memory and can go stale is the config and book metadata (compared by file content, which is a
//! few hundred bytes and immune to coarse mtime granularity) and the id index (a note created
//! after the open is found by `read_job_note`'s one rescan). Anything else that changes the book
//! wholesale (a sync pass, an external category or config edit) bumps the worker's shared book
//! generation, which forces a reopen.
//!
//! The worker only reads `_config.yaml`; it never writes it, so it needs no config revision of its
//! own (its byte comparison above is the same check, used for freshness). Should a background job
//! ever need to change a setting, it must go through `Book::update_config_if_unchanged` with the
//! revision of the bytes it read, re-reading and retrying its one narrow change on `Stale` (a
//! worker has no user to re-apply for it), never writing a cached `Config` back whole.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use syllepsis_core::id::NoteId;
use syllepsis_core::model::Note;
use syllepsis_core::storage::{layout, Book};

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkerBookIdentity {
    book_root: PathBuf,
    models_root: PathBuf,
    book_generation: u64,
    /// `None` when the file is absent (`Book::open` then uses defaults).
    config_file_bytes: Option<Vec<u8>>,
    book_meta_file_bytes: Option<Vec<u8>>,
}

impl WorkerBookIdentity {
    fn current(book_root: &Path, models_root: &Path, book_generation: u64) -> Self {
        WorkerBookIdentity {
            book_root: book_root.to_path_buf(),
            models_root: models_root.to_path_buf(),
            book_generation,
            config_file_bytes: std::fs::read(layout::config_path(book_root)).ok(),
            book_meta_file_bytes: std::fs::read(layout::book_meta_path(book_root)).ok(),
        }
    }
}

pub(super) struct CachedWorkerBook {
    /// Shared with `LocalAiWorker`; bumped by `invalidate_cached_books`.
    book_generation: Arc<AtomicU64>,
    cached: Option<(WorkerBookIdentity, Book)>,
}

impl CachedWorkerBook {
    pub(super) fn new(book_generation: Arc<AtomicU64>) -> Self {
        CachedWorkerBook {
            book_generation,
            cached: None,
        }
    }

    /// The book at `book_root`, reopened only when its identity changed since the last job.
    pub(super) fn book_for(
        &mut self,
        book_root: &Path,
        models_root: &Path,
    ) -> Result<&Book, String> {
        let identity = WorkerBookIdentity::current(
            book_root,
            models_root,
            self.book_generation.load(Ordering::SeqCst),
        );
        let still_current = self
            .cached
            .as_ref()
            .is_some_and(|(cached_identity, _)| *cached_identity == identity);
        if !still_current {
            self.cached = None;
            let book = Book::open(book_root)
                .map(|book| book.with_models_root(models_root))
                .map_err(|error| error.to_string())?;
            self.cached = Some((identity, book));
        }
        Ok(&self
            .cached
            .as_ref()
            .expect("worker book was cached above")
            .1)
    }
}

/// The note as stored now, or `None` when it no longer exists. The store's index never rescans
/// for an unknown id, so a note created after the book was cached is found by one refresh.
pub(super) fn read_job_note(book: &Book, note_id: &NoteId) -> Result<Option<Note>, String> {
    if let Some(note) = book
        .store
        .read_note_if_exists(note_id)
        .map_err(|error| error.to_string())?
    {
        return Ok(Some(note));
    }
    book.store.refresh().map_err(|error| error.to_string())?;
    book.store
        .read_note_if_exists(note_id)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::model::ObjectType;
    use syllepsis_core::storage::NoteStore;

    #[test]
    fn cached_book_is_reused_until_config_or_generation_changes() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("book");
        let mut opened = Book::create(&root, "Cache").unwrap();
        let generation = Arc::new(AtomicU64::new(0));
        let mut cache = CachedWorkerBook::new(Arc::clone(&generation));
        let models_root = directory.path().join("models");

        let first = cache.book_for(&root, &models_root).unwrap() as *const Book;
        let second = cache.book_for(&root, &models_root).unwrap() as *const Book;
        assert_eq!(first, second, "an unchanged book must not be reopened");

        let revision = opened.config_revision().to_string();
        opened
            .update_config_if_unchanged(&revision, |config| {
                config.search.related_minimum_similarity = 0.5
            })
            .unwrap();
        let after_config = cache.book_for(&root, &models_root).unwrap();
        assert_eq!(after_config.config.search.related_minimum_similarity, 0.5);

        generation.fetch_add(1, Ordering::SeqCst);
        let before = cache.cached.as_ref().unwrap().0.book_generation;
        cache.book_for(&root, &models_root).unwrap();
        assert_eq!(cache.cached.as_ref().unwrap().0.book_generation, before + 1);
    }

    #[test]
    fn read_job_note_finds_a_note_created_after_the_book_was_cached() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("book");
        let writer = Book::create(&root, "Late note").unwrap();
        let mut cache = CachedWorkerBook::new(Arc::new(AtomicU64::new(0)));
        let models_root = directory.path().join("models");
        cache.book_for(&root, &models_root).unwrap();

        let mut note = writer.new_note(ObjectType::Note, "Written later").unwrap();
        note.body = "late body".into();
        writer.store.write_note(&note).unwrap();

        let cached_book = cache.book_for(&root, &models_root).unwrap();
        let read = read_job_note(cached_book, &note.id).unwrap().unwrap();
        assert_eq!(read.body, "late body");
        let missing = NoteId::generate("note", "never written");
        assert!(read_job_note(cached_book, &missing).unwrap().is_none());
    }
}
