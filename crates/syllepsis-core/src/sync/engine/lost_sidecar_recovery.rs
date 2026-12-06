//! Recovering a note's CRDT sidecar that this device synced before but no longer has on disk
//! (deleted, wiped). Peers still hold its history.

use std::collections::BTreeMap;

use super::note_merge::parse_note_bytes;
use super::{push_once, SyncEngine, SyncReport};
use crate::crdt::{CrdtBackend, NoteCrdt};
use crate::model::Note;

impl SyncEngine {
    /// The replacement for `note`'s lost sidecar, holding exactly `note.body`, or `None` if one
    /// could not be built faithfully (nothing should be written then).
    ///
    /// The trusted remote sidecar is adopted only when the remote note body equals the local one:
    /// then the shared history already says what the local file says, and later merges do not
    /// duplicate the text. If the bodies differ, the local body cannot be applied as a diff
    /// against the remote text: that diff would delete remote edits this device never saw, and
    /// the merge would keep the deletion. So the body is reseeded as a new, unrelated history
    /// (reported in `rebuilt_sidecars`); merging it may duplicate text but never loses any.
    /// Both paths use a fresh op-id space: this device's pre-loss op counters are unknown.
    pub(super) fn recover_lost_sidecar(
        &self,
        note_rel: &str,
        sidecar_rel: &str,
        note: &Note,
        backend: &dyn CrdtBackend,
        remote_all: &BTreeMap<String, String>,
        report: &mut SyncReport,
    ) -> Option<Box<dyn NoteCrdt>> {
        let adopted = self
            .adoptable_remote_sidecar(note_rel, sidecar_rel, note, backend, remote_all)
            .and_then(|remote_sidecar| {
                backend
                    .load_document_in_fresh_history(&self.actor, &remote_sidecar)
                    .map_err(|error| {
                        tracing::warn!(note = note_rel, %error, "cannot adopt remote sidecar");
                    })
                    .ok()
            });
        let doc = match adopted {
            Some(doc) => {
                // Not a rebuild (the remote history matches the file), so not in the report.
                tracing::info!(
                    note = note_rel,
                    "adopted the remote CRDT sidecar for a lost one"
                );
                doc
            }
            None => {
                push_once(&mut report.rebuilt_sidecars, note_rel);
                backend.new_document(&self.actor, &note.body)
            }
        };
        if doc.text() != note.body {
            tracing::error!(
                note = note_rel,
                "recovered CRDT sidecar text differs from the note; not writing it"
            );
            return None;
        }
        Some(doc)
    }

    /// The remote sidecar's bytes, if the remote note parses, its body equals `note.body`, and
    /// the sidecar agrees with it (see [`Self::trusted_remote_sidecar`]). A failed remote read is
    /// logged and treated as "nothing to adopt": the reseed fallback is safe, and one unreachable
    /// file must not fail the whole pass.
    fn adoptable_remote_sidecar(
        &self,
        note_rel: &str,
        sidecar_rel: &str,
        note: &Note,
        backend: &dyn CrdtBackend,
        remote_all: &BTreeMap<String, String>,
    ) -> Option<Vec<u8>> {
        if !remote_all.contains_key(note_rel) {
            return None;
        }
        let remote_note_bytes = match self.provider.get(note_rel) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::warn!(note = note_rel, %error, "cannot read remote note to recover its sidecar");
                return None;
            }
        };
        let remote_note = parse_note_bytes(&remote_note_bytes)?;
        if remote_note.body != note.body {
            return None;
        }
        match self.trusted_remote_sidecar(sidecar_rel, remote_all, backend, &remote_note.body) {
            Ok(trusted) => trusted,
            Err(error) => {
                tracing::warn!(note = note_rel, %error, "cannot read remote sidecar to recover it");
                None
            }
        }
    }
}
