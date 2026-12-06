//! Existence-aware note reads and id listings for [`FsNoteStore`].
//!
//! Split from `store.rs` to keep that file focused on the [`NoteStore`] trait impl.

use super::*;

impl FsNoteStore {
    /// Read and parse a note, or `Ok(None)` when it does not exist.
    ///
    /// `Ok(None)` means exactly one thing: the id is not indexed, or its file is gone (`NotFound`,
    /// even after a re-scan). A file that exists but fails to parse, or any other I/O error, is an
    /// `Err` — callers must never treat a corrupt note as absent, or they could overwrite or
    /// delete it.
    pub fn read_note_if_exists(&self, id: &NoteId) -> CoreResult<Option<Note>> {
        match self.read_note_content_if_exists(id)? {
            Some(content) => frontmatter::parse_note(&content).map(Some),
            None => Ok(None),
        }
    }

    /// Where `id`'s file lives, or `None` when it is not indexed. For callers that must read or
    /// replace the stored bytes verbatim (managed sync's whole-note exchange). An id found in more
    /// than one file is an `Err`: either path would be the wrong one.
    pub fn indexed_note_file_path(&self, id: &NoteId) -> CoreResult<Option<PathBuf>> {
        self.refuse_duplicated_id(id)?;
        Ok(self.path_for(id))
    }

    /// Every note id currently in the index, sorted, including ids whose files fail full
    /// `parse_note` (the index needs only a readable frontmatter id) and ids found in more than
    /// one file (which every per-id operation refuses until resolved, but which do exist).
    ///
    /// Reflects the index as of the last `refresh`/`write_note`/`delete_note`; it does not stat
    /// files. Files whose frontmatter id itself is unreadable have no id and so cannot appear
    /// here: see [`unparseable_note_paths`](Self::unparseable_note_paths).
    pub fn indexed_note_ids_including_unparseable(&self) -> Vec<NoteId> {
        let mut ids: Vec<NoteId> = self
            .index
            .read()
            .expect("index lock poisoned")
            .values()
            .map(|entry| entry.id.clone())
            .collect();
        ids.extend(self.duplicated_note_ids());
        ids.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        ids
    }

    /// Book-relative paths of note files whose frontmatter id could not be read on the last
    /// `refresh` (missing frontmatter, bad YAML, bad id). These are the notes that
    /// [`indexed_note_ids_including_unparseable`](Self::indexed_note_ids_including_unparseable)
    /// cannot list by id; together the two cover every note file seen by the last scan.
    pub fn unparseable_note_paths(&self) -> Vec<String> {
        self.id_scan_issues
            .read()
            .expect("id_scan_issues lock poisoned")
            .iter()
            .map(|issue| issue.path.clone())
            .collect()
    }

    /// Raw file content for `id`, or `None` when it is not indexed or its file is `NotFound`.
    ///
    /// A stale index entry (file renamed/moved externally) triggers one re-scan before giving up.
    /// An id found in more than one file is an `Err`, never `None`: see `store_duplicates.rs`.
    pub(super) fn read_note_content_if_exists(&self, id: &NoteId) -> CoreResult<Option<String>> {
        self.refuse_duplicated_id(id)?;
        let Some(path) = self.path_for(id) else {
            return Ok(None);
        };
        match fs::read_to_string(&path) {
            Ok(content) => return Ok(Some(content)),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        self.refresh()?;
        self.refuse_duplicated_id(id)?;
        let Some(path) = self.path_for(id) else {
            return Ok(None);
        };
        match fs::read_to_string(&path) {
            Ok(content) => Ok(Some(content)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// The indexed note whose file is at `relative_path` (book-relative, `/`-separated), if any.
    /// For a watcher event on a file whose name does not carry its id.
    pub fn note_id_at_relative_path(&self, relative_path: &str) -> Option<NoteId> {
        self.index
            .read()
            .expect("index lock poisoned")
            .values()
            .find(|entry| self.relative_path(&entry.path) == relative_path)
            .map(|entry| entry.id.clone())
    }

    /// Whether the file at `relative_path` is in the state this store last left it in (see
    /// [`OwnWriteLedger`]); `current_bytes` is `None` when the file is absent.
    pub fn is_own_write(&self, relative_path: &str, current_bytes: Option<&[u8]>) -> bool {
        self.own_writes
            .matches_current_state(relative_path, current_bytes)
    }

    /// Record a write to a book file made outside the note/category methods (the book config).
    pub fn record_own_write(&self, path: &Path, bytes: &[u8]) {
        self.own_writes
            .record_content(&self.relative_path(path), bytes);
    }

    /// Note and category changes made through this store (see [`StoreChangeLog`]).
    pub fn change_log(&self) -> &crate::storage::store_change_log::StoreChangeLog {
        &self.change_log
    }

    pub(super) fn record_own_removal(&self, path: &Path) {
        self.own_writes.record_removal(&self.relative_path(path));
    }
}

#[cfg(test)]
#[path = "store_lookup_tests.rs"]
mod tests;
