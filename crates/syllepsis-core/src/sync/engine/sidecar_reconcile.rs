//! Step 2 of a pass: fold each note's markdown body (the local source of truth) into its CRDT
//! sidecar, so an edit made in the editor *or* by an external tool is captured before diffing.

use std::collections::BTreeMap;

use super::deferral::DeferralReason;
use super::local_apply_gate::LocalApplyOutcome;
use super::{push_once, SyncEngine, SyncReport};
use crate::crdt::NoteCrdt;
use crate::error::CoreResult;
use crate::markdown::frontmatter;
use crate::storage::atomic::write_atomic;
use crate::sync::local_folder::content_revision;
use crate::sync::state::SyncState;
use crate::sync::{is_note_md, sidecar_rel_path};

impl SyncEngine {
    /// Ensure every local note has a sidecar whose CRDT text equals its markdown body.
    /// A note that fails to parse (bad frontmatter) or a sidecar that fails to load (corrupt
    /// `.crdt` file) must never fail the whole sync pass — the file stays exactly as it is on
    /// disk (see [`local_fingerprints`](Self::local_fingerprints)'s invariant) and the issue is
    /// reported instead.
    pub(super) fn reconcile_sidecars(
        &self,
        state: &SyncState,
        remote_all: &BTreeMap<String, String>,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        for rel in self.walk_files()? {
            if is_note_md(&rel)
                && self.reconcile_note_sidecar(&rel, state, remote_all, report)?
                    == LocalApplyOutcome::ChangedDuringPass
            {
                // `sync` skips deferred paths: the fingerprint would see the new body while the
                // sidecar still holds the old one, and the CRDT-sidecar engine would push that
                // torn pair. The next pass reconciles the settled body first.
                report.defer(&rel, DeferralReason::LocalEditDuringPass);
            }
        }
        Ok(())
    }

    /// Fold one note's current markdown body into its sidecar (creating or rebuilding it as
    /// needed). Also used mid-pass when an editor save lands after step 2, so the merge that
    /// follows starts from the body actually on disk.
    ///
    /// The sidecar is written only if the note still holds the bytes it was computed from: an
    /// in-app save in between writes its own, newer sidecar, which a sidecar for the old body
    /// must not replace; `ChangedDuringPass` is returned and the caller defers the path.
    /// `Applied` also covers "nothing to write" (sidecar current, note unparseable).
    pub(super) fn reconcile_note_sidecar(
        &self,
        rel: &str,
        state: &SyncState,
        remote_all: &BTreeMap<String, String>,
        report: &mut SyncReport,
    ) -> CoreResult<LocalApplyOutcome> {
        let markdown_bytes = std::fs::read(self.full_contained(rel)?)?;
        let markdown_hash = content_revision(&markdown_bytes);
        let markdown = String::from_utf8(markdown_bytes)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        let note = match frontmatter::parse_note(&markdown) {
            Ok(note) => note,
            Err(_) => {
                push_once(&mut report.skipped_unparseable, rel);
                return Ok(LocalApplyOutcome::Applied);
            }
        };
        let Some(sidecar_rel) = sidecar_rel_path(rel) else {
            return Ok(LocalApplyOutcome::Applied);
        };
        let sidecar_full = self.full_contained(&sidecar_rel)?;
        let backend = self.doc_backend_for(&note);
        let doc_to_write: Option<Box<dyn NoteCrdt>> = if sidecar_full.exists() {
            let (mut doc, corrupt) =
                match backend.load_document(&self.actor, &std::fs::read(&sidecar_full)?) {
                    Ok(doc) => (doc, false),
                    Err(_) => {
                        // Corrupt sidecar: markdown is the source of truth, rebuild from it. Also
                        // the migration path for a pre-existing Loro sidecar on a note that has
                        // since been locked: it fails to load under LWW and rebuilds here.
                        push_once(&mut report.rebuilt_sidecars, rel);
                        (backend.new_document(&self.actor, &note.body), true)
                    }
                };
            if corrupt || doc.text() != note.body {
                doc.set_text(&note.body); // captures the local/external edit (idempotent if equal)
                Some(doc)
            } else {
                None
            }
        } else if state.files.contains_key(&sidecar_rel) {
            self.recover_lost_sidecar(rel, &sidecar_rel, &note, backend, remote_all, report)
        } else {
            Some(backend.new_document(&self.actor, &note.body))
        };
        let Some(doc) = doc_to_write else {
            return Ok(LocalApplyOutcome::Applied);
        };
        let snapshot = doc.snapshot()?;
        self.apply_local_if_unchanged(rel, Some(&markdown_hash), &mut || {
            write_atomic(&sidecar_full, &snapshot)
        })
    }
}
