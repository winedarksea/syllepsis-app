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
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::Serialize;

use chrono::Utc;

use crate::config::{SyncConfig, SyncLocalDeletionGuardConfig};
use crate::crdt::{select_crdt_backend, ActorId, CrdtBackend, LwwBackend, NoteCrdt};
use crate::error::{CoreError, CoreResult};
use crate::markdown::frontmatter;
use crate::model::Note;
use crate::storage::atomic::write_atomic;
use crate::sync::cloud_index::{is_cloud_index_path, IndexEntry};
use crate::sync::local_folder::content_revision;
use crate::sync::paths::contained_join;
use crate::sync::plan::{
    plan, refuse_local_deletions_against_empty_remote, refuse_mass_local_deletions, SyncAction,
};
use crate::sync::provider::SyncProvider;
use crate::sync::state::SyncState;
use crate::sync::walk::walk_files_without_cycles;
use crate::sync::{
    is_containable_segment, is_embedding_sidecar, is_local_only, is_note_md, is_sidecar,
    sidecar_rel_path,
};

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
    /// Sidecars that were corrupt and got rebuilt fresh from the markdown body (source of truth).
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

/// The timestamp-free identity of one published cloud-index entry: the parts that actually say
/// *what* is published. [`IndexEntry::updated_at`] is deliberately excluded — it is restamped on
/// every pass by construction, so comparing whole entries could never distinguish "the entry set
/// changed" from "only the clock moved" (see [`SyncEngine::publish_index`]).
#[derive(Debug, Clone, PartialEq, Eq)]
struct PublishedEntryIdentity {
    remote_revision: String,
    deleted: bool,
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

        // 1. Markdown → sidecar, so local/external edits are in the CRDT before we diff.
        self.reconcile_sidecars(&mut report)?;

        // 2. Fingerprint both sides. Sidecars and device-local dirs are excluded from the planned
        //    set — sidecars ride along with their note, never planned independently.
        let local = self.local_fingerprints()?;
        let mut remote_all = BTreeMap::new();
        for entry in self.provider.list()? {
            if contained_join(&self.book_root, &entry.path).is_none() {
                report.refused_remote_paths.push(entry.path);
                continue;
            }
            remote_all.insert(entry.path, entry.revision);
        }
        let remote_primary: BTreeMap<String, String> = remote_all
            .iter()
            .filter(|(p, _)| self.is_syncable_primary_path(p))
            .map(|(p, r)| (p.clone(), r.clone()))
            .collect();

        // 3. Apply the plan — unless it would delete local files to match a remote that lists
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

        // 4. Forget state for primary files now absent on both sides (deleted everywhere); sidecar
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

    /// Publish this device's cloud-index fragment from the just-persisted [`SyncState`]: one entry
    /// per live syncable primary file (its remote revision) plus a tombstone for each path deleted
    /// remotely this pass. Written once per pass (not per put) so the fragment is uploaded at most
    /// once. A no-op for providers without a cheap index (the default `publish_index`).
    ///
    /// Uploads nothing when the pass changed nothing *and* would publish the same entry set it
    /// started with: otherwise every idle auto-sync tick would write a fresh fragment whose only
    /// difference is `updated_at`, i.e. remote traffic (and, on a real cloud, a new revision of the
    /// fragment) for a book nobody touched. Skipping is safe because the fragment already on the
    /// remote carries exactly these entries — it was published by whichever earlier pass last
    /// changed them — and because the index is only an accelerator: if it were somehow missing or
    /// stale, readers fall back to download-and-hash, which is always correct (see
    /// [`cloud_index`](super::cloud_index)).
    fn publish_index(
        &self,
        state: &SyncState,
        report: &SyncReport,
        published_entries_before_pass: &BTreeMap<String, PublishedEntryIdentity>,
    ) -> CoreResult<()> {
        let identities = self.index_entry_identities(state, report);
        if report.is_noop() && identities == *published_entries_before_pass {
            return Ok(());
        }
        let now = Utc::now();
        let entries: BTreeMap<String, IndexEntry> = identities
            .into_iter()
            .map(|(path, identity)| {
                (
                    path,
                    IndexEntry {
                        revision: identity.remote_revision,
                        updated_at: now,
                        deleted: identity.deleted,
                    },
                )
            })
            .collect();
        self.provider
            .publish_index(self.actor.as_str(), &self.author, &self.book_id, &entries)
    }

    /// The timestamp-free entry set this device would publish for `state` and `report`: one entry per
    /// live syncable primary file, overridden by a tombstone for each path deleted remotely this pass
    /// (a tombstone always wins over a leftover live entry for the same path).
    fn index_entry_identities(
        &self,
        state: &SyncState,
        report: &SyncReport,
    ) -> BTreeMap<String, PublishedEntryIdentity> {
        let mut identities: BTreeMap<String, PublishedEntryIdentity> = BTreeMap::new();
        for (path, synced) in &state.files {
            if !self.is_syncable_primary_path(path) {
                continue;
            }
            identities.insert(
                path.clone(),
                PublishedEntryIdentity {
                    remote_revision: synced.remote_revision.clone(),
                    deleted: false,
                },
            );
        }
        for path in &report.deleted_remote {
            identities.insert(
                path.clone(),
                PublishedEntryIdentity {
                    remote_revision: String::new(),
                    deleted: true,
                },
            );
        }
        identities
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
                self.trash_local_unless_edited_during_pass(&path, local.get(&path), state, report)?;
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

    /// Step 1: ensure every local note has a sidecar whose CRDT text equals its markdown body.
    /// A note that fails to parse (bad frontmatter) or a sidecar that fails to load (corrupt
    /// `.crdt` file) must never fail the whole sync pass — the file stays exactly as it is on
    /// disk (see [`local_fingerprints`]'s invariant) and the issue is reported instead.
    fn reconcile_sidecars(&self, report: &mut SyncReport) -> CoreResult<()> {
        for rel in self.walk_files()? {
            if is_note_md(&rel) {
                self.reconcile_note_sidecar(&rel, report)?;
            }
        }
        Ok(())
    }

    /// Fold one note's current markdown body into its sidecar (creating or rebuilding it as
    /// needed). Also used mid-pass when an editor save lands after step 1, so the merge that
    /// follows starts from the body actually on disk.
    fn reconcile_note_sidecar(&self, rel: &str, report: &mut SyncReport) -> CoreResult<()> {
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
            let doc = backend.new_document(&self.actor, &note.body);
            self.write_sidecar(&sidecar_full, doc.as_ref())?;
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

    // --- file/sidecar primitives ---------------------------------------------------------------

    fn push_file(&self, rel: &str, state: &mut SyncState) -> CoreResult<()> {
        let bytes = std::fs::read(self.full_contained(rel)?)?;
        let rev = self.provider.put(rel, &bytes)?;
        state.mark_synced(rel, content_revision(&bytes), rev);
        Ok(())
    }

    fn push_sidecar_of(&self, note_path: &str, state: &mut SyncState) -> CoreResult<()> {
        if !self.sync_crdt_sidecars {
            return Ok(());
        }
        if let Some(sidecar) = sidecar_rel_path(note_path) {
            if self.full_contained(&sidecar)?.exists() {
                self.push_file(&sidecar, state)?;
            }
        }
        Ok(())
    }

    fn pull_sidecar_of(
        &self,
        note_path: &str,
        remote_all: &BTreeMap<String, String>,
        state: &mut SyncState,
    ) -> CoreResult<()> {
        if !self.sync_crdt_sidecars {
            return Ok(());
        }
        let Some(sidecar) = sidecar_rel_path(note_path) else {
            return Ok(());
        };
        let Some(rev) = remote_all.get(&sidecar) else {
            return Ok(());
        };
        let bytes = self.provider.get(&sidecar)?;
        // Only a sidecar describing the note just pulled is kept. One caught mid-upload (sidecar
        // already new, note still old) would make the next reconcile record the old body as a
        // fresh local edit and revert the remote change; the local sidecar stays instead and the
        // matching pair arrives with the next pull of the note.
        if self.sidecar_describes_local_note(note_path, &bytes)? {
            self.write_local(&sidecar, &bytes)?;
            state.mark_synced(&sidecar, content_revision(&bytes), rev);
        }
        Ok(())
    }

    /// True if `sidecar_bytes` load under the note's backend and hold exactly its on-disk body.
    fn sidecar_describes_local_note(
        &self,
        note_path: &str,
        sidecar_bytes: &[u8],
    ) -> CoreResult<bool> {
        let markdown = std::fs::read_to_string(self.full_contained(note_path)?)?;
        let Ok(note) = frontmatter::parse_note(&markdown) else {
            return Ok(false);
        };
        Ok(self
            .doc_backend_for(&note)
            .load_document(&self.actor, sidecar_bytes)
            .is_ok_and(|doc| doc.text() == note.body))
    }

    /// Remove a note's sidecar locally and (when `from_remote`) on the remote, forgetting its state.
    fn drop_sidecar(
        &self,
        note_path: &str,
        state: &mut SyncState,
        from_remote: bool,
    ) -> CoreResult<()> {
        if !is_note_md(note_path) {
            return Ok(());
        }
        if let Some(sidecar) = sidecar_rel_path(note_path) {
            // The sidecar is derived from the note's markdown, so it is unlinked, not trashed.
            let _ = std::fs::remove_file(self.full_contained(&sidecar)?);
            if from_remote {
                self.provider.delete(&sidecar)?;
            }
            state.forget(&sidecar);
        }
        Ok(())
    }

    fn write_sidecar(&self, full: &Path, doc: &dyn NoteCrdt) -> CoreResult<()> {
        write_atomic(full, &doc.snapshot()?)
    }

    fn write_local(&self, rel: &str, bytes: &[u8]) -> CoreResult<()> {
        write_atomic(&self.full_contained(rel)?, bytes)
    }

    /// All syncable local files: every file under the book except device-local bookkeeping
    /// (`_sync/`), ephemeral caches (`_derived/`), and the CRDT sidecars (`_crdt/`, handled with
    /// their notes), each mapped to its content hash.
    ///
    /// **Invariant**: this must include *every* on-disk file that isn't excluded above,
    /// parseable or not — hashed as raw bytes, never opened/parsed. `plan()` treats a path's
    /// absence here as "deleted locally", so an unparseable note dropping out of this map would
    /// make sync delete it on the remote. A corrupt note must still show up as present, just
    /// unmergeable ([`merge_note`](Self::merge_note) and [`reconcile_sidecars`](Self::reconcile_sidecars)
    /// handle that by falling back to conflict resolution or skipping, never by omission).
    fn local_fingerprints(&self) -> CoreResult<BTreeMap<String, String>> {
        let mut map = BTreeMap::new();
        for rel in self.walk_files()? {
            if is_local_only(&rel) || is_sidecar(&rel) {
                continue;
            }
            if !self.sync_embedding_sidecars && is_embedding_sidecar(&rel) {
                continue;
            }
            map.insert(
                rel.clone(),
                content_revision(&std::fs::read(self.full_contained(&rel)?)?),
            );
        }
        Ok(map)
    }

    /// Every file under the book root as a book-relative POSIX path, skipping device-local dirs
    /// (`_sync/`, `_derived/` — the latter holds the sync trash). Cycle-safe, and a missing book
    /// root is an error: an empty listing would read as "every note was deleted locally".
    fn walk_files(&self) -> CoreResult<Vec<String>> {
        Ok(walk_files_without_cycles(&self.book_root, is_local_only)?
            .into_iter()
            .map(|file| file.relative_posix_path)
            .collect())
    }

    /// Strictly resolve a book-relative POSIX path under the book root, refusing (with an error)
    /// any path that is not contained — the variant every pull, delete and write goes through.
    fn full_contained(&self, rel: &str) -> CoreResult<PathBuf> {
        contained_join(&self.book_root, rel).ok_or_else(|| {
            CoreError::Sync(format!(
                "refusing path {rel:?}: not contained in the book root"
            ))
        })
    }

    /// Resolve a book-relative POSIX path against the book root, **containing** it there.
    ///
    /// Only the merge/conflict paths still use this lenient form; remote paths reaching them were
    /// already validated by `sync()` (non-contained entries are refused before planning), so the
    /// segment dropping below is a second line of defence, not the primary check.
    ///
    /// `rel` is often remote-supplied (the remote index names the paths to pull), so a hostile
    /// index could otherwise write anywhere on disk via `../`. Traversal segments are dropped
    /// rather than erroring: sync must keep making progress on the rest of a pull, and a dropped
    /// segment can only ever land the file *inside* the book root.
    fn full(&self, rel: &str) -> PathBuf {
        let mut path = self.book_root.clone();
        for segment in rel.split('/').filter(|s| is_containable_segment(s)) {
            path.push(segment);
        }
        path
    }
}

/// Record `path` in a report list unless already there: a note is reconciled in step 1 and again
/// right before a merge, and must not be reported twice.
fn push_once(paths: &mut Vec<String>, path: &str) {
    if !paths.iter().any(|existing| existing == path) {
        paths.push(path.to_string());
    }
}

// Visible to the rest of `sync`: managed cloud sync keeps locked-note conflict copies the same way.
pub(super) mod conflict_copy;
mod local_change_guard;
mod note_merge;

#[cfg(test)]
mod tests;
