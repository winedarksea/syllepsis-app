//! Embedding sidecars changed on both sides: keep the record the book prefers, never a copy.
//! Remote before local, as for note merges (see [`note_merge`](super::note_merge) rule 5).

use std::collections::BTreeMap;

use super::deferral::DeferralReason;
use super::local_apply_gate::LocalApplyOutcome;
use super::note_merge::{not_listed_for_both_sides_change, BothSidesChangedOutcome};
use super::SyncEngine;
use crate::error::CoreResult;
use crate::sync::local_folder::content_revision;
use crate::sync::state::SyncState;

impl SyncEngine {
    pub(super) fn resolve_embedding_conflict(
        &self,
        path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
    ) -> CoreResult<BothSidesChangedOutcome> {
        let local_bytes = std::fs::read(self.full(path))?;
        let local_hash = content_revision(&local_bytes);
        // Bound to the listing: the winner is picked from these bytes, and the conditional put
        // below expects the listed revision, so ranking a newer unlisted record would at best
        // waste the pass and at worst (an ABA rewrite back to the listed bytes) overwrite it.
        let remote_bytes = match self.get_as_listed(path, remote_all) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return Err(not_listed_for_both_sides_change(path)),
            Err(reason) => return Ok(BothSidesChangedOutcome::Deferred(reason)),
        };
        let book = self.embedding_preference_book()?;
        let local_rank = crate::embeddings::sidecar_preference_rank(book, &local_bytes);
        let remote_rank = crate::embeddings::sidecar_preference_rank(book, &remote_bytes);
        let winner = if local_rank >= remote_rank {
            local_bytes
        } else {
            remote_bytes
        };
        let Some(mark) = self.put_bytes_as_listed(path, &winner)? else {
            return Ok(BothSidesChangedOutcome::Deferred(
                DeferralReason::RemoteChangedSinceListing,
            ));
        };
        let outcome = self.apply_local_if_unchanged(path, Some(&local_hash), &mut || {
            self.write_local(path, &winner)
        })?;
        if outcome == LocalApplyOutcome::ChangedDuringPass {
            return Ok(BothSidesChangedOutcome::Deferred(
                DeferralReason::LocalEditDuringPass,
            ));
        }
        mark.record(state);
        Ok(BothSidesChangedOutcome::Conflicted)
    }

    /// The book handle [`Self::resolve_embedding_conflict`] ranks sidecars against, opened at most
    /// once per pass. `Book::open` re-reads the book metadata and config and rebuilds the note-id
    /// index over every note file, so opening it per conflicting sidecar made a pass with N
    /// conflicting embeddings pay N full book opens for one pass-invariant answer.
    ///
    /// A lazy `OnceLock` on the engine (rather than an eager open in `new`, or an extra parameter
    /// threaded through `apply`) fits this structure best: an engine is constructed per pass, so its
    /// lifetime *is* the pass scope; every existing `&self` signature stays as it is; and the
    /// overwhelmingly common pass with no embedding conflict still never opens the book at all.
    /// Opening lazily also keeps the snapshot taken at the same point in the pass as before, since
    /// plan actions are applied in ascending path order and `_embeddings/` sorts after every note
    /// (`{ulid}.md`) and after `_categories/`/`_commentary/`: whatever those actions wrote is already
    /// on disk. Note bodies are re-read from disk per ranking call, so only the id index and config
    /// are snapshotted, and later actions touch neither.
    fn embedding_preference_book(&self) -> CoreResult<&crate::storage::Book> {
        if let Some(book) = self.embedding_preference_book_cache.get() {
            return Ok(book);
        }
        let book = crate::storage::Book::open(&self.book_root)?;
        // `set` only fails if another caller installed an equivalent handle first; either handle is
        // an equally valid snapshot, so the loser simply uses the winner's.
        let _ = self.embedding_preference_book_cache.set(book);
        Ok(self
            .embedding_preference_book_cache
            .get()
            .expect("just initialized"))
    }
}
