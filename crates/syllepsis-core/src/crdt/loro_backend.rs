//! The fine-grained CRDT backend: [Loro](https://loro.dev), behind the optional `loro` feature.
//!
//! Where the default [`LwwTextDocument`](super::lww::LwwTextDocument) picks one whole-body winner,
//! Loro tracks the note body as a text CRDT and merges concurrent edits to *different* regions —
//! two devices appending different paragraphs both survive. Loro is the primary CRDT named in the
//! design (platform-infra.md); like the `ort` ML path it lives behind a feature so the default
//! build stays lean and the offline default always works.
//!
//! The note body is a single Loro text container (`body`). [`set_text`](NoteCrdt::set_text) uses
//! Loro's diffing `update`, so a local edit is recorded as the minimal insert/delete against the
//! current state — that is what lets two devices' edits coexist after [`merge`](NoteCrdt::merge),
//! which is a Loro snapshot `import`.
//!
//! Peer ids (see [`loro_peer`](super::loro_peer)): local edits are written under a *live* peer
//! derived from `(actor, epoch, app session)`, set again after every load and merge, so a
//! sidecar restored from an older backup cannot make this device reissue op ids it used in an
//! earlier session. Seeds that every device must produce identically use the deterministic
//! `(actor)` peer and switch to the live peer straight after seeding.

use loro::{ExportMode, LoroDoc, LoroValue, UpdateOptions, ValueOrContainer, VersionVector};

use super::loro_peer::{deterministic_peer_id, live_peer_id};
use crate::crdt::{ActorId, CrdtBackend, NoteCrdt};
use crate::error::{CoreError, CoreResult};

/// The text container holding the note body inside the Loro document.
const BODY_CONTAINER: &str = "body";
/// Map container for document-level bookkeeping (never note content).
const META_CONTAINER: &str = "syllepsis_meta";
/// Key in [`META_CONTAINER`] holding the document's peer epoch (an `i64`), if it has one.
///
/// Every replica derives its Loro peer id from `(actor, epoch)`. A new epoch is minted whenever
/// this device starts a document without its own complete op history: a fresh seed, and a load
/// that adopts someone else's history after the local sidecar was lost (sync adopting the remote
/// sidecar, pack import starting from a shared baseline). So the device never resumes an op
/// counter it can no longer see, on each such reseed or adoption, however often, even within one
/// app session. A sidecar that is stale but present (restored from an old backup) is covered by
/// the app-session part of the live peer instead. The map value is a Loro LWW register, so
/// replicas that merge converge on one epoch (and re-derive their peer). A document without an
/// epoch (legacy, or seeded with deterministic op ids) derives its peer from the actor alone.
const PEER_EPOCH_KEY: &str = "peer_epoch";

/// A note body as a Loro text CRDT.
pub struct LoroDocument {
    doc: LoroDoc,
    /// The local device, kept so the peer id can be re-derived when a merge changes the epoch.
    actor: ActorId,
}

impl LoroDocument {
    fn with_deterministic_op_ids(actor: &ActorId, text: &str) -> CoreResult<LoroDocument> {
        let document = Self::empty(actor);
        set_peer(&document.doc, deterministic_peer_id(actor, None))?;
        document.seed_text(text)?;
        // Seed ops are shared; anything edited after them is this session's own.
        document.restamp_local_peer()?;
        Ok(document)
    }

    fn new_in_fresh_history(actor: &ActorId, text: &str) -> CoreResult<LoroDocument> {
        let document = Self::empty(actor);
        document.mint_fresh_peer_epoch()?;
        document.seed_text(text)?;
        Ok(document)
    }

    fn empty(actor: &ActorId) -> LoroDocument {
        LoroDocument {
            doc: LoroDoc::new(),
            actor: actor.clone(),
        }
    }

    fn seed_text(&self, text: &str) -> CoreResult<()> {
        if !text.is_empty() {
            self.doc
                .get_text(BODY_CONTAINER)
                .update(text, UpdateOptions::default())
                .map_err(|e| CoreError::Sync(format!("loro seed text: {e}")))?;
        }
        self.doc.commit();
        Ok(())
    }

    /// Move this device onto a never-used peer id and record the epoch in the document, so
    /// replicas that merge it re-derive their own peers from it too. The epoch op is written
    /// under the new peer with a Lamport time above everything loaded, so it wins the register.
    fn mint_fresh_peer_epoch(&self) -> CoreResult<()> {
        // 64 of the ulid's random bits survive the cast: two minted epochs differ in practice.
        let epoch = ulid::Ulid::new().random() as i64;
        set_peer(&self.doc, live_peer_id(&self.actor, Some(epoch)))?;
        self.doc
            .get_map(META_CONTAINER)
            .insert(PEER_EPOCH_KEY, epoch)
            .map_err(|e| CoreError::Sync(format!("loro seed peer epoch: {e}")))?;
        self.doc.commit();
        Ok(())
    }

    fn from_snapshot(actor: &ActorId, snapshot: &[u8]) -> CoreResult<LoroDocument> {
        let document = Self::empty(actor);
        document
            .doc
            .import(snapshot)
            .map_err(|e| CoreError::Sync(format!("loro import sidecar: {e}")))?;
        // Re-stamp the local peer so edits made on this device after loading are attributed here.
        document.restamp_local_peer()?;
        Ok(document)
    }

    /// Move local edits onto this session's live peer for the document's current epoch. Called
    /// after every import, since merging in a rebuilt history can change the epoch.
    fn restamp_local_peer(&self) -> CoreResult<()> {
        set_peer(
            &self.doc,
            live_peer_id(&self.actor, peer_epoch_of(&self.doc)),
        )
    }
}

fn peer_epoch_of(doc: &LoroDoc) -> Option<i64> {
    match doc.get_map(META_CONTAINER).get(PEER_EPOCH_KEY) {
        Some(ValueOrContainer::Value(LoroValue::I64(epoch))) => Some(epoch),
        _ => None,
    }
}

impl NoteCrdt for LoroDocument {
    fn backend(&self) -> &'static str {
        super::LORO_BACKEND
    }

    fn text(&self) -> String {
        self.doc.get_text(BODY_CONTAINER).to_string()
    }

    fn set_text(&mut self, new_text: &str) {
        let body = self.doc.get_text(BODY_CONTAINER);
        // `update` diffs against the current value, so an unchanged `new_text` records no op —
        // satisfying the idempotence/loop-prevention contract on the trait.
        if body
            .update(new_text, UpdateOptions::default())
            .map_err(|e| CoreError::Sync(format!("loro update text: {e}")))
            .is_ok()
        {
            self.doc.commit();
        }
    }

    fn snapshot(&self) -> CoreResult<Vec<u8>> {
        self.doc
            .export(ExportMode::Snapshot)
            .map_err(|e| CoreError::Sync(format!("loro export snapshot: {e}")))
    }

    fn merge(&mut self, snapshot: &[u8]) -> CoreResult<()> {
        self.doc
            .import(snapshot)
            .map_err(|e| CoreError::Sync(format!("loro merge sidecar: {e}")))?;
        self.doc.commit();
        self.restamp_local_peer()
    }

    fn shares_history_with(&self, other_snapshot: &[u8]) -> CoreResult<bool> {
        let theirs = oplog_version_vector_of(other_snapshot)?;
        Ok(version_vector_is_empty(&theirs)
            || version_vectors_share_an_op(&self.doc.oplog_vv(), &theirs))
    }

    fn shares_common_ops_with(&self, other_snapshot: &[u8]) -> CoreResult<bool> {
        let theirs = oplog_version_vector_of(other_snapshot)?;
        Ok(version_vectors_share_an_op(&self.doc.oplog_vv(), &theirs))
    }

    fn version_vector_json(&self) -> CoreResult<String> {
        serde_json::to_string(&self.doc.oplog_vv()).map_err(Into::into)
    }

    fn updates_since_json(&self, version_vector_json: &str) -> CoreResult<Vec<u8>> {
        let from: VersionVector = if version_vector_json.trim().is_empty() {
            VersionVector::default()
        } else {
            serde_json::from_str(version_vector_json)?
        };
        self.doc
            .export(ExportMode::updates(&from))
            .map_err(|e| CoreError::Sync(format!("loro export updates: {e}")))
    }

    fn import_updates(&mut self, updates: &[u8]) -> CoreResult<()> {
        self.doc
            .import(updates)
            .map_err(|e| CoreError::Sync(format!("loro import updates: {e}")))?;
        self.doc.commit();
        self.restamp_local_peer()
    }
}

/// Factory for [`LoroDocument`]s.
pub struct LoroBackend;

impl CrdtBackend for LoroBackend {
    fn name(&self) -> &'static str {
        super::LORO_BACKEND
    }

    fn new_document(&self, actor: &ActorId, text: &str) -> Box<dyn NoteCrdt> {
        Box::new(
            LoroDocument::new_in_fresh_history(actor, text).expect(SEEDING_A_FRESH_DOC_CANNOT_FAIL),
        )
    }

    fn new_document_with_deterministic_op_ids(
        &self,
        actor: &ActorId,
        text: &str,
    ) -> Box<dyn NoteCrdt> {
        Box::new(
            LoroDocument::with_deterministic_op_ids(actor, text)
                .expect(SEEDING_A_FRESH_DOC_CANNOT_FAIL),
        )
    }

    fn load_document(&self, actor: &ActorId, snapshot: &[u8]) -> CoreResult<Box<dyn NoteCrdt>> {
        Ok(Box::new(LoroDocument::from_snapshot(actor, snapshot)?))
    }

    fn load_document_in_fresh_history(
        &self,
        actor: &ActorId,
        snapshot: &[u8],
    ) -> CoreResult<Box<dyn NoteCrdt>> {
        let document = LoroDocument::from_snapshot(actor, snapshot)?;
        document.mint_fresh_peer_epoch()?;
        Ok(Box::new(document))
    }
}

/// Seeding touches only a brand-new, attached, in-memory doc: `set_peer_id` fails only for
/// `PeerID::MAX` (our ids clear the top bit) or mid-transaction (none open), and map insert /
/// text update fail only on detached containers or an update timeout (none set). A failure is a
/// Loro bug, and panicking beats writing an empty sidecar over a note's history.
const SEEDING_A_FRESH_DOC_CANNOT_FAIL: &str = "seeding a fresh in-memory Loro document failed";

fn set_peer(doc: &LoroDoc, peer: u64) -> CoreResult<()> {
    doc.set_peer_id(peer)
        .map_err(|e| CoreError::Sync(format!("loro set peer: {e}")))
}

/// The op-log version vector of `snapshot`, for comparing histories.
fn oplog_version_vector_of(snapshot: &[u8]) -> CoreResult<VersionVector> {
    let other = LoroDoc::new();
    other
        .import(snapshot)
        .map_err(|e| CoreError::Sync(format!("loro import snapshot to compare: {e}")))?;
    Ok(other.oplog_vv())
}

/// No ops at all: an ancestor of every document, so merging it changes nothing.
fn version_vector_is_empty(version_vector: &VersionVector) -> bool {
    version_vector.iter().all(|(_, counter)| *counter <= 0)
}

/// Whether `ours` and `theirs` hold at least one op of a common peer. Version vectors are
/// prefix-closed (a peer's ops always run from counter 0), so a peer present on both sides means
/// both hold its ops `0..min`; comparing counter ranges adds nothing beyond presence.
///
/// Presence is trusted because peer ids are unique per history: live peers derive from (actor,
/// epoch, app-session nonce) and every fresh history mints a new epoch (see `loro_peer`). The
/// known gap is legacy epoch-less sidecars: two independently seeded histories of one note made
/// by the same actor before epochs existed carry the same peer id with different content, and
/// pass this check. Telling them apart would need the ops' content, not the version vectors.
fn version_vectors_share_an_op(ours: &VersionVector, theirs: &VersionVector) -> bool {
    ours.iter().any(|(peer, counter)| {
        *counter > 0
            && theirs
                .get(peer)
                .is_some_and(|their_counter| *their_counter > 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_edits_to_different_regions_both_survive() {
        // The whole point of the fine-grained backend: two devices append different text and the
        // merge keeps both, where an LWW register would keep only one.
        let a_actor = ActorId::new("device-a");
        let b_actor = ActorId::new("device-b");

        let mut a = LoroDocument::new_in_fresh_history(&a_actor, "shared base.").unwrap();
        let base = a.snapshot().unwrap();
        let mut b = LoroDocument::from_snapshot(&b_actor, &base).unwrap();

        a.set_text("shared base. A-addition");
        b.set_text("B-prefix shared base.");

        let snap_b = b.snapshot().unwrap();
        let snap_a = a.snapshot().unwrap();
        a.merge(&snap_b).unwrap();
        b.merge(&snap_a).unwrap();

        // Convergence: both replicas agree, and both edits are present.
        assert_eq!(a.text(), b.text());
        assert!(a.text().contains("A-addition"));
        assert!(a.text().contains("B-prefix"));
    }

    #[test]
    fn snapshot_round_trips() {
        let actor = ActorId::new("a");
        let d = LoroDocument::new_in_fresh_history(&actor, "hello loro").unwrap();
        let reloaded = LoroDocument::from_snapshot(&actor, &d.snapshot().unwrap()).unwrap();
        assert_eq!(reloaded.text(), "hello loro");
    }

    /// The peer `actor` edits under once `document` is reloaded (the trait hides the `LoroDoc`).
    fn local_peer_after_reload(actor: &ActorId, document: &dyn NoteCrdt) -> u64 {
        LoroDocument::from_snapshot(actor, &document.snapshot().unwrap())
            .unwrap()
            .doc
            .peer_id()
    }

    #[test]
    fn each_new_document_for_the_same_actor_gets_a_distinct_peer_id() {
        // A reseed after history loss must not resume the lost history's op-id space.
        let actor = ActorId::new("device-a");
        let first = LoroBackend.new_document(&actor, "x");
        let second = LoroBackend.new_document(&actor, "x");
        assert_ne!(
            local_peer_after_reload(&actor, first.as_ref()),
            local_peer_after_reload(&actor, second.as_ref())
        );
    }

    #[test]
    fn loading_in_fresh_history_keeps_the_text_but_moves_to_a_new_peer() {
        let actor = ActorId::new("device-a");
        let shared = LoroBackend
            .new_document(&actor, "shared")
            .snapshot()
            .unwrap();
        let plain = LoroBackend.load_document(&actor, &shared).unwrap();
        let adopted = LoroBackend
            .load_document_in_fresh_history(&actor, &shared)
            .unwrap();
        assert_eq!(adopted.text(), "shared");
        assert_ne!(
            local_peer_after_reload(&actor, plain.as_ref()),
            local_peer_after_reload(&actor, adopted.as_ref())
        );
    }

    #[test]
    fn with_deterministic_op_ids_seeds_identical_ops_then_edits_on_the_live_peer() {
        let actor = ActorId::new("device-a");
        let first = LoroDocument::with_deterministic_op_ids(&actor, "seed").unwrap();
        let second = LoroDocument::with_deterministic_op_ids(&actor, "seed").unwrap();
        assert_eq!(first.doc.oplog_vv(), second.doc.oplog_vv());
        assert_eq!(first.snapshot().unwrap(), second.snapshot().unwrap());
        assert!(peer_epoch_of(&first.doc).is_none());
        assert_eq!(first.doc.peer_id(), live_peer_id(&actor, None));
    }

    #[test]
    fn an_empty_history_merges_harmlessly_but_holds_no_common_ops() {
        let empty_seed = LoroBackend
            .new_document_with_deterministic_op_ids(&ActorId::new("pack-baseline"), "")
            .snapshot()
            .unwrap();
        let unrelated = LoroBackend.new_document(&ActorId::new("device-a"), "local text");

        assert!(unrelated.shares_history_with(&empty_seed).unwrap());
        assert!(!unrelated.shares_common_ops_with(&empty_seed).unwrap());
        let fork = LoroBackend
            .load_document(&ActorId::new("device-b"), &unrelated.snapshot().unwrap())
            .unwrap();
        assert!(fork
            .shares_common_ops_with(&unrelated.snapshot().unwrap())
            .unwrap());
    }

    #[test]
    fn a_fork_shares_history_and_an_independent_seed_does_not() {
        let actor = ActorId::new("device-a");
        let original = LoroBackend.new_document(&actor, "shared base");
        let original_snapshot = original.snapshot().unwrap();
        let mut fork = LoroBackend
            .load_document(&ActorId::new("device-b"), &original_snapshot)
            .unwrap();
        fork.set_text("shared base, edited on the fork");
        let independent = LoroBackend.new_document(&actor, "shared base");

        assert!(fork.shares_history_with(&original_snapshot).unwrap());
        assert!(original
            .shares_history_with(&fork.snapshot().unwrap())
            .unwrap());
        assert!(!independent.shares_history_with(&original_snapshot).unwrap());
        assert!(!original
            .shares_history_with(&independent.snapshot().unwrap())
            .unwrap());
    }

    /// The per-session peer costs one version-vector entry per app session that edits the note;
    /// saves within a session (each a reload plus an edit) reuse it.
    #[test]
    fn version_vector_grows_by_one_peer_per_editing_session_not_per_save() {
        let actor = ActorId::new("device-a");
        let mut snapshot = LoroBackend.new_document(&actor, "v0").snapshot().unwrap();
        let peers_after_seed = LoroDocument::from_snapshot(&actor, &snapshot)
            .unwrap()
            .doc
            .oplog_vv()
            .len();
        const EDITING_SESSIONS: usize = 3;
        const SAVES_PER_SESSION: usize = 5;
        for session in 0..EDITING_SESSIONS {
            crate::crdt::loro_peer::simulate_app_relaunch_on_this_thread();
            for save in 0..SAVES_PER_SESSION {
                let mut reloaded = LoroDocument::from_snapshot(&actor, &snapshot).unwrap();
                reloaded.set_text(&format!("v{session}.{save}"));
                snapshot = reloaded.snapshot().unwrap();
            }
        }
        let peers = LoroDocument::from_snapshot(&actor, &snapshot)
            .unwrap()
            .doc
            .oplog_vv()
            .len();
        assert_eq!(peers, peers_after_seed + EDITING_SESSIONS);
    }

    #[test]
    fn a_relaunch_moves_edits_of_a_reloaded_sidecar_onto_a_new_peer() {
        let actor = ActorId::new("device-a");
        let mut before = LoroBackend.new_document(&actor, "base");
        before.set_text("base edited");
        let snapshot = before.snapshot().unwrap();
        let same_session = local_peer_after_reload(&actor, before.as_ref());
        crate::crdt::loro_peer::simulate_app_relaunch_on_this_thread();
        let after_relaunch = LoroDocument::from_snapshot(&actor, &snapshot).unwrap();
        assert_ne!(after_relaunch.doc.peer_id(), same_session);
    }
}
