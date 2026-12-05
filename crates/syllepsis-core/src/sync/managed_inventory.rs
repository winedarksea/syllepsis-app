//! Which notes exist locally, including the ones managed sync cannot read.
//!
//! `read_all_notes` silently omits files that fail to parse (and ids found in two files). Managed
//! sync must not mistake those for "absent locally": it would rebuild the cloud copy over the
//! broken file and lose local edits that were never uploaded. So every "does this note exist
//! here?" question goes through this inventory instead.

use std::collections::BTreeSet;
use std::path::Path;

use crate::error::CoreResult;
use crate::id::NoteId;
use crate::storage::{layout, Book, NoteStore};

pub(super) struct LocalNoteInventory {
    /// Indexed ids `read_all_notes` could not return: parse failures and duplicated ids.
    pub(super) unreadable_note_ids: Vec<NoteId>,
    /// Ulids of notes that parsed; the only ones managed sync reads or writes.
    readable_ulids: BTreeSet<String>,
    /// Ulid of every indexed note file, readable or not.
    indexed_ulids: BTreeSet<String>,
    /// Lowercased file names of note files whose frontmatter id itself is unreadable.
    id_less_note_file_names: Vec<String>,
}

impl LocalNoteInventory {
    /// Scan the book. The store is refreshed first so files changed outside the app are seen.
    pub(super) fn scan(book: &Book) -> CoreResult<LocalNoteInventory> {
        book.store.refresh()?;
        let readable_ulids: BTreeSet<String> = book
            .store
            .read_all_notes()?
            .iter()
            .map(|note| note.id.ulid().to_string())
            .collect();
        let indexed_ids = book.store.indexed_note_ids_including_unparseable();
        let unreadable_note_ids = indexed_ids
            .iter()
            .filter(|id| !readable_ulids.contains(id.ulid()))
            .cloned()
            .collect();
        let indexed_ulids = indexed_ids.iter().map(|id| id.ulid().to_string()).collect();
        let id_less_note_file_names = book
            .store
            .unparseable_note_paths()
            .iter()
            .filter_map(|path| Path::new(path).file_name()?.to_str().map(str::to_lowercase))
            .collect();
        Ok(LocalNoteInventory {
            readable_ulids,
            unreadable_note_ids,
            indexed_ulids,
            id_less_note_file_names,
        })
    }

    /// True when some local file may hold this note, readable or not. A file with no readable id
    /// counts when its name carries the ulid (note files are named `<id>.md`): writing over it
    /// could destroy the user's only copy, so the guard errs towards "exists".
    pub(super) fn has_local_file_for(&self, book_root: &Path, id: &NoteId) -> bool {
        let ulid = id.ulid();
        if self.indexed_ulids.contains(ulid) {
            return true;
        }
        if book_root.join(layout::note_filename(id)).exists() {
            return true;
        }
        let lowercase_ulid = ulid.to_lowercase();
        self.id_less_note_file_names
            .iter()
            .any(|file_name| file_name.contains(&lowercase_ulid))
    }

    /// Whether any local note file is present but unreadable.
    pub(super) fn has_unreadable_files(&self) -> bool {
        !self.unreadable_note_ids.is_empty() || !self.id_less_note_file_names.is_empty()
    }

    pub(super) fn is_readable(&self, id: &NoteId) -> bool {
        self.readable_ulids.contains(id.ulid())
    }
}
