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

use std::hash::{Hash, Hasher};

use loro::{ExportMode, LoroDoc, LoroValue, UpdateOptions, ValueOrContainer, VersionVector};

use crate::crdt::{ActorId, CrdtBackend, NoteCrdt};
use crate::error::{CoreError, CoreResult};

/// The text container holding the note body inside the Loro document.
const BODY_CONTAINER: &str = "body";
/// Map container for document-level bookkeeping (never note content).
const META_CONTAINER: &str = "syllepsis_meta";
/// Key in [`META_CONTAINER`] holding the document's peer epoch (an `i64`), if it has one.
///
/// Every freshly seeded document gets a random epoch, and every replica derives its Loro peer id
/// from `(actor, epoch)`. So a sidecar reseeded after its history was lost (deleted, corrupt,
/// destroyed by PIN lock; once or repeatedly) never reuses an op id from the lost history that
/// other replicas may still hold. The map value is a Loro LWW register, so replicas that merge
/// converge on one epoch. A document without an epoch (legacy, or seeded to continue the device's
/// history) derives its peer id from the actor alone.
const PEER_EPOCH_KEY: &str = "peer_epoch";

/// A note body as a Loro text CRDT.
pub struct LoroDocument {
    doc: LoroDoc,
    /// The local device, kept so the peer id can be re-derived when a merge changes the epoch.
    actor: ActorId,
}

impl LoroDocument {
    fn with_deterministic_op_ids(actor: &ActorId, text: &str) -> CoreResult<LoroDocument> {
        Self::seeded(actor, text, None)
    }

    fn new_in_fresh_history(actor: &ActorId, text: &str) -> CoreResult<LoroDocument> {
        // The ulid's 80 random bits make two independently minted epochs distinct in practice.
        let epoch = ulid::Ulid::new().random() as i64;
        Self::seeded(actor, text, Some(epoch))
    }

    fn seeded(actor: &ActorId, text: &str, peer_epoch: Option<i64>) -> CoreResult<LoroDocument> {
        let doc = LoroDoc::new();
        set_actor(&doc, actor, peer_epoch)?;
        if let Some(epoch) = peer_epoch {
            doc.get_map(META_CONTAINER)
                .insert(PEER_EPOCH_KEY, epoch)
                .map_err(|e| CoreError::Sync(format!("loro seed peer epoch: {e}")))?;
        }
        let body = doc.get_text(BODY_CONTAINER);
        if !text.is_empty() {
            body.update(text, UpdateOptions::default())
                .map_err(|e| CoreError::Sync(format!("loro seed text: {e}")))?;
        }
        doc.commit();
        Ok(LoroDocument {
            doc,
            actor: actor.clone(),
        })
    }

    fn from_snapshot(actor: &ActorId, snapshot: &[u8]) -> CoreResult<LoroDocument> {
        let doc = LoroDoc::new();
        doc.import(snapshot)
            .map_err(|e| CoreError::Sync(format!("loro import sidecar: {e}")))?;
        let document = LoroDocument {
            doc,
            actor: actor.clone(),
        };
        // Re-stamp the local peer so edits made on this device after loading are attributed here.
        document.restamp_local_peer()?;
        Ok(document)
    }

    /// Derive the local peer id from the actor and the document's current epoch. Called after
    /// every import, since merging in a rebuilt history can change the epoch.
    fn restamp_local_peer(&self) -> CoreResult<()> {
        set_actor(&self.doc, &self.actor, peer_epoch_of(&self.doc))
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
        infallible_seed(actor, LoroDocument::new_in_fresh_history(actor, text))
    }

    fn new_document_with_deterministic_op_ids(
        &self,
        actor: &ActorId,
        text: &str,
    ) -> Box<dyn NoteCrdt> {
        infallible_seed(actor, LoroDocument::with_deterministic_op_ids(actor, text))
    }

    fn load_document(&self, actor: &ActorId, snapshot: &[u8]) -> CoreResult<Box<dyn NoteCrdt>> {
        Ok(Box::new(LoroDocument::from_snapshot(actor, snapshot)?))
    }
}

/// A construction failure would only come from a corrupt in-memory seed; fall back to an empty doc
/// (Loro picks a random peer) rather than panic, keeping the factory infallible like the LWW one.
fn infallible_seed(actor: &ActorId, seeded: CoreResult<LoroDocument>) -> Box<dyn NoteCrdt> {
    match seeded {
        Ok(d) => Box::new(d),
        Err(_) => Box::new(LoroDocument {
            doc: LoroDoc::new(),
            actor: actor.clone(),
        }),
    }
}

/// Loro identifies replicas by a `u64` peer id; our actor ids are ulids. Hash the ulid (plus the
/// document's peer epoch, see [`PEER_EPOCH_KEY`]) into the peer space (masking the top bit, which
/// Loro reserves) — collisions are astronomically unlikely and only a peer id, not data identity.
fn set_actor(doc: &LoroDoc, actor: &ActorId, peer_epoch: Option<i64>) -> CoreResult<()> {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    actor.as_str().hash(&mut hasher);
    if let Some(epoch) = peer_epoch {
        epoch.hash(&mut hasher);
    }
    let peer = hasher.finish() & ((1u64 << 63) - 1);
    doc.set_peer_id(peer)
        .map_err(|e| CoreError::Sync(format!("loro set peer: {e}")))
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

    #[test]
    fn each_new_document_for_the_same_actor_gets_a_distinct_peer_id() {
        // A reseed after history loss must not resume the lost history's op-id space.
        let actor = ActorId::new("device-a");
        let first = LoroDocument::new_in_fresh_history(&actor, "x").unwrap();
        let second = LoroDocument::new_in_fresh_history(&actor, "x").unwrap();
        assert_ne!(first.doc.peer_id(), second.doc.peer_id());
        let via_backend = LoroBackend.new_document(&actor, "x").snapshot().unwrap();
        let reloaded = LoroDocument::from_snapshot(&actor, &via_backend).unwrap();
        assert_ne!(reloaded.doc.peer_id(), first.doc.peer_id());
        assert!(peer_epoch_of(&reloaded.doc).is_some());
    }

    #[test]
    fn with_deterministic_op_ids_reuses_the_actor_peer_id() {
        let actor = ActorId::new("device-a");
        let first = LoroDocument::with_deterministic_op_ids(&actor, "").unwrap();
        let second = LoroDocument::with_deterministic_op_ids(&actor, "").unwrap();
        assert_eq!(first.doc.peer_id(), second.doc.peer_id());
        assert!(peer_epoch_of(&first.doc).is_none());
    }
}
