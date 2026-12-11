//! Embedding records (`_embeddings/{ulid}.svec`) over everyday (human-readable) cloud sync:
//! shared by default, ranked never merged, uploaded only by devices that generate them, purged
//! with their note's deletion or lock, and outside the mass-deletion guard.

use super::*;
use crate::embeddings::{read_sidecar, write_sidecar_atomic};
use crate::id::NoteId;
use crate::storage::layout;
use crate::sync::is_embedding_sidecar;

fn local_record(device: &Device, id: &NoteId) -> PathBuf {
    layout::embedding_sidecar_path(&device.book.root, id)
}

fn remote_record(device: &Device, id: &NoteId) -> PathBuf {
    device.remote.join(record_rel(id))
}

fn record_rel(id: &NoteId) -> String {
    format!("{}/{}.svec", layout::EMBEDDINGS_DIR, id.ulid())
}

/// Embed the note on `device` the way its worker would, stamped `generated_at_unix_ms` so the
/// ranking between two devices' records is explicit. Returns the record's bytes.
fn embed_at(device: &Device, id: &NoteId, generated_at_unix_ms: i64) -> Vec<u8> {
    device.book.store.refresh().unwrap();
    let note = device.book.store.read_note(id).unwrap();
    crate::embeddings::repository::write_test_sidecars(&device.book, &[note]);
    restamp_record(device, id, |sidecar| {
        sidecar.generated_at_unix_ms = generated_at_unix_ms
    })
}

fn restamp_record(
    device: &Device,
    id: &NoteId,
    change: impl FnOnce(&mut crate::embeddings::NoteEmbeddingSidecar),
) -> Vec<u8> {
    let path = local_record(device, id);
    let mut sidecar = read_sidecar(&path).unwrap();
    change(&mut sidecar);
    write_sidecar_atomic(&path, &sidecar).unwrap();
    std::fs::read(&path).unwrap()
}

fn cloud_sync(device: &Device) -> SyncReport {
    device.human_readable_engine().sync().unwrap()
}

fn record_paths(paths: &[String]) -> Vec<&String> {
    paths
        .iter()
        .filter(|path| is_embedding_sidecar(path))
        .collect()
}

/// A note on both devices (synced through the cloud remote), with no records yet.
fn shared_note(a: &Device, b: &Device, body: &str) -> NoteId {
    let id = add_note(a, "shared", body);
    cloud_sync(a);
    cloud_sync(b);
    b.book.store.refresh().unwrap();
    id
}

fn sync_trash_holds_a_record(device: &Device) -> bool {
    crate::sync::trash::list_sync_trash_entries(&device.book.root)
        .unwrap()
        .iter()
        .any(|entry| entry.original_relative_path.ends_with(".svec"))
}

fn lock_and_purge(device: &Device, id: &NoteId) {
    // What the app's lock does to the derived files (see `app::pinlock`).
    let key = crate::pinlock::BookKey::new([7u8; 32], "test0001".to_string());
    let mut note = device.book.store.read_note(id).unwrap();
    crate::pinlock::encrypt_note(&mut note, &key).unwrap();
    device.book.save_note(&note).unwrap();
    crate::pinlock::sidecar_hygiene::purge_embedding_sidecar(&device.book, id).unwrap();
}

#[test]
fn a_device_that_only_downloads_a_record_never_uploads_it() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "kitchen", "breaker panel");
    let generated_on_a = embed_at(&a, &id, 1_000);
    cloud_sync(&a);

    let first = cloud_sync(&b);
    assert_eq!(record_paths(&first.pulled), vec![&record_rel(&id)]);
    assert_eq!(
        std::fs::read(local_record(&b, &id)).unwrap(),
        generated_on_a
    );

    for _ in 0..2 {
        let report = cloud_sync(&b);
        assert!(
            report.is_noop(),
            "a downloaded record is never pushed back: {report:?}"
        );
    }
    assert!(cloud_sync(&a).is_noop());
    assert_eq!(
        std::fs::read(remote_record(&a, &id)).unwrap(),
        generated_on_a
    );
}

#[test]
fn two_devices_embedding_the_same_note_converge_in_one_round() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "seed trays");
    embed_at(&a, &id, 1_000);
    let newer_on_b = embed_at(&b, &id, 2_000);

    cloud_sync(&a);
    let resolving = cloud_sync(&b);
    assert_eq!(record_paths(&resolving.conflicted), vec![&record_rel(&id)]);
    assert!(!b.book.root.read_dir().unwrap().any(|entry| entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains(".conflict-")));

    // The next pass only downloads the winner; nobody uploads.
    let next_on_a = cloud_sync(&a);
    let next_on_b = cloud_sync(&b);
    assert!(next_on_a.pushed.is_empty(), "{next_on_a:?}");
    assert_eq!(record_paths(&next_on_a.pulled), vec![&record_rel(&id)]);
    assert!(next_on_b.is_noop(), "{next_on_b:?}");
    for path in [
        local_record(&a, &id),
        local_record(&b, &id),
        remote_record(&a, &id),
    ] {
        assert_eq!(std::fs::read(path).unwrap(), newer_on_b);
    }
    assert!(cloud_sync(&a).is_noop() && cloud_sync(&b).is_noop());
}

#[test]
fn a_remote_record_that_wins_is_adopted_without_being_uploaded_again() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "compost");
    let newer_on_a = embed_at(&a, &id, 2_000);
    embed_at(&b, &id, 1_000);
    cloud_sync(&a);
    let remote_before = std::fs::metadata(remote_record(&a, &id))
        .unwrap()
        .modified()
        .unwrap();

    let resolving = cloud_sync(&b);

    assert_eq!(record_paths(&resolving.conflicted), vec![&record_rel(&id)]);
    assert!(resolving.pushed.is_empty(), "{resolving:?}");
    assert_eq!(std::fs::read(local_record(&b, &id)).unwrap(), newer_on_a);
    assert_eq!(
        std::fs::metadata(remote_record(&a, &id))
            .unwrap()
            .modified()
            .unwrap(),
        remote_before,
        "the remote record was not rewritten"
    );
    assert!(cloud_sync(&a).is_noop() && cloud_sync(&b).is_noop());
}

#[test]
fn an_incompatible_incoming_record_never_replaces_a_compatible_local_one() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "wiring");
    embed_at(&a, &id, 9_000);
    restamp_record(&a, &id, |sidecar| {
        sidecar.model.model_revision = "another-model-revision".into()
    });
    let compatible_on_b = embed_at(&b, &id, 1_000);
    cloud_sync(&a);

    cloud_sync(&b);

    assert_eq!(
        std::fs::read(local_record(&b, &id)).unwrap(),
        compatible_on_b
    );
    assert_eq!(
        std::fs::read(remote_record(&b, &id)).unwrap(),
        compatible_on_b
    );
    cloud_sync(&a);
    assert_eq!(
        std::fs::read(local_record(&a, &id)).unwrap(),
        compatible_on_b
    );
}

#[test]
fn a_staler_incoming_record_never_replaces_a_fresher_local_one() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "old body");
    // B edits the note and re-embeds it; A, unaware, embeds the old body later.
    let mut edited = b.book.store.read_note(&id).unwrap();
    edited.body = "new body".into();
    b.book.save_note(&edited).unwrap();
    let fresh_on_b = embed_at(&b, &id, 1_000);
    embed_at(&a, &id, 9_000);
    cloud_sync(&a);

    cloud_sync(&b);

    assert_eq!(std::fs::read(local_record(&b, &id)).unwrap(), fresh_on_b);
    assert_eq!(std::fs::read(remote_record(&b, &id)).unwrap(), fresh_on_b);
}

#[test]
fn when_neither_record_is_fresh_one_is_kept_whole_and_the_note_awaits_regeneration() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "old body");
    let newer_on_a = embed_at(&a, &id, 9_000);
    let older_on_b = embed_at(&b, &id, 1_000);
    // B edits after embedding, so neither record describes the note B now holds.
    let mut edited = b.book.store.read_note(&id).unwrap();
    edited.body = "edited again".into();
    b.book.save_note(&edited).unwrap();
    cloud_sync(&a);

    let resolving = cloud_sync(&b);

    let kept = std::fs::read(local_record(&b, &id)).unwrap();
    assert!(
        kept == newer_on_a || kept == older_on_b,
        "bytes are never merged"
    );
    assert_eq!(
        kept, newer_on_a,
        "the newer of two equally stale records wins"
    );
    assert!(record_paths(&resolving.pushed).is_empty(), "{resolving:?}");
    b.book.store.refresh().unwrap();
    let note = b.book.store.read_note(&id).unwrap();
    assert!(
        crate::embeddings::note_embedding_is_stale(&b.book, &note).unwrap(),
        "the local worker still regenerates it"
    );
}

#[test]
fn a_deleted_notes_record_is_deleted_remotely_and_on_other_devices() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "to be deleted");
    embed_at(&a, &id, 1_000);
    cloud_sync(&a);
    cloud_sync(&b);
    assert!(local_record(&b, &id).exists());

    a.book.delete_note(&id).unwrap();
    let deleting = cloud_sync(&a);
    assert!(deleting.deleted_remote.contains(&record_rel(&id)));
    assert!(!remote_record(&a, &id).exists());

    let following = cloud_sync(&b);
    assert!(following.deleted_local.contains(&record_rel(&id)));
    assert!(!local_record(&b, &id).exists());
    assert!(
        !sync_trash_holds_a_record(&b),
        "records are unlinked, not trashed"
    );
    assert!(cloud_sync(&a).is_noop() && cloud_sync(&b).is_noop());
}

#[test]
fn record_deletions_never_trip_the_mass_deletion_guard() {
    // A strict guard that would refuse three deletions out of six files (notes + records).
    let (_tmp, a, b) = two_devices_with(SyncConfig {
        crdt_backend: crate::crdt::LWW_BACKEND.to_string(),
        mass_deletion_guard: crate::config::SyncMassDeletionGuardConfig {
            deletions_always_allowed_per_pass: 1,
            max_deletion_fraction_per_pass: 0.25,
        },
        ..SyncConfig::default()
    });
    let ids: Vec<NoteId> = ["one", "two", "three"]
        .into_iter()
        .map(|title| add_note(&a, title, &format!("{title} body")))
        .collect();
    for (offset, id) in ids.iter().enumerate() {
        embed_at(&a, id, 1_000 + offset as i64);
    }
    cloud_sync(&a);
    cloud_sync(&b);
    // Another tool clears the remote records.
    std::fs::remove_dir_all(a.remote.join(layout::EMBEDDINGS_DIR)).unwrap();

    let report = b
        .human_readable_engine()
        .sync()
        .expect("record deletions are not mass deletions");

    assert_eq!(record_paths(&report.deleted_local).len(), ids.len());
    assert!(ids.iter().all(|id| !local_record(&b, id).exists()));
    assert!(ids.iter().all(|id| note_file(&b.book, id).exists()));
}

#[test]
fn locking_a_note_purges_its_record_locally_and_remotely() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "private thoughts");
    embed_at(&a, &id, 1_000);
    cloud_sync(&a);
    cloud_sync(&b);
    assert!(local_record(&b, &id).exists());

    lock_and_purge(&a, &id);
    cloud_sync(&a);
    assert!(!remote_record(&a, &id).exists());

    cloud_sync(&b);
    b.book.store.refresh().unwrap();
    assert!(b.book.store.read_note(&id).unwrap().is_pin_locked());
    assert!(!local_record(&b, &id).exists());
    assert!(!sync_trash_holds_a_record(&b));
    assert!(cloud_sync(&a).is_noop() && cloud_sync(&b).is_noop());
}

#[test]
fn a_record_regenerated_elsewhere_is_never_pulled_for_a_note_locked_here() {
    let (_tmp, a, b) = two_devices();
    let id = shared_note(&a, &b, "private thoughts");
    embed_at(&a, &id, 1_000);
    cloud_sync(&a);
    cloud_sync(&b);
    // B re-embeds and uploads before it learns of the lock A is about to make.
    embed_at(&b, &id, 2_000);
    cloud_sync(&b);

    lock_and_purge(&a, &id);
    let locking = cloud_sync(&a);

    assert!(!record_paths(&locking.pulled).contains(&&record_rel(&id)));
    assert!(!local_record(&a, &id).exists());
    assert!(!remote_record(&a, &id).exists());
    cloud_sync(&b);
    assert!(!local_record(&b, &id).exists());
    assert!(cloud_sync(&a).is_noop() && cloud_sync(&b).is_noop());
}

#[test]
fn a_locked_notes_record_on_this_device_is_never_pushed() {
    // Locked through a path that left the record behind: it must not reach the remote.
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "diary", "secret");
    embed_at(&a, &id, 1_000);
    let key = crate::pinlock::BookKey::new([7u8; 32], "test0001".to_string());
    let mut note = a.book.store.read_note(&id).unwrap();
    crate::pinlock::encrypt_note(&mut note, &key).unwrap();
    a.book.save_note(&note).unwrap();

    let report = cloud_sync(&a);

    assert!(record_paths(&report.pushed).is_empty(), "{report:?}");
    assert!(!remote_record(&a, &id).exists());
    assert!(!local_record(&a, &id).exists(), "purged here too");
}

#[test]
fn turning_sharing_off_stops_the_exchange_and_leaves_remote_records_alone() {
    let (_tmp, mut a, b) = two_devices();
    let id = shared_note(&a, &b, "garden");
    let shared = embed_at(&a, &id, 1_000);
    cloud_sync(&a);
    cloud_sync(&b);

    a.cfg.share_embeddings_via_cloud = false;
    embed_at(&a, &id, 2_000);
    let regenerated = cloud_sync(&a);
    assert!(
        record_paths(&regenerated.pushed).is_empty(),
        "{regenerated:?}"
    );
    assert_eq!(std::fs::read(remote_record(&a, &id)).unwrap(), shared);

    a.book.delete_note(&id).unwrap();
    let deleting = cloud_sync(&a);
    assert!(deleting.deleted_remote.contains(&note_rel(&id)));
    assert!(record_paths(&deleting.deleted_remote).is_empty());
    assert_eq!(std::fs::read(remote_record(&a, &id)).unwrap(), shared);
    assert!(cloud_sync(&a).is_noop());
}

#[test]
fn indexed_fragments_vouch_for_records_so_a_quiet_pass_downloads_nothing() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "n", "content");
    embed_at(&a, &id, 1_000);
    a.indexed_engine().0.sync().unwrap();
    let fragments: String = std::fs::read_dir(a.remote.join(crate::sync::CLOUD_INDEX_DIR))
        .unwrap()
        .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
        .collect();
    assert!(fragments.contains(&record_rel(&id)), "{fragments}");

    let pulling = b.indexed_engine().0.sync().unwrap();
    assert!(pulling.pulled.contains(&record_rel(&id)));

    let (b_engine, b_count) = b.indexed_engine();
    assert!(b_engine.sync().unwrap().is_noop());
    assert_eq!(
        b_count.load(Relaxed),
        0,
        "quiet pass fetches no record bodies"
    );
}
