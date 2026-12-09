//! Which CRDT history a note's local sidecar should carry when the remote holds a trusted one.
//!
//! The local sidecar may be missing (deleted, wiped, a fresh clone of the book), unreadable, or
//! present but sharing no history with the remote one (an in-app save reseeded it after a loss).
//! Merging such a sidecar with the remote splices two unrelated copies of the text together, and
//! diffing the local body onto the remote history can delete remote edits this device never saw.
//! So the remote history is adopted (in a fresh op-id space: this device's earlier counters are
//! unknown), and the local body is either already in it, applied on top of it, or kept apart:
//! 1. **Same body**: adopt the remote history as is.
//! 2. **The remote is the known ancestor** (the remote note is still the revision this device
//!    last synced, so the local body descends from it): adopt it, then apply the local body as
//!    an ordinary edit.
//! 3. **Unknown ancestor**: the sidecar pass writes nothing; `merge_note` adopts the remote and
//!    keeps the local body as a conflict copy. User text survives in every branch.
//!
//! With no trusted remote sidecar, a lost local one is reseeded from the markdown body (reported
//! in `rebuilt_sidecars`): merging it may duplicate text but never loses any.

use std::collections::BTreeMap;
use std::path::Path;

use super::deferral::DeferralReason;
use super::note_merge::parse_note_bytes;
use super::{push_once, SyncEngine, SyncReport};
use crate::crdt::{CrdtBackend, NoteCrdt};
use crate::error::CoreResult;
use crate::model::Note;
use crate::sync::local_folder::content_revision;
use crate::sync::state::SyncState;
use crate::sync::trash::move_to_sync_trash;
use chrono::Utc;

/// The local sidecar as found on disk.
pub(super) enum LocalSidecar {
    Loaded {
        document: Box<dyn NoteCrdt>,
        /// Content hash of the file, to tell a sidecar unchanged since the last sync.
        file_hash: String,
    },
    Missing,
    /// Present but does not load under the note's backend (corrupt, or a Loro sidecar of a note
    /// that has since been PIN-locked).
    Unreadable,
}

/// A remote sidecar that loads and whose text equals the remote note body.
pub(super) struct TrustedRemoteSidecar {
    pub remote_body: String,
    pub snapshot: Vec<u8>,
}

/// What looking for a trusted remote sidecar found.
pub(super) enum RemoteSidecarLookup {
    Trusted(TrustedRemoteSidecar),
    /// Not listed, the remote note does not parse, or the sidecar is not trustworthy.
    Unavailable,
    /// A read failed, or returned bytes other than the listed ones: the path is deferred rather
    /// than decided on missing or unlisted facts.
    Deferred(DeferralReason),
}

/// The history chosen by [`SyncEngine::resolve_sidecar_lineage`].
pub(super) enum SidecarLineage {
    /// Case 1: the remote history already says what the local body says.
    AdoptedRemote(Box<dyn NoteCrdt>),
    /// Case 2: the remote history with the local body applied on top as an edit.
    LocalBodyRebasedOntoRemote(Box<dyn NoteCrdt>),
    /// Case 3: the remote history alone. Its text is the remote body, so the caller must keep the
    /// local body some other way before anything renders this document over the note.
    UnknownAncestor { adopted_remote: Box<dyn NoteCrdt> },
}

impl SyncEngine {
    pub(super) fn load_local_sidecar(
        &self,
        sidecar_full: &Path,
        backend: &dyn CrdtBackend,
    ) -> CoreResult<LocalSidecar> {
        let bytes = match std::fs::read(sidecar_full) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(LocalSidecar::Missing)
            }
            Err(error) => return Err(error.into()),
        };
        Ok(match backend.load_document(&self.actor, &bytes) {
            Ok(document) => LocalSidecar::Loaded {
                document,
                file_hash: content_revision(&bytes),
            },
            Err(_) => LocalSidecar::Unreadable,
        })
    }

    /// Move an unreadable local sidecar into this device's sync trash before a rebuilt or adopted
    /// history replaces it: its bytes may be the only copy of history a recovery tool could still
    /// salvage (see `app::commands::crdt_sidecar`). The trash is local-only (never planned by
    /// sync) and expires after the book's deletion delay, so the copy does not outlive the
    /// retention window that note deletion and lock hygiene rely on. Skipped for a PIN-locked
    /// note: its unreadable sidecar is either a pre-lock plaintext Loro history (which locking
    /// must not leave behind) or a register of the ciphertext the note file already holds. Run
    /// inside the gated apply, immediately before the replacement is written.
    pub(super) fn keep_unreadable_sidecar_for_recovery(
        &self,
        sidecar_rel: &str,
        sidecar_full: &Path,
        note: &Note,
    ) -> CoreResult<()> {
        if note.is_pin_locked() || !sidecar_full.exists() {
            return Ok(());
        }
        let kept_at = move_to_sync_trash(&self.book_root, sidecar_full, sidecar_rel, Utc::now())?;
        tracing::warn!(
            sidecar = %crate::log_redaction::loggable(sidecar_rel),
            kept_at = %crate::log_redaction::loggable_file_name(&kept_at),
            "unreadable CRDT sidecar moved to the sync trash before being replaced"
        );
        Ok(())
    }

    /// Whether the sidecar pass must compare the local sidecar with the remote one. A sidecar
    /// unchanged since the last sync is the synced history itself; any other (missing, unreadable,
    /// rewritten since, or never synced) may be unrelated. Costs one remote read of the note and
    /// one of its sidecar per locally changed note.
    pub(super) fn local_sidecar_needs_lineage_check(
        note_rel: &str,
        sidecar_rel: &str,
        local: &LocalSidecar,
        state: &SyncState,
        remote_all: &BTreeMap<String, String>,
    ) -> bool {
        if !remote_all.contains_key(note_rel) || !remote_all.contains_key(sidecar_rel) {
            return false;
        }
        match local {
            LocalSidecar::Loaded { file_hash, .. } => state
                .get(sidecar_rel)
                .is_none_or(|synced| &synced.local_hash != file_hash),
            LocalSidecar::Missing | LocalSidecar::Unreadable => true,
        }
    }

    /// Read the remote note and its sidecar as listed, keeping the sidecar only if it is trusted
    /// (see [`Self::trusted_remote_sidecar`]). Both reads are bound to the listing, which
    /// [`Self::remote_is_known_ancestor`] decides from (see `listed_remote_read`).
    pub(super) fn lookup_trusted_remote_sidecar(
        &self,
        note_rel: &str,
        sidecar_rel: &str,
        backend: &dyn CrdtBackend,
        remote_all: &BTreeMap<String, String>,
    ) -> RemoteSidecarLookup {
        let remote_note_bytes = match self.get_as_listed(note_rel, remote_all) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return RemoteSidecarLookup::Unavailable,
            Err(reason) => return RemoteSidecarLookup::Deferred(reason),
        };
        let Some(remote_note) = parse_note_bytes(&remote_note_bytes) else {
            return RemoteSidecarLookup::Unavailable;
        };
        match self.trusted_remote_sidecar(sidecar_rel, remote_all, backend, &remote_note.body) {
            Ok(Some(snapshot)) => RemoteSidecarLookup::Trusted(TrustedRemoteSidecar {
                remote_body: remote_note.body,
                snapshot,
            }),
            Ok(None) => RemoteSidecarLookup::Unavailable,
            Err(reason) => RemoteSidecarLookup::Deferred(reason),
        }
    }

    /// True if the remote note is still the revision this device last synced.
    pub(super) fn remote_is_known_ancestor(
        note_rel: &str,
        state: &SyncState,
        remote_all: &BTreeMap<String, String>,
    ) -> bool {
        state
            .get(note_rel)
            .is_some_and(|synced| remote_all.get(note_rel) == Some(&synced.remote_revision))
    }

    /// Whether `local` can be merged with `remote_snapshot` through shared history.
    ///
    /// Only an op-less *remote* counts as shared (merging it changes nothing). An op-less local
    /// document against a remote with ops shares nothing, so it takes the lineage path: merging
    /// after folding the local body into it would duplicate the text the remote already holds.
    pub(super) fn local_sidecar_shares_history(
        local: &LocalSidecar,
        remote_snapshot: &[u8],
    ) -> CoreResult<bool> {
        match local {
            LocalSidecar::Loaded { document, .. } => document.shares_history_with(remote_snapshot),
            LocalSidecar::Missing | LocalSidecar::Unreadable => Ok(false),
        }
    }

    /// Cases 1-3 of the module docs, for a local sidecar that cannot be merged with `remote`.
    pub(super) fn resolve_sidecar_lineage(
        &self,
        local_body: &str,
        remote: &TrustedRemoteSidecar,
        remote_is_known_ancestor: bool,
        backend: &dyn CrdtBackend,
    ) -> CoreResult<SidecarLineage> {
        let mut adopted = backend.load_document_in_fresh_history(&self.actor, &remote.snapshot)?;
        if remote.remote_body == local_body {
            return Ok(SidecarLineage::AdoptedRemote(adopted));
        }
        if remote_is_known_ancestor {
            adopted.set_text(local_body);
            return Ok(SidecarLineage::LocalBodyRebasedOntoRemote(adopted));
        }
        Ok(SidecarLineage::UnknownAncestor {
            adopted_remote: adopted,
        })
    }

    /// The sidecar pass for a note whose remote holds a trusted sidecar: the document to write, or
    /// `None` to leave the local sidecar as it is.
    pub(super) fn reconcile_against_trusted_remote(
        &self,
        note_rel: &str,
        note: &Note,
        local: LocalSidecar,
        remote: &TrustedRemoteSidecar,
        remote_is_known_ancestor: bool,
        backend: &dyn CrdtBackend,
    ) -> CoreResult<Option<Box<dyn NoteCrdt>>> {
        let shares_history = Self::local_sidecar_shares_history(&local, &remote.snapshot)?;
        if let (LocalSidecar::Loaded { mut document, .. }, true) = (local, shares_history) {
            if document.text() == note.body {
                return Ok(None);
            }
            // A related but stale sidecar (an older backup restored) would re-insert text the
            // remote already holds; when the local body descends from the remote, catch up first
            // so only the real local edit is recorded.
            if remote_is_known_ancestor {
                document.merge(&remote.snapshot)?;
            }
            document.set_text(&note.body);
            return Ok(Some(document));
        }
        Ok(
            match self.resolve_sidecar_lineage(
                &note.body,
                remote,
                remote_is_known_ancestor,
                backend,
            )? {
                SidecarLineage::AdoptedRemote(document) => {
                    tracing::info!(note = %crate::log_redaction::loggable(note_rel), "adopted the remote CRDT sidecar history");
                    Some(document)
                }
                SidecarLineage::LocalBodyRebasedOntoRemote(document) => {
                    tracing::info!(
                        note = %crate::log_redaction::loggable(note_rel),
                        "rebased the local body onto the remote CRDT sidecar history"
                    );
                    Some(document)
                }
                // Left to the merge (which keeps the local body as a conflict copy) or a pull.
                SidecarLineage::UnknownAncestor { .. } => None,
            },
        )
    }

    /// The sidecar pass with no trusted remote sidecar: fold the body into the local sidecar, or
    /// (re)seed one from it. `None`: nothing to write.
    pub(super) fn reconcile_without_remote(
        &self,
        note_rel: &str,
        note: &Note,
        local: LocalSidecar,
        sidecar_was_synced_before: bool,
        backend: &dyn CrdtBackend,
        report: &mut SyncReport,
    ) -> Option<Box<dyn NoteCrdt>> {
        match local {
            LocalSidecar::Loaded { mut document, .. } => {
                if document.text() == note.body {
                    return None;
                }
                document.set_text(&note.body);
                Some(document)
            }
            // Markdown is the source of truth: rebuild from it. Also the migration path for a
            // Loro sidecar of a note since locked (it fails to load under LWW).
            LocalSidecar::Unreadable => {
                push_once(&mut report.rebuilt_sidecars, note_rel);
                Some(backend.new_document(&self.actor, &note.body))
            }
            LocalSidecar::Missing => {
                // Synced before: a lost history that peers still hold, so the reseed is reported.
                if sidecar_was_synced_before {
                    push_once(&mut report.rebuilt_sidecars, note_rel);
                }
                Some(backend.new_document(&self.actor, &note.body))
            }
        }
    }
}
