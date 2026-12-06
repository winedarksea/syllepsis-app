//! Recovering a note's CRDT sidecar that this device synced before but no longer has on disk
//! (deleted, wiped, restored from an old backup). Peers still hold its history.

use std::collections::BTreeMap;

use super::note_merge::parse_note_bytes;
use super::{push_once, SyncEngine, SyncReport};
use crate::crdt::{CrdtBackend, NoteCrdt};
use crate::error::CoreResult;
use crate::model::Note;

impl SyncEngine {
    /// The replacement for `note`'s lost sidecar, holding `note.body`.
    ///
    /// Adopting the trusted remote sidecar keeps the shared history, so the local body lands as a
    /// minimal edit and later merges do not duplicate the text. It is loaded in a fresh op-id
    /// space: the op counters this device minted before the loss are unknown, and some may never
    /// have reached the remote. Without a trusted remote sidecar the body is reseeded as a new,
    /// unrelated history (reported in `rebuilt_sidecars`); merging that with a peer's copy can
    /// duplicate the body, which keeps every edit but needs a manual tidy.
    pub(super) fn recover_lost_sidecar(
        &self,
        note_rel: &str,
        sidecar_rel: &str,
        note: &Note,
        backend: &dyn CrdtBackend,
        remote_all: &BTreeMap<String, String>,
        report: &mut SyncReport,
    ) -> CoreResult<Box<dyn NoteCrdt>> {
        if let Some(remote_sidecar) =
            self.trusted_remote_sidecar_of_note(note_rel, sidecar_rel, backend, remote_all)?
        {
            let mut doc = backend.load_document_in_fresh_history(&self.actor, &remote_sidecar)?;
            doc.set_text(&note.body);
            // Not a rebuild (no history lost locally that peers lack), so not in the report.
            tracing::info!(
                note = note_rel,
                "adopted the remote CRDT sidecar for a lost local one"
            );
            return Ok(doc);
        }
        push_once(&mut report.rebuilt_sidecars, note_rel);
        Ok(backend.new_document(&self.actor, &note.body))
    }

    /// The remote sidecar's bytes, if the remote note exists, parses, and the sidecar agrees with
    /// its body (see [`Self::trusted_remote_sidecar`]).
    fn trusted_remote_sidecar_of_note(
        &self,
        note_rel: &str,
        sidecar_rel: &str,
        backend: &dyn CrdtBackend,
        remote_all: &BTreeMap<String, String>,
    ) -> CoreResult<Option<Vec<u8>>> {
        if !remote_all.contains_key(note_rel) {
            return Ok(None);
        }
        let Some(remote_note) = parse_note_bytes(&self.provider.get(note_rel)?) else {
            return Ok(None);
        };
        self.trusted_remote_sidecar(sidecar_rel, remote_all, backend, &remote_note.body)
    }
}
