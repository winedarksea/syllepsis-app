//! Step 2 of a pass: fold each note's markdown body (the local source of truth) into its CRDT
//! sidecar, so an edit made in the editor *or* by an external tool is captured before diffing.

use std::collections::BTreeMap;

use super::deferral::DeferralReason;
use super::local_apply_gate::LocalApplyOutcome;
use super::sidecar_lineage::{LocalSidecar, RemoteSidecarLookup};
use super::{push_once, SyncEngine, SyncReport};
use crate::error::CoreResult;
use crate::markdown::frontmatter;
use crate::storage::atomic::write_atomic;
use crate::sync::local_folder::content_revision;
use crate::sync::state::SyncState;
use crate::sync::{is_note_md, sidecar_rel_path};

/// Whether one note's sidecar pass finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SidecarReconcileOutcome {
    /// Written, or nothing to write (sidecar current, note unparseable, history left to the merge).
    Settled,
    /// Left for the next pass; the caller defers the path.
    Deferred(DeferralReason),
}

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
            if !is_note_md(&rel) {
                continue;
            }
            // `sync` skips deferred paths. After an edit during the pass, the fingerprint would see
            // the new body while the sidecar still holds the old one, and the CRDT-sidecar engine
            // would push that torn pair; after a failed remote read, the history choice is unmade.
            if let SidecarReconcileOutcome::Deferred(reason) =
                self.reconcile_note_sidecar(&rel, state, remote_all, report)?
            {
                report.defer(&rel, reason);
            }
        }
        Ok(())
    }

    /// Fold one note's current markdown body into its sidecar (creating, rebuilding or adopting
    /// it as needed, see [`sidecar_lineage`](super::sidecar_lineage)). Also used mid-pass when an
    /// editor save lands after step 2, so the merge that follows starts from the body on disk.
    ///
    /// The sidecar is written only if the note still holds the bytes it was computed from: an
    /// in-app save in between writes its own, newer sidecar, which a sidecar for the old body
    /// must not replace (deferred as `LocalEditDuringPass`).
    pub(super) fn reconcile_note_sidecar(
        &self,
        rel: &str,
        state: &SyncState,
        remote_all: &BTreeMap<String, String>,
        report: &mut SyncReport,
    ) -> CoreResult<SidecarReconcileOutcome> {
        let markdown_bytes = std::fs::read(self.full_contained(rel)?)?;
        let markdown_hash = content_revision(&markdown_bytes);
        let markdown = String::from_utf8(markdown_bytes)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        let note = match frontmatter::parse_note(&markdown) {
            Ok(note) => note,
            Err(_) => {
                push_once(&mut report.skipped_unparseable, rel);
                return Ok(SidecarReconcileOutcome::Settled);
            }
        };
        let Some(sidecar_rel) = sidecar_rel_path(rel) else {
            return Ok(SidecarReconcileOutcome::Settled);
        };
        let sidecar_full = self.full_contained(&sidecar_rel)?;
        let backend = self.doc_backend_for(&note);
        let local = self.load_local_sidecar(&sidecar_full, backend)?;
        let local_sidecar_is_unreadable = matches!(local, LocalSidecar::Unreadable);
        let remote_lookup = if Self::local_sidecar_needs_lineage_check(
            rel,
            &sidecar_rel,
            &local,
            state,
            remote_all,
        ) {
            self.lookup_trusted_remote_sidecar(rel, &sidecar_rel, backend, remote_all)
        } else {
            RemoteSidecarLookup::Unavailable
        };
        let doc_to_write = match remote_lookup {
            RemoteSidecarLookup::Deferred(reason) => {
                return Ok(SidecarReconcileOutcome::Deferred(reason))
            }
            RemoteSidecarLookup::Trusted(remote) => self.reconcile_against_trusted_remote(
                rel,
                &note,
                local,
                &remote,
                Self::remote_is_known_ancestor(rel, state, remote_all),
                backend,
            )?,
            RemoteSidecarLookup::Unavailable => self.reconcile_without_remote(
                rel,
                &note,
                local,
                state.files.contains_key(&sidecar_rel),
                backend,
                report,
            ),
        };
        let Some(doc) = doc_to_write else {
            return Ok(SidecarReconcileOutcome::Settled);
        };
        let snapshot = doc.snapshot()?;
        Ok(
            match self.apply_local_if_unchanged(rel, Some(&markdown_hash), &mut || {
                if local_sidecar_is_unreadable {
                    self.keep_unreadable_sidecar_for_recovery(&sidecar_rel, &sidecar_full, &note)?;
                }
                write_atomic(&sidecar_full, &snapshot)
            })? {
                LocalApplyOutcome::Applied => SidecarReconcileOutcome::Settled,
                LocalApplyOutcome::ChangedDuringPass => {
                    SidecarReconcileOutcome::Deferred(DeferralReason::LocalEditDuringPass)
                }
            },
        )
    }
}
