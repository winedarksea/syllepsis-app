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
//! 4. **Persist** — write back the per-file [`SyncState`] so the next pass skips everything quiet,
//!    which is what stops write loops.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use serde::Serialize;

use crate::config::{SyncConfig, SyncLocalDeletionGuardConfig};
use crate::crdt::{select_crdt_backend, ActorId, CrdtBackend, LwwBackend};
use crate::error::CoreResult;
use crate::markdown::frontmatter;
use crate::model::Note;
use crate::sync::cloud_index::is_cloud_index_path;
use crate::sync::local_folder::content_revision;
use crate::sync::paths::contained_join;
use crate::sync::plan::{
    plan, refuse_local_deletions_against_empty_remote, refuse_mass_local_deletions, SyncAction,
};
use crate::sync::provider::SyncProvider;
use crate::sync::state::SyncState;
use crate::sync::{is_embedding_sidecar, is_local_only, is_note_md, is_sidecar, sidecar_rel_path};

/// What one sync pass did. The vectors name the affected paths (for the UI's activity log and for
/// tests); [`is_noop`](SyncReport::is_noop) is the loop-prevention assertion — a second pass with
/// no real change must be a no-op.
#[derive(Debug, Default, Clone, Serialize)]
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
}

impl SyncReport {
    /// True if the pass changed nothing on either side (every path was skipped).
    pub fn is_noop(&self) -> bool {
        self.pushed.is_empty()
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
    local_deletion_guard: SyncLocalDeletionGuardConfig,
    /// Book id stamped into the published cloud-index fragment (empty for the local-folder engine,
    /// whose `publish_index` is a no-op).
    book_id: String,
    /// Who owns this device's fragment; falls back to the actor id when no author is configured.
    author: String,
    /// Pass-scoped cache for [`Self::embedding_preference_book`] — see that method for why the
    /// handle is shared across the pass instead of reopened per conflicting sidecar.
    embedding_preference_book_cache: OnceLock<crate::storage::Book>,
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
            local_deletion_guard: cfg.local_deletion_guard.clone(),
            book_id: String::new(),
            author,
            embedding_preference_book_cache: OnceLock::new(),
        }
    }

    /// Build an engine for remotes intended to stay human-readable. Local CRDT and embedding
    /// sidecars remain local implementation details; markdown and other user-authored files sync.
    /// `book_id` and `author` are stamped into the cloud-index fragment this device publishes; an
    /// empty `author` falls back to the device actor.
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
        engine.sync_embedding_sidecars = false;
        engine.book_id = book_id.into();
        let author = author.into();
        if !author.trim().is_empty() {
            engine.author = author;
        }
        engine
    }

    /// Run one sync pass and report what changed.
    pub fn sync(&self) -> CoreResult<SyncReport> {
        let mut state = SyncState::load(&self.book_root, self.provider.name())?;
        let mut report = SyncReport::default();
        // What this device would have published *before* doing anything, so `publish_index` can tell
        // an entry set that really changed from a quiet pass that would only restamp `updated_at`.
        let published_entries_before_pass =
            self.index_entry_identities(&state, &SyncReport::default());

        // 1. List the remote first: reconcile adopts a remote sidecar in place of a lost local one.
        let mut remote_all = BTreeMap::new();
        for entry in self.provider.list()? {
            if contained_join(&self.book_root, &entry.path).is_none() {
                report.refused_remote_paths.push(entry.path);
                continue;
            }
            remote_all.insert(entry.path, entry.revision);
        }

        // 2. Markdown → sidecar, so local/external edits are in the CRDT before we diff.
        self.reconcile_sidecars(&state, &remote_all, &mut report)?;

        // 3. Fingerprint the local side. Sidecars and device-local dirs are excluded from the
        //    planned set — sidecars ride along with their note, never planned independently.
        let local = self.local_fingerprints()?;
        let remote_primary: BTreeMap<String, String> = remote_all
            .iter()
            .filter(|(p, _)| self.is_syncable_primary_path(p))
            .map(|(p, r)| (p.clone(), r.clone()))
            .collect();

        // 4. Apply the plan — unless it would delete local files to match a remote that lists
        //    nothing at all, or would delete most of the book: both are far more likely an
        //    unmounted, signed-out or wrong remote folder than a real mass delete (see
        //    `refuse_local_deletions_against_empty_remote` and `refuse_mass_local_deletions`).
        let actions = plan(&local, &remote_primary, &state, is_note_md);
        refuse_local_deletions_against_empty_remote(&actions, &remote_primary)?;
        refuse_mass_local_deletions(&actions, local.len(), &self.local_deletion_guard)?;
        for action in actions {
            self.apply(
                action,
                &local,
                &remote_primary,
                &remote_all,
                &mut state,
                &mut report,
            )?;
        }

        // 5. Forget state for primary files now absent on both sides (deleted everywhere); sidecar
        //    state is pruned alongside its note in the delete handlers.
        let stale: Vec<String> = state
            .files
            .keys()
            .filter(|p| !is_sidecar(p) && !local.contains_key(*p) && !remote_all.contains_key(*p))
            .cloned()
            .collect();
        for path in stale {
            state.forget(&path);
        }
        state.save(&self.book_root)?;

        self.publish_index(&state, &report, &published_entries_before_pass)?;
        Ok(report)
    }

    fn apply(
        &self,
        action: SyncAction,
        local: &BTreeMap<String, String>,
        remote_primary: &BTreeMap<String, String>,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        match action {
            SyncAction::Push(path) => {
                // Sidecar first, so a remote note is never newer than its sidecar (see
                // `note_merge::trusted_remote_sidecar`).
                self.push_sidecar_of(&path, state)?;
                self.push_file(&path, state)?;
                report.pushed.push(path);
            }
            SyncAction::Pull(path) => {
                self.pull_unless_edited_during_pass(
                    &path,
                    local.get(&path),
                    remote_primary,
                    remote_all,
                    state,
                    report,
                )?;
            }
            SyncAction::Merge(path) => {
                if self.merge_note(&path, remote_all, state, report)? {
                    report.merged.push(path);
                } else {
                    report.conflicted.push(path);
                }
            }
            SyncAction::Conflict(path) => {
                if is_embedding_sidecar(&path) {
                    self.resolve_embedding_conflict(&path, state)?;
                } else {
                    self.resolve_conflict(&path, state)?;
                }
                report.conflicted.push(path);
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
                self.provider.delete(&path)?;
                self.drop_sidecar(&path, state, true)?;
                state.forget(&path);
                report.deleted_remote.push(path);
            }
            SyncAction::Skip(path) => {
                // Record state for an as-yet-untracked but already-matching file so future passes
                // recognize it as quiet.
                if let (Some(lh), Some(rr)) = (local.get(&path), remote_primary.get(&path)) {
                    state.mark_synced(&path, lh.clone(), rr.clone());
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

    /// Step 2: ensure every local note has a sidecar whose CRDT text equals its markdown body.
    /// A note that fails to parse (bad frontmatter) or a sidecar that fails to load (corrupt
    /// `.crdt` file) must never fail the whole sync pass — the file stays exactly as it is on
    /// disk (see [`local_fingerprints`]'s invariant) and the issue is reported instead.
    fn reconcile_sidecars(
        &self,
        state: &SyncState,
        remote_all: &BTreeMap<String, String>,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        for rel in self.walk_files()? {
            if is_note_md(&rel) {
                self.reconcile_note_sidecar(&rel, state, remote_all, report)?;
            }
        }
        Ok(())
    }

    /// Fold one note's current markdown body into its sidecar (creating or rebuilding it as
    /// needed). Also used mid-pass when an editor save lands after step 2, so the merge that
    /// follows starts from the body actually on disk.
    fn reconcile_note_sidecar(
        &self,
        rel: &str,
        state: &SyncState,
        remote_all: &BTreeMap<String, String>,
        report: &mut SyncReport,
    ) -> CoreResult<()> {
        let markdown = std::fs::read_to_string(self.full_contained(rel)?)?;
        let note = match frontmatter::parse_note(&markdown) {
            Ok(note) => note,
            Err(_) => {
                push_once(&mut report.skipped_unparseable, rel);
                return Ok(());
            }
        };
        let Some(sidecar_rel) = sidecar_rel_path(rel) else {
            return Ok(());
        };
        let sidecar_full = self.full_contained(&sidecar_rel)?;
        let backend = self.doc_backend_for(&note);
        if sidecar_full.exists() {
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
                self.write_sidecar(&sidecar_full, doc.as_ref())?;
            }
        } else {
            let doc = if state.files.contains_key(&sidecar_rel) {
                self.recover_lost_sidecar(rel, &sidecar_rel, &note, backend, remote_all, report)
            } else {
                Some(backend.new_document(&self.actor, &note.body))
            };
            if let Some(doc) = doc {
                self.write_sidecar(&sidecar_full, doc.as_ref())?;
            }
        }
        Ok(())
    }

    fn resolve_embedding_conflict(&self, path: &str, state: &mut SyncState) -> CoreResult<()> {
        let local_bytes = std::fs::read(self.full(path))?;
        let remote_bytes = self.provider.get(path)?;
        let book = self.embedding_preference_book()?;
        let local_rank = crate::embeddings::sidecar_preference_rank(book, &local_bytes);
        let remote_rank = crate::embeddings::sidecar_preference_rank(book, &remote_bytes);
        let winner = if local_rank >= remote_rank {
            local_bytes
        } else {
            remote_bytes
        };
        self.write_local(path, &winner)?;
        let revision = self.provider.put(path, &winner)?;
        state.mark_synced(path, content_revision(&winner), revision);
        Ok(())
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

/// Record `path` in a report list unless already there: a note is reconciled in step 2 and again
/// right before a merge, and must not be reported twice.
fn push_once(paths: &mut Vec<String>, path: &str) {
    if !paths.iter().any(|existing| existing == path) {
        paths.push(path.to_string());
    }
}

// Visible to the rest of `sync`: managed cloud sync keeps locked-note conflict copies the same way.
pub(super) mod conflict_copy;
mod file_primitives;
mod index_publish;
mod local_change_guard;
mod lost_sidecar_recovery;
mod note_merge;

#[cfg(test)]
mod tests;
