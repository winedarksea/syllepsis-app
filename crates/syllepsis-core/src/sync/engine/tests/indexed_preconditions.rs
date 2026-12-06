//! The cloud index and the remote writes must never act on a stale view of the remote: a stale or
//! clock-skewed fragment entry is re-priced from the file, unreadable fragments are reported, a
//! failed publish is retried, and a remote change between the listing and a put defers the path
//! instead of being overwritten.

use super::local_apply_gate::{assert_converges, note_bodies};
use super::*;
use crate::sync::cloud_index::{fragment_path, CloudIndexFragment, IndexEntry};
use crate::sync::provider::LOCAL_FOLDER_ID;
use crate::sync::state::SyncState;
use crate::sync::{DeferralReason, DeferredSyncPath, CLOUD_INDEX_DIR};

fn indexed_sync(device: &Device) -> SyncReport {
    device.indexed_engine().0.sync().unwrap()
}

/// Two devices in sync on one note, through the indexed remote.
fn synced_note(body: &str) -> (tempfile::TempDir, Device, Device, crate::id::NoteId, String) {
    let (tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", body);
    indexed_sync(&a);
    indexed_sync(&b);
    let rel = note_rel(&id);
    (tmp, a, b, id, rel)
}

/// Rewrite the remote note the way a tool outside Syllepsis would: no fragment is updated.
fn edit_remote_outside_syllepsis(device: &Device, id: &crate::id::NoteId, body: &str) -> String {
    device.book.store.refresh().unwrap();
    let bytes = serialized_with_body(&device.book, id, body);
    std::fs::write(device.remote.join(note_rel(id)), &bytes).unwrap();
    bytes
}

fn save_body(device: &Device, id: &crate::id::NoteId, body: &str) -> Vec<u8> {
    device.book.store.refresh().unwrap();
    let mut note = device.book.store.read_note(id).unwrap();
    note.body = body.into();
    device.book.save_note(&note).unwrap();
    std::fs::read(note_file(&device.book, id)).unwrap()
}

fn synced_record(device: &Device, rel: &str) -> Option<crate::sync::SyncedFile> {
    SyncState::load(&device.book.root, LOCAL_FOLDER_ID)
        .unwrap()
        .get(rel)
        .cloned()
}

fn deferred_for_remote_change(report: &SyncReport, rel: &str) -> bool {
    report.deferred.contains(&DeferredSyncPath {
        path: rel.to_string(),
        reason: DeferralReason::RemoteChangedSinceListing,
    })
}

/// Files in the book root named after the note (the note itself plus any conflict copies).
fn files_named_after(device: &Device, id: &crate::id::NoteId) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(&device.book.root)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with(id.as_str()))
        .collect();
    names.sort();
    names
}

#[test]
fn stale_fragment_entry_is_pulled_not_skipped() {
    let (_tmp, _a, b, id, rel) = synced_note("original body");
    edit_remote_outside_syllepsis(&b, &id, "edited by an outside tool, longer");

    let report = indexed_sync(&b);

    assert!(report.pulled.contains(&rel), "{report:?}");
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &id), "edited by an outside tool, longer");
}

#[test]
fn stale_fragment_entry_with_a_local_edit_is_merged_not_pushed_over() {
    let (_tmp, _a, b, id, rel) = synced_note("original body");
    let outside = edit_remote_outside_syllepsis(&b, &id, "edited by an outside tool, longer");
    save_body(&b, &id, "local edit");

    let report = indexed_sync(&b);

    assert!(!report.pushed.contains(&rel), "{report:?}");
    assert!(report.conflicted.contains(&rel), "{report:?}");
    assert_eq!(
        std::fs::read_to_string(b.remote.join(&rel)).unwrap(),
        outside,
        "the outside edit stays live"
    );
    assert_eq!(
        note_bodies(&b),
        vec![
            "edited by an outside tool, longer".to_string(),
            "local edit".to_string()
        ]
    );
}

#[test]
fn clock_skewed_stale_entry_is_not_trusted() {
    let (_tmp, a, b, id, rel) = synced_note("original body");
    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let published: CloudIndexFragment = serde_json::from_slice(
        &std::fs::read(a.remote.join(fragment_path(actor.as_str(), actor.as_str()))).unwrap(),
    )
    .unwrap();
    let stale_entry = published.entries[&rel].clone();
    edit_remote_outside_syllepsis(&b, &id, "edited by an outside tool, longer");
    // A device whose clock runs a year ahead still claims the old revision and fingerprint.
    let skewed = IndexEntry {
        updated_at: Utc::now() + chrono::Duration::days(365),
        ..stale_entry
    };
    let skewed_fragment = CloudIndexFragment::new(
        b.book.metadata.book_id.clone(),
        "skewed-actor",
        "skewed-author",
        [(rel.clone(), skewed)].into_iter().collect(),
    );
    std::fs::write(
        b.remote
            .join(fragment_path("skewed-author", "skewed-actor")),
        serde_json::to_vec(&skewed_fragment).unwrap(),
    )
    .unwrap();

    let report = indexed_sync(&b);

    assert!(report.pulled.contains(&rel), "{report:?}");
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &id), "edited by an outside tool, longer");
}

#[test]
fn unreadable_and_foreign_fragments_are_reported() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "body");
    indexed_sync(&a);
    let index_dir = b.remote.join(CLOUD_INDEX_DIR);
    std::fs::write(index_dir.join("index-garbage-x.json"), b"{ not json").unwrap();
    let foreign = CloudIndexFragment::new("another-book", "y", "foreign", Default::default());
    std::fs::write(
        index_dir.join("index-foreign-y.json"),
        serde_json::to_vec(&foreign).unwrap(),
    )
    .unwrap();
    let schema_one = br#"{"schema_version":1,"book_id":"b","actor":"o","author":"old","updated_at":"2026-01-01T00:00:00Z","entries":{"a.md":{"revision":"r","updated_at":"2026-01-01T00:00:00Z","deleted":false}}}"#;
    std::fs::write(index_dir.join("index-old-o.json"), schema_one).unwrap();

    let report = indexed_sync(&b);

    let mut reported: Vec<&str> = report
        .unreadable_index_fragments
        .iter()
        .map(|unreadable| unreadable.path.as_str())
        .collect();
    reported.sort();
    assert_eq!(
        reported,
        vec![
            "_sync_index/index-foreign-y.json",
            "_sync_index/index-garbage-x.json",
            "_sync_index/index-old-o.json",
        ]
    );
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &id), "body", "the pass still syncs");
}

#[test]
fn an_unreadable_own_fragment_is_republished() {
    let (_tmp, _a, b, _id, _rel) = synced_note("body");
    let actor = actor_id_for(b.book.root.as_path()).unwrap();
    let own = b.remote.join(fragment_path(actor.as_str(), actor.as_str()));
    std::fs::write(&own, b"truncated").unwrap();

    let report = indexed_sync(&b);

    assert_eq!(report.unreadable_index_fragments.len(), 1, "{report:?}");
    serde_json::from_slice::<CloudIndexFragment>(&std::fs::read(&own).unwrap())
        .expect("the quiet pass rewrote this device's fragment");
}

#[test]
fn a_failed_publish_is_retried_on_the_next_pass() {
    let (_tmp, a, _b) = two_devices();
    let id = add_note(&a, "shared", "body");
    let provider = a.indexed_provider();
    provider.fail_next_publish();

    assert!(a.indexed_engine_over(provider).sync().is_err());
    let pending = SyncState::load(&a.book.root, LOCAL_FOLDER_ID).unwrap();
    assert!(pending.index_publish_pending, "the failure is remembered");
    assert!(!a.remote.join(CLOUD_INDEX_DIR).exists());

    let retry = indexed_sync(&a);

    assert!(retry.is_noop(), "nothing else to do: {retry:?}");
    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let fragment: CloudIndexFragment = serde_json::from_slice(
        &std::fs::read(a.remote.join(fragment_path(actor.as_str(), actor.as_str()))).unwrap(),
    )
    .unwrap();
    assert!(fragment.entries.contains_key(&note_rel(&id)));
    assert!(
        !SyncState::load(&a.book.root, LOCAL_FOLDER_ID)
            .unwrap()
            .index_publish_pending
    );
}

#[test]
fn remote_change_between_listing_and_push_defers_and_both_edits_survive() {
    let (_tmp, a, b, id, rel) = synced_note("original body");
    let local_edit = save_body(&b, &id, "local edit on B");
    let record_before = synced_record(&b, &rel);
    let concurrent = serialized_with_body(&a.book, &id, "concurrent edit from elsewhere, longer");
    let remote_note = b.remote.join(&rel);
    let provider = b.indexed_provider();
    let written_concurrently = concurrent.clone();
    provider.change_remote_before_put_of(rel.clone(), move || {
        std::fs::write(remote_note, written_concurrently).unwrap()
    });

    let report = b.indexed_engine_over(provider).sync().unwrap();

    assert!(deferred_for_remote_change(&report, &rel), "{report:?}");
    assert!(!report.pushed.contains(&rel), "{report:?}");
    assert_eq!(
        std::fs::read_to_string(b.remote.join(&rel)).unwrap(),
        concurrent
    );
    assert_eq!(std::fs::read(note_file(&b.book, &id)).unwrap(), local_edit);
    assert_eq!(synced_record(&b, &rel), record_before, "not marked synced");

    assert!(indexed_sync(&b).conflicted.contains(&rel));
    assert_converges(&a, &b, indexed_sync);
    assert_eq!(
        note_bodies(&a),
        vec![
            "concurrent edit from elsewhere, longer".to_string(),
            "local edit on B".to_string()
        ]
    );
}

#[test]
fn refused_merge_put_leaves_local_untouched_and_unmarked() {
    let (_tmp, a, b, id, rel) = synced_note("original body");
    save_body(&a, &id, "edit from A");
    indexed_sync(&a);
    let local_edit = save_body(&b, &id, "edit from B");
    let record_before = synced_record(&b, &rel);
    let files_before = files_named_after(&b, &id);
    let concurrent = serialized_with_body(&a.book, &id, "third edit, from elsewhere");
    let remote_note = b.remote.join(&rel);
    let provider = b.indexed_provider();
    let written_concurrently = concurrent.clone();
    provider.change_remote_before_put_of(rel.clone(), move || {
        std::fs::write(remote_note, written_concurrently).unwrap()
    });

    let report = b.indexed_engine_over(provider).sync().unwrap();

    assert!(deferred_for_remote_change(&report, &rel), "{report:?}");
    assert!(
        report.conflicted.is_empty() && report.merged.is_empty(),
        "{report:?}"
    );
    assert_eq!(std::fs::read(note_file(&b.book, &id)).unwrap(), local_edit);
    // Only the local variant's copy, written to disk before the refused put (redundant while
    // the edit is still live, and never a lost variant).
    let new_files: Vec<String> = files_named_after(&b, &id)
        .into_iter()
        .filter(|name| !files_before.contains(name))
        .collect();
    assert_eq!(new_files.len(), 1, "{new_files:?}");
    let copy = std::fs::read_to_string(b.book.root.join(&new_files[0])).unwrap();
    assert!(copy.ends_with("\n---\nedit from B\n"), "{copy}");
    assert_eq!(synced_record(&b, &rel), record_before, "not marked synced");
    assert_eq!(
        std::fs::read_to_string(b.remote.join(&rel)).unwrap(),
        concurrent
    );

    assert_converges(&a, &b, indexed_sync);
    assert_eq!(
        note_bodies(&b),
        vec![
            "edit from B".to_string(),
            "third edit, from elsewhere".to_string()
        ]
    );
}

/// B pushes a local edit while another writer lands on the remote right after B's put. With
/// receipts tied to B's bytes (folder) or carrying no fingerprint (Drive/Dropbox), the next pass
/// must not mistake the foreign version for B's: it pulls it, and the foreign edit survives.
fn foreign_write_right_after_our_put_survives(receipts_without_fingerprint: bool) {
    let (_tmp, a, b, id, rel) = synced_note("original body");
    save_body(&b, &id, "local edit on B");
    let foreign = serialized_with_body(&a.book, &id, "foreign edit landing after B's put, longer");
    let remote_note = b.remote.join(&rel);
    let provider = b.indexed_provider();
    if receipts_without_fingerprint {
        provider.return_receipts_without_fingerprint();
    }
    let written_after_put = foreign.clone();
    provider.change_remote_after_put_of(rel.clone(), move || {
        std::fs::write(remote_note, written_after_put).unwrap()
    });
    let pushing = b.indexed_engine_over(provider).sync().unwrap();
    assert!(pushing.pushed.contains(&rel), "{pushing:?}");

    let next = indexed_sync(&b);

    assert!(next.pulled.contains(&rel), "{next:?}");
    b.book.store.refresh().unwrap();
    assert_eq!(
        body_of(&b.book, &id),
        "foreign edit landing after B's put, longer"
    );
    assert_eq!(
        std::fs::read_to_string(b.remote.join(&rel)).unwrap(),
        foreign
    );
}

#[test]
fn foreign_write_right_after_a_folder_put_is_pulled_not_trusted() {
    foreign_write_right_after_our_put_survives(false);
}

#[test]
fn foreign_write_right_after_a_put_without_receipt_fingerprint_is_pulled() {
    foreign_write_right_after_our_put_survives(true);
}

#[test]
fn a_receipt_without_fingerprint_is_learned_by_the_next_pass_then_trusted() {
    let (_tmp, _a, b, id, rel) = synced_note("original body");
    save_body(&b, &id, "local edit on B");
    let provider = b.indexed_provider();
    provider.return_receipts_without_fingerprint();
    let pushing = b.indexed_engine_over(provider).sync().unwrap();
    assert!(pushing.pushed.contains(&rel), "{pushing:?}");
    let pushed_record = synced_record(&b, &rel).unwrap();
    assert_eq!(pushed_record.remote_fingerprint, None);

    let (engine, fetched) = b.indexed_engine();
    let learning = engine.sync().unwrap();
    assert!(
        learning.is_noop(),
        "learning marks nothing else: {learning:?}"
    );
    assert!(fetched.load(std::sync::atomic::Ordering::Relaxed) >= 1);
    let learned = synced_record(&b, &rel).unwrap();
    assert!(learned.remote_fingerprint.is_some());
    assert_eq!(learned.remote_revision, pushed_record.remote_revision);
    assert_eq!(learned.local_hash, pushed_record.local_hash);

    let (engine, fetched) = b.indexed_engine();
    assert!(engine.sync().unwrap().is_noop());
    assert_eq!(fetched.load(std::sync::atomic::Ordering::Relaxed), 0);
}

#[test]
fn tombstones_of_a_failed_publish_are_published_by_the_retry() {
    let (_tmp, a, _b, id, rel) = synced_note("to be deleted");
    a.book.delete_note(&id).unwrap();
    let provider = a.indexed_provider();
    provider.fail_next_publish();
    assert!(a.indexed_engine_over(provider).sync().is_err());
    let pending = SyncState::load(&a.book.root, LOCAL_FOLDER_ID).unwrap();
    assert!(
        pending.pending_index_tombstones.contains(&rel),
        "{pending:?}"
    );

    indexed_sync(&a);

    let actor = actor_id_for(a.book.root.as_path()).unwrap();
    let fragment: CloudIndexFragment = serde_json::from_slice(
        &std::fs::read(a.remote.join(fragment_path(actor.as_str(), actor.as_str()))).unwrap(),
    )
    .unwrap();
    assert!(fragment.entries[&rel].deleted, "{fragment:?}");
    assert!(SyncState::load(&a.book.root, LOCAL_FOLDER_ID)
        .unwrap()
        .pending_index_tombstones
        .is_empty());
}
