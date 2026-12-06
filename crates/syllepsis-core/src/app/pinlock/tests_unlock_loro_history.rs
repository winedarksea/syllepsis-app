//! Unlock rebuilds a note's Loro sidecar from scratch (lock destroyed its plaintext history), but
//! another replica can still hold that old history. The rebuilt history, and every edit made on
//! top of it, must not reuse the old op ids, or that replica silently skips the new ops and the
//! two copies diverge for good.

use super::*;
use crate::crdt::{ActorId, NoteCrdt, LORO_BACKEND};
use crate::model::ObjectType;
use crate::storage::atomic::write_atomic;
use crate::storage::layout;

#[test]
fn a_replica_holding_pre_lock_history_converges_with_the_unlocked_note_and_later_edits() {
    let dir = tempfile::tempdir().unwrap();
    let mut book = Book::create(dir.path(), "Test").unwrap();
    book.config.sync.crdt_backend = LORO_BACKEND.to_string();
    let backend = select_crdt_backend(&book.config.sync);
    let device_actor = crate::sync::actor_id_for(&book.root).unwrap();

    // Pre-lock history, typed on this device and already synced to device B.
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "alpha".into();
    book.save_note(&note).unwrap();
    let pre_lock_history = backend
        .new_document(&device_actor, "alpha")
        .snapshot()
        .unwrap();
    write_atomic(
        &layout::crdt_sidecar_path(&book.root, &note.id),
        &pre_lock_history,
    )
    .unwrap();
    let mut replica_b = backend
        .load_document(&ActorId::new("device-b"), &pre_lock_history)
        .unwrap();

    // The note changes and is locked (destroying the plaintext history), then unlocked.
    note.body = "omega".into();
    book.save_note(&note).unwrap();
    let key = set_book_pin(&book, "1234", None).unwrap();
    set_note_pin_locked(&book, note.id.as_str(), true, &key).unwrap();
    set_note_pin_locked(&book, note.id.as_str(), false, &key).unwrap();
    let sidecar_path = layout::crdt_sidecar_path(&book.root, &note.id);
    let mut device_a = backend
        .load_document(&device_actor, &std::fs::read(&sidecar_path).unwrap())
        .unwrap();
    assert_eq!(device_a.text(), "omega");
    // An edit on top of the rebuilt history, made before this device sees B again.
    device_a.set_text("omega beta");

    exchange_snapshots(device_a.as_mut(), replica_b.as_mut());

    assert_eq!(device_a.text(), replica_b.text(), "the replicas diverged");
    assert!(
        replica_b.text().contains("omega beta"),
        "B dropped the unlocked text: {:?}",
        replica_b.text()
    );
}

fn exchange_snapshots(left: &mut dyn NoteCrdt, right: &mut dyn NoteCrdt) {
    let left_snapshot = left.snapshot().unwrap();
    let right_snapshot = right.snapshot().unwrap();
    left.merge(&right_snapshot).unwrap();
    right.merge(&left_snapshot).unwrap();
}

#[test]
fn edits_after_merging_a_rebuilt_history_stay_convergent() {
    let backend = select_crdt_backend(&crate::config::SyncConfig {
        crdt_backend: LORO_BACKEND.to_string(),
        ..Default::default()
    });
    let device_a = ActorId::new("device-a");
    let device_b = ActorId::new("device-b");
    let old_history = backend.new_document(&device_a, "alpha").snapshot().unwrap();
    let mut replica_b = backend.load_document(&device_b, &old_history).unwrap();
    let mut replica_a = backend.new_document_in_fresh_history(&device_a, "omega");

    exchange_snapshots(replica_a.as_mut(), replica_b.as_mut());
    // Both devices edit again after adopting the merged epoch.
    let merged = replica_a.text();
    replica_a.set_text(&format!("{merged} from-a"));
    replica_b.set_text(&format!("from-b {merged}"));
    exchange_snapshots(replica_a.as_mut(), replica_b.as_mut());

    assert_eq!(replica_a.text(), replica_b.text());
    assert!(replica_a.text().contains("from-a"));
    assert!(replica_a.text().contains("from-b"));
}
