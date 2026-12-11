//! [`SyncEngine`]: one sync pass that reconciles a book's markdown with its CRDT sidecars and
//! exchanges both with a [`SyncProvider`].
//!
//! A pass is four steps:
//! 1. **Reconcile** — fold every note's markdown body (the local source of truth) into its CRDT
//!    sidecar, so an edit made in the editor *or* by an external tool is captured before diffing.
//! 2. **Fingerprint** — hash local files and list the remote, then run the pure
//!    [`plan`](super::plan::plan) to classify each path.
//! 3. **Apply** — push / pull / merge / conflict / delete per the plan. Note bodies merge through
//!    their sidecars (convergent); non-mergeable files get deterministic `.conflict-*` copies.
//!    Every remote write expects what step 1 listed ([`remote_writes`]).
//! 4. **Persist** — write back the per-file [`SyncState`] so the next pass skips everything quiet,
//!    which is what stops write loops.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;

use crate::config::{SyncConfig, SyncMassDeletionGuardConfig};
use crate::crdt::{select_crdt_backend, ActorId, CrdtBackend, LwwBackend};
use crate::error::CoreResult;
use crate::model::Note;
use crate::sync::cloud_index::{is_cloud_index_path, UnreadableIndexFragment};
use crate::sync::deletion_guard::{
    guard_planned_deletions, DeletionOverride, MassDeletionDestination, SyncableFileCounts,
};
use crate::sync::paths::contained_join;
use crate::sync::plan::{plan, SyncAction};
use crate::sync::provider::{RemoteFingerprint, RemoteListingRequest, SyncProvider};
use crate::sync::state::SyncState;
use crate::sync::walk::SkippedSyncPath;
use crate::sync::{is_embedding_sidecar, is_local_only, is_note_md, is_sidecar};
use deferral::{DeferralReason, DeferredSyncPath};
use embedding_scope::{count_excluding_embedding_records, split_embedding_record_actions};
use file_primitives::{is_under_skipped_path, LocalFingerprints};
use local_apply_gate::{LocalApplyGate, LocalApplyOutcome, NoLocalApplyGate};
use remote_writes::{ListedRemoteVersion, RemoteWriteOutcome};

/// What one sync pass did. The vectors name the affected paths (for the UI's activity log and for
/// tests); [`is_noop`](SyncReport::is_noop) is the loop-prevention assertion — a second pass with
/// no real change must be a no-op.
#[derive(Debug, Default, Clone, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SyncReport {
    pub pushed: Vec<String>,
    pub pulled: Vec<String>,
    pub merged: Vec<String>,
    pub conflicted: Vec<String>,
    pub deleted_local: Vec<String>,
    pub deleted_remote: Vec<String>,
    pub skipped: usize,
    /// Notes whose markdown failed to parse during sidecar reconciliation — their sidecar was
    /// left as-is (or absent) rather than failing the whole pass. The file itself still
    /// participates in the plan as opaque bytes (see [`local_fingerprints`]), so it is never
    /// mistaken for deleted.
    pub skipped_unparseable: Vec<String>,
    /// Notes whose sidecar was corrupt, or missing after a previous sync, and got rebuilt fresh
    /// from the markdown body (source of truth).
    pub rebuilt_sidecars: Vec<String>,
    /// Remote paths that would resolve outside the book root (`..`, absolute, empty segments):
    /// never pulled, deleted or otherwise acted on.
    pub refused_remote_paths: Vec<String>,
    /// Paths left for the next pass (see [`deferral`]): neither written nor marked synced.
    pub deferred: Vec<DeferredSyncPath>,
    /// Deferred paths whose deferral streak reached
    /// [`SyncConfig::persistently_deferred_after_consecutive_passes`]: the next pass is not
    /// settling them, so the UI should say so.
    pub persistently_deferred: Vec<String>,
    /// Cloud-index fragments the listing could not use. Harmless to correctness (their files were
    /// downloaded and hashed instead), but a fragment that stays unreadable costs bandwidth.
    pub unreadable_index_fragments: Vec<UnreadableIndexFragment>,
    /// Paths left out of the pass entirely (symlinks either side did not follow), with why.
    pub skipped_paths: Vec<SkippedSyncPath>,
}

impl SyncReport {
    /// True if the pass changed nothing on either side and left nothing for the next pass (every
    /// path was skipped).
    pub fn is_noop(&self) -> bool {
        self.deferred.is_empty()
            && self.pushed.is_empty()
            && self.pulled.is_empty()
            && self.merged.is_empty()
            && self.conflicted.is_empty()
            && self.deleted_local.is_empty()
            && self.deleted_remote.is_empty()
    }
}

/// Drives a single book's sync against one provider. Constructed per pass; owns its provider and
/// CRDT backend so the call site need only hand it the book root and config.
pub struct SyncEngine {
    book_root: PathBuf,
    provider: Box<dyn SyncProvider>,
    backend: Box<dyn CrdtBackend>,
    actor: ActorId,
    conflict_marker: String,
    sync_crdt_sidecars: bool,
    sync_embedding_sidecars: bool,
    mass_deletion_guard: SyncMassDeletionGuardConfig,
    /// How this pass treats deletions the mass-deletion guards would refuse (see
    /// [`deletion_guard`](crate::sync::deletion_guard)).
    deletion_override: DeletionOverride,
    persistently_deferred_after_consecutive_passes: u32,
    folder_racy_mtime_window: std::time::Duration,
    /// Book id stamped into the published cloud-index fragment and into mass-deletion refusals
    /// (empty unless set by [`Self::new_human_readable_remote`] or [`Self::with_book_id`]).
    book_id: String,
    /// Who owns this device's fragment; falls back to the actor id when no author is configured.
    author: String,
    /// Pass-scoped cache for [`Self::embedding_preference_book`] — see that method for why the
    /// handle is shared across the pass instead of reopened per conflicting sidecar.
    embedding_preference_book_cache: OnceLock<crate::storage::Book>,
    /// The critical section local writes run in (see [`local_apply_gate`]).
    local_apply_gate: Arc<dyn LocalApplyGate>,
    /// This pass's view of the remote, which every put and delete expects (see [`remote_writes`]).
    listed_remote_versions: Mutex<BTreeMap<String, ListedRemoteVersion>>,
    /// Listings this pass found contradicted by the bytes read, recorded into
    /// [`SyncState::distrusted_listings`] when the pass saves its state.
    contradicted_listings: Mutex<BTreeMap<String, RemoteFingerprint>>,
}

impl SyncEngine {
    /// Build an engine for `book_root` syncing through `provider`, selecting the CRDT backend and
    /// conflict-copy marker from `cfg` and attributing local edits to `actor`.
    pub fn new(
        book_root: impl Into<PathBuf>,
        provider: Box<dyn SyncProvider>,
        actor: ActorId,
        cfg: &SyncConfig,
    ) -> SyncEngine {
        let author = actor.as_str().to_string();
        SyncEngine {
            book_root: book_root.into(),
            provider,
            backend: select_crdt_backend(cfg),
            actor,
            conflict_marker: cfg.conflict_marker.clone(),
            sync_crdt_sidecars: true,
            sync_embedding_sidecars: true,
            mass_deletion_guard: cfg.mass_deletion_guard.clone(),
            deletion_override: DeletionOverride::None,
            persistently_deferred_after_consecutive_passes: cfg
                .persistently_deferred_after_consecutive_passes,
            folder_racy_mtime_window: std::time::Duration::from_millis(
                cfg.folder_listing_racy_mtime_window_milliseconds,
            ),
            book_id: String::new(),
            author,
            embedding_preference_book_cache: OnceLock::new(),
            local_apply_gate: Arc::new(NoLocalApplyGate),
            listed_remote_versions: Mutex::new(BTreeMap::new()),
            contradicted_listings: Mutex::new(BTreeMap::new()),
        }
    }

    /// Build an engine for remotes intended to stay human-readable (everyday cloud sync). CRDT
    /// sidecars remain a local implementation detail; markdown and other user-authored files sync,
    /// and so do embedding records when the book shares them
    /// ([`SyncConfig::share_embeddings_via_cloud`]), so a device that does not generate vectors
    /// still gets them. `book_id` and `author` are stamped into the cloud-index fragment this
    /// device publishes; an empty `author` falls back to the device actor.
    pub fn new_human_readable_remote(
        book_root: impl Into<PathBuf>,
        provider: Box<dyn SyncProvider>,
        actor: ActorId,
        cfg: &SyncConfig,
        book_id: impl Into<String>,
        author: impl Into<String>,
    ) -> SyncEngine {
        let mut engine = SyncEngine::new(book_root, provider, actor, cfg);
        engine.sync_crdt_sidecars = false;
        engine.sync_embedding_sidecars = cfg.share_embeddings_via_cloud;
        engine.book_id = book_id.into();
        let author = author.into();
        if !author.trim().is_empty() {
            engine.author = author;
        }
        engine
    }

    /// Stamp `book_id` into this pass's mass-deletion refusals (the human-readable constructor
    /// already takes one), so a confirmation cannot be replayed against another book.
    pub fn with_book_id(mut self, book_id: impl Into<String>) -> Self {
        self.book_id = book_id.into();
        self
    }

    /// Apply `deletion_override` to deletions the mass-deletion guards would refuse this pass.
    pub fn with_deletion_override(mut self, deletion_override: DeletionOverride) -> Self {
        self.deletion_override = deletion_override;
        self
    }

    /// Run one sync pass and report what changed.
    pub fn sync(&self) -> CoreResult<SyncReport> {
        let crate::sync::state::RootBoundSyncState {
            mut state,
            set_aside_remote_root,
        } = SyncState::load_for_remote_root(
            &self.book_root,
            self.provider.name(),
            &self.provider.resolved_remote_root(),
        )?;
        let mut report = SyncReport::default();
        // What this device would have published *before* doing anything, so `publish_index` can tell
        // an entry set that really changed from a quiet pass that would only restamp `updated_at`.
        let published_entries_before_pass = self.index_entry_identities(&state);

        // 1. List the remote first: reconcile adopts a remote sidecar in place of a lost local one.
        //    Every later put and delete expects what this listing saw.
        let listing = self.provider.list(&RemoteListingRequest {
            book_id: &self.book_id,
            synced_state: &state,
            folder_racy_mtime_window: self.folder_racy_mtime_window,
            include_embedding_sidecars: self.sync_embedding_sidecars,
        })?;
        let remote_skipped_paths = listing.skipped_paths;
        self.note_unreadable_index_fragments(
            listing.unreadable_index_fragments,
            &mut state,
            &mut report,
        );
        let mut remote_all = BTreeMap::new();
        let mut listed_versions = BTreeMap::new();
        for entry in listing.entries {
            // Out of scope this pass: not even remembered, so turning sharing off leaves the
            // remote records alone and nothing about them in this device's state.
            if !self.sync_embedding_sidecars && is_embedding_sidecar(&entry.path) {
                continue;
            }
            if contained_join(&self.book_root, &entry.path).is_none() {
                report.refused_remote_paths.push(entry.path);
                continue;
            }
            remote_all.insert(entry.path.clone(), entry.revision.clone());
            self.learn_confirmed_remote_fingerprint(&entry, &mut state)?;
            listed_versions.insert(
                entry.path,
                ListedRemoteVersion {
                    revision: entry.revision,
                    remote_fingerprint: entry.remote_fingerprint,
                },
            );
        }
        // A contradicted listing stays distrusted only while the remote still reports it.
        state.distrusted_listings.retain(|path, fingerprint| {
            listed_versions
                .get(path)
                .is_some_and(|listed| &listed.remote_fingerprint == fingerprint)
        });
        self.remember_listing(listed_versions);
        self.refuse_populated_folder_change(set_aside_remote_root.as_deref(), &remote_all)?;

        // 2. Markdown → sidecar, so local/external edits are in the CRDT before we diff.
        self.reconcile_sidecars(&state, &remote_all, &mut report)?;

        // 3. Fingerprint the local side. Sidecars and device-local dirs are excluded from the
        //    planned set — sidecars ride along with their note, never planned independently.
        //    A symlink either walk did not follow (a book link leaving the book or dangling, a
        //    remote link into the book or dangling) drops its paths from both sides: nothing is
        //    pulled or pushed through it, and the files it hides are not mistaken for deletions.
        let LocalFingerprints {
            fingerprints: mut local,
            mut skipped_paths,
        } = self.local_fingerprints()?;
        skipped_paths.extend(remote_skipped_paths);
        local.retain(|p, _| !is_under_skipped_path(p, &skipped_paths));
        let remote_primary: BTreeMap<String, String> = remote_all
            .iter()
            .filter(|(p, _)| {
                self.is_syncable_primary_path(p) && !is_under_skipped_path(p, &skipped_paths)
            })
            .map(|(p, r)| (p.clone(), r.clone()))
            .collect();
        report.skipped_paths = skipped_paths;

        // 4. Apply the plan — unless it would delete files on one side to match an empty other
        //    side, or would delete most of a side: far more likely an unmounted, signed-out or
        //    wrong folder (remote or local) than a real mass delete. Refused before any planned
        //    action is applied (step 2's derived sidecar writes have already happened), unless
        //    this pass carries the user's answer to this exact deletion set (see `deletion_guard`).
        //    Embedding records are regenerable, so the guard neither sees nor counts them, and they
        //    are applied after every note action (see `embedding_scope`).
        let (primary_actions, embedding_record_actions) =
            split_embedding_record_actions(plan(&local, &remote_primary, &state, is_note_md));
        let actions = guard_planned_deletions(
            primary_actions,
            &SyncableFileCounts {
                local: count_excluding_embedding_records(&local),
                remote: count_excluding_embedding_records(&remote_primary),
            },
            &MassDeletionDestination {
                book_id: &self.book_id,
                provider: self.provider.name(),
                resolved_remote_root: &self.provider.resolved_remote_root(),
            },
            &self.mass_deletion_guard,
            &self.deletion_override,
        )?;
        let paths_recorded_before_apply: std::collections::HashSet<String> =
            state.files.keys().cloned().collect();
        for action in actions {
            // Deferred by step 2's reconcile: leave it entirely to the next pass.
            if report.deferred.iter().any(|d| d.path == action.path()) {
                continue;
            }
            self.apply(action, &local, &remote_all, &mut state, &mut report)?;
        }
        self.apply_embedding_record_actions(
            embedding_record_actions,
            &local,
            &remote_all,
            &mut state,
            &mut report,
        )?;

        // 5. Forget state for primary files now absent on both sides (deleted everywhere); sidecar
        //    state is pruned alongside its note in the delete handlers. A path first recorded in
        //    this pass (a conflict copy it published) was absent from step 1's views but exists:
        //    forgetting it would make any later local change to the copy a spurious conflict.
        let stale: Vec<String> = state
            .files
            .keys()
            .filter(|p| {
                paths_recorded_before_apply.contains(*p)
                    && !is_sidecar(p)
                    && !local.contains_key(*p)
                    && !remote_all.contains_key(*p)
            })
            .cloned()
            .collect();
        for path in stale {
            state.forget(&path);
        }
        state.distrusted_listings.extend(std::mem::take(
            &mut *self
                .contradicted_listings
                .lock()
                .expect("contradiction lock"),
        ));
        report.persistently_deferred = state.record_pass_deferrals(
            report
                .deferred
                .iter()
                .map(|deferred| deferred.path.as_str()),
            self.persistently_deferred_after_consecutive_passes,
        );
        self.save_state_and_publish_index(&mut state, &report, &published_entries_before_pass)?;
        Ok(report)
    }

    fn apply(
        &self,
        action: SyncAction,
        local: &BTreeMap<String, String>,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        match action {
            SyncAction::Push(path) => {
                // Sidecar first, so a remote note is never newer than its sidecar (see
                // `note_merge::trusted_remote_sidecar`).
                if self.push_sidecar_of(&path, state)?
                    == RemoteWriteOutcome::RemoteChangedSinceListing
                    || self.push_file(&path, state)?
                        == RemoteWriteOutcome::RemoteChangedSinceListing
                {
                    report.defer(&path, DeferralReason::RemoteChangedSinceListing);
                    return Ok(());
                }
                report.pushed.push(path);
            }
            SyncAction::Pull(path) => {
                self.pull_unless_edited_during_pass(
                    &path,
                    local.get(&path),
                    remote_all,
                    state,
                    report,
                )?;
            }
            // The planner sends notes to Merge and other files to Conflict; one router handles both.
            SyncAction::Merge(path) | SyncAction::Conflict(path) => {
                self.resolve_changed_on_both_sides(&path, remote_all, state, report)?;
            }
            SyncAction::DeleteLocal(path) => {
                self.trash_local_unless_edited_during_pass(
                    &path,
                    local.get(&path),
                    remote_all,
                    state,
                    report,
                )?;
            }
            SyncAction::DeleteRemote(path) => {
                // Recreated locally since the fingerprint: deleting it remotely would act on
                // stale facts. A check only; nothing local changes until the remote delete lands.
                if self.apply_local_if_unchanged(&path, None, &mut || Ok(()))?
                    == LocalApplyOutcome::ChangedDuringPass
                {
                    report.defer(&path, DeferralReason::LocalEditDuringPass);
                    return Ok(());
                }
                // Edited remotely since the listing: the next pass pulls that edit instead.
                if self.delete_remote_as_listed(&path)?
                    == RemoteWriteOutcome::RemoteChangedSinceListing
                {
                    report.defer(&path, DeferralReason::RemoteChangedSinceListing);
                    return Ok(());
                }
                // Recreated in the meantime: its sidecar stays, and the next pass pushes it.
                self.unlink_local_sidecar_if_note_absent(&path)?;
                self.forget_sidecar(&path, state, true)?;
                state.forget(&path);
                report.deleted_remote.push(path);
            }
            SyncAction::Skip(path) => {
                // Record state for an already-matching file. The listed fingerprint is not bound to
                // the hashed revision here (the file may have changed between listing and pricing
                // download), so only a fingerprint already recorded for this revision, possibly
                // confirmed by `learn_confirmed_remote_fingerprint` this pass, is kept; otherwise
                // the next pass learns it.
                if let (Some(lh), Some(listed)) = (local.get(&path), self.listed_version(&path)) {
                    let confirmed_fingerprint = state
                        .get(&path)
                        .filter(|synced| synced.remote_revision == listed.revision)
                        .and_then(|synced| synced.remote_fingerprint.clone());
                    state.mark_synced(&path, lh.clone(), listed.revision, confirmed_fingerprint);
                }
                report.skipped += 1;
            }
        }
        Ok(())
    }

    fn is_syncable_primary_path(&self, path: &str) -> bool {
        if is_local_only(path) || is_sidecar(path) || is_cloud_index_path(path) {
            return false;
        }
        self.sync_embedding_sidecars || !is_embedding_sidecar(path)
    }

    /// The always-available LWW backend, used in place of the book's configured backend for
    /// PIN-locked notes (see [`Self::doc_backend_for`]). A `const` unit value so it can be handed
    /// out as a `'static` reference without allocating.
    const LOCKED_NOTE_BACKEND: LwwBackend = LwwBackend;

    /// The CRDT backend to use for `note`'s sidecar. PIN-locked notes always use the whole-body LWW
    /// register regardless of the book's configured backend: fine-grained merge (Loro) over
    /// ciphertext is meaningless (any concurrent byte-level merge just produces undecryptable
    /// garbage), and LWW is compiled into every build so a locked note's sidecar never depends on
    /// an optional feature. If the note file itself conflicts, [`Self::merge_note`] resolves it as
    /// a whole-file conflict instead of merging only the body, because the ciphertext body and
    /// nonce-bearing frontmatter must stay paired.
    fn doc_backend_for(&self, note: &Note) -> &dyn CrdtBackend {
        if note.is_pin_locked() {
            &Self::LOCKED_NOTE_BACKEND
        } else {
            self.backend.as_ref()
        }
    }
}

/// Record `path` in a report list unless already there: a note is reconciled in step 2 and again
/// right before a merge, and must not be reported twice.
fn push_once(paths: &mut Vec<String>, path: &str) {
    if !paths.iter().any(|existing| existing == path) {
        paths.push(path.to_string());
    }
}

// Visible to the rest of `sync`: managed cloud sync keeps locked-note conflict copies the same way.
pub(super) mod conflict_copy;
pub mod deferral;
mod embedding_conflict;
mod embedding_scope;
mod file_primitives;
mod fingerprint_learning;
mod index_publish;
mod listed_remote_read;
pub mod local_apply_gate;
mod local_change_guard;
mod note_merge;
mod remote_root_change_guard;
mod remote_writes;
mod sidecar_lineage;
mod sidecar_reconcile;
mod whole_file_conflict;

#[cfg(test)]
mod tests;
