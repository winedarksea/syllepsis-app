//! Refuses a first pass that would mix two populated folders after the remote root changed.
//!
//! When the saved [`SyncState`](crate::sync::SyncState) was recorded against another remote root
//! (sync re-pointed at another folder, or a cloud root moved), the pass starts from empty state:
//! it never deletes, but it would still pull every foreign file into the book, push every note
//! into the foreign folder, and turn each differing pair into a conflict. That is only safe when
//! one side is empty, or when the new folder holds a copy of this same notebook (its `_book.md`
//! carries this book's `book_id`): the copies share CRDT history and merge, and empty state plans
//! no deletions (any that appear still pass the mass-deletion guard). Otherwise, with files on
//! both sides, the pass is refused before anything is written (this runs before the sidecar
//! reconcile), and the user decides via Forget sync state, which deletes the saved state: an
//! absent state is a fresh first sync, never refused here.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::SyncEngine;
use crate::error::{CoreError, CoreResult};
use crate::markdown::split_frontmatter;
use crate::storage::layout::BOOK_META_FILE;

impl SyncEngine {
    /// `set_aside_remote_root` is the root the saved state was recorded against, when it differs
    /// from the provider's (see [`SyncState::load_for_remote_root`](crate::sync::SyncState::load_for_remote_root)).
    pub(super) fn refuse_populated_folder_change(
        &self,
        set_aside_remote_root: Option<&str>,
        remote_all: &BTreeMap<String, String>,
    ) -> CoreResult<()> {
        let Some(previous_remote_root) = set_aside_remote_root else {
            return Ok(());
        };
        let remote_file_count = remote_all
            .keys()
            .filter(|path| self.is_syncable_primary_path(path))
            .count();
        if remote_file_count == 0 {
            return Ok(());
        }
        let local_has_syncable_files = self
            .walk_files()?
            .iter()
            .any(|path| self.is_syncable_local_path(path));
        if !local_has_syncable_files {
            return Ok(());
        }
        if self.remote_holds_a_copy_of_this_notebook(remote_all)? {
            return Ok(());
        }
        Err(CoreError::SyncFolderChangedWithExistingFiles {
            previous_remote_root: previous_remote_root.to_string(),
            new_remote_root: self.provider.resolved_remote_root(),
            remote_file_count,
        })
    }

    /// Whether the remote's `_book.md` names the same `book_id` as this book's. A missing or
    /// unparseable file on either side, or a missing id, is not a match (the pass is refused).
    fn remote_holds_a_copy_of_this_notebook(
        &self,
        remote_all: &BTreeMap<String, String>,
    ) -> CoreResult<bool> {
        if !remote_all.contains_key(BOOK_META_FILE) {
            return Ok(false);
        }
        let local_book_meta = match std::fs::read(self.book_root.join(BOOK_META_FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        let Some(local_book_id) = book_id_in_book_metadata(&local_book_meta) else {
            return Ok(false);
        };
        let remote_book_meta = self.provider.get(BOOK_META_FILE)?;
        Ok(book_id_in_book_metadata(&remote_book_meta).as_deref() == Some(local_book_id.as_str()))
    }
}

/// Only the identity field: parsing the full `BookMetadata` would substitute a fresh random
/// `book_id` for a missing one.
#[derive(Deserialize)]
struct BookMetadataIdentity {
    book_id: Option<String>,
}

/// The non-empty `book_id` in a `_book.md`'s frontmatter, if it has one.
fn book_id_in_book_metadata(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let (frontmatter, _) = split_frontmatter(text)?;
    serde_yaml::from_str::<BookMetadataIdentity>(&frontmatter)
        .ok()?
        .book_id
        .filter(|book_id| !book_id.trim().is_empty())
}
