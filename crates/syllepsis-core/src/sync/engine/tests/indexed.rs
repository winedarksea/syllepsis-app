//! Fragment-indexed (cloud index) sync: cheap quiet passes, tombstones, multi-device fragments.

use super::*;

#[test]
fn indexed_round_trip_pulls_only_what_changed() {
    // A publishes a note + its fragment; B learns the note's revision from the fragment and
    // fetches only the file it must pull — not every remote file just to fingerprint it.
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "kitchen", "breaker panel notes");

    let (a_engine, a_count) = a.indexed_engine();
    a_engine.sync().unwrap();
    assert_eq!(a_count.load(Relaxed), 0, "pushing device fetches nothing");

    let (b_engine, b_count) = b.indexed_engine();
    let report = b_engine.sync().unwrap();

    assert!(report.pulled.iter().any(|p| p.ends_with(".md")));
    // Only the pulled note is fetched; the identical _book.md is skipped via the index, never
    // downloaded to fingerprint it.
    assert_eq!(b_count.load(Relaxed), 1, "only the Pull target is fetched");
    b.book.store.refresh().unwrap();
    assert_eq!(body_of(&b.book, &id), "breaker panel notes");
    // The index fragment is the only non-markdown thing on the remote.
    assert!(b.remote.join(crate::sync::CLOUD_INDEX_DIR).exists());
    assert!(!b.remote.join("_crdt").exists());
}

#[test]
fn indexed_quiet_second_pass_fetches_nothing() {
    // The bandwidth win: once both devices are in sync, a subsequent pass downloads no bytes.
    let (_tmp, a, b) = two_devices();
    add_note(&a, "n", "content");
    a.indexed_engine().0.sync().unwrap();
    b.indexed_engine().0.sync().unwrap();

    let (b_engine, b_count) = b.indexed_engine();
    let report = b_engine.sync().unwrap();
    assert!(report.is_noop(), "quiet pass changes nothing");
    assert_eq!(
        b_count.load(Relaxed),
        0,
        "quiet pass fetches no file bodies"
    );
}

#[test]
fn indexed_fragments_from_two_devices_merge_for_a_third_reader() {
    // A and B each create a different note and publish their own fragment (no overwrite race).
    // A third reader sees both notes' revisions from the merged index without hashing them.
    let tmp = tempfile::tempdir().unwrap();
    let remote = tmp.path().join("remote");
    let a_book = Book::create(tmp.path().join("device-a"), "Shared").unwrap();
    let book_id = a_book.metadata.book_id.clone();
    let mut b_book = Book::create(tmp.path().join("device-b"), "Shared").unwrap();
    b_book.metadata.book_id = book_id.clone();
    b_book.save_metadata().unwrap();
    let mut c_book = Book::create(tmp.path().join("device-c"), "Shared").unwrap();
    c_book.metadata.book_id = book_id;
    c_book.save_metadata().unwrap();
    let cfg = SyncConfig {
        crdt_backend: crate::crdt::LWW_BACKEND.to_string(),
        ..SyncConfig::default()
    };
    let a = Device {
        book: a_book,
        remote: remote.clone(),
        cfg: cfg.clone(),
    };
    let b = Device {
        book: b_book,
        remote: remote.clone(),
        cfg: cfg.clone(),
    };
    let c = Device {
        book: c_book,
        remote,
        cfg,
    };

    let id_a = add_note(&a, "from-a", "alpha body");
    let id_b = add_note(&b, "from-b", "beta body");
    a.indexed_engine().0.sync().unwrap();
    b.indexed_engine().0.sync().unwrap();

    // Two independent fragments exist; neither clobbered the other.
    let fragments = std::fs::read_dir(a.remote.join(crate::sync::CLOUD_INDEX_DIR))
        .unwrap()
        .count();
    assert_eq!(fragments, 2, "each device wrote its own fragment");

    let (c_engine, c_count) = c.indexed_engine();
    c_engine.sync().unwrap();
    c.book.store.refresh().unwrap();
    assert_eq!(body_of(&c.book, &id_a), "alpha body");
    assert_eq!(body_of(&c.book, &id_b), "beta body");
    // Two notes pulled; nothing hashed via the fallback (revisions all came from the index).
    assert_eq!(
        c_count.load(Relaxed),
        2,
        "only the two pulled notes are fetched"
    );
}

#[test]
fn indexed_tombstone_delete_propagates() {
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "doomed", "to be deleted");
    a.indexed_engine().0.sync().unwrap();
    b.indexed_engine().0.sync().unwrap();
    b.book.store.refresh().unwrap();
    assert!(b.book.store.read_note(&id).is_ok());

    // A deletes the note and syncs: the remote file is removed and a tombstone is published.
    a.book.delete_note(&id).unwrap();
    let del = a.indexed_engine().0.sync().unwrap();
    assert!(del.deleted_remote.iter().any(|p| p.ends_with(".md")));

    let report = b.indexed_engine().0.sync().unwrap();
    assert!(
        report.deleted_local.iter().any(|p| p.ends_with(".md")),
        "the delete propagates to device B"
    );
}

#[test]
fn indexed_pre_index_books_fall_back_then_go_cheap() {
    // Remote files written by a pre-index client (no fragments): the first list() hashes them,
    // then this device publishes a fragment, so the next pass is cheap.
    let (_tmp, a, b) = two_devices();
    add_note(&a, "legacy", "pre-existing");
    // Push with the plain folder provider so no fragment is written (simulates an old client).
    a.human_readable_engine().sync().unwrap();
    assert!(!a.remote.join(crate::sync::CLOUD_INDEX_DIR).exists());

    let (b_engine, b_count) = b.indexed_engine();
    b_engine.sync().unwrap();
    // First pass had to hash the unindexed remote files (fallback fired at least once).
    assert!(
        b_count.load(Relaxed) >= 1,
        "first pass hashes unindexed files"
    );

    // Files that already matched were recorded without a fingerprint (the pricing download does
    // not bind the listed one), so the second pass downloads them once more and learns it.
    assert!(b.indexed_engine().0.sync().unwrap().is_noop());

    let (b_engine3, b_count3) = b.indexed_engine();
    assert!(b_engine3.sync().unwrap().is_noop());
    assert_eq!(
        b_count3.load(Relaxed),
        0,
        "the next pass is cheap once the fragment carries every fingerprint"
    );
}

#[test]
fn indexed_merge_fetches_the_remote_note_body_once() {
    // Both devices edited the same note, so the pass must merge — which needs the remote note's
    // body. That body used to be downloaded twice (once by `merge_note` to rule out an
    // unparseable/locked remote, then again when folding it in); the parsed copy is now reused,
    // so the merge costs exactly one fetch. (With no remote sidecar to merge through, B's body is
    // kept as a conflict copy, so the path reports as conflicted.)
    let (_tmp, a, b) = two_devices();
    let id = add_note(&a, "shared", "base");
    a.indexed_engine().0.sync().unwrap();
    b.indexed_engine().0.sync().unwrap();
    b.book.store.refresh().unwrap();

    let mut edit_a = a.book.store.read_note(&id).unwrap();
    edit_a.body = "edit from A".into();
    a.book.save_note(&edit_a).unwrap();
    let mut edit_b = b.book.store.read_note(&id).unwrap();
    edit_b.body = "edit from B".into();
    b.book.save_note(&edit_b).unwrap();
    a.indexed_engine().0.sync().unwrap();

    let (b_engine, b_count) = b.indexed_engine();
    let report = b_engine.sync().unwrap();

    assert!(
        report.conflicted.iter().any(|path| path.ends_with(".md")),
        "both sides changed the note's body, so it must go through the merge: {report:?}"
    );
    // Everything else on the remote is unchanged and priced from the index, so this count is the
    // merge's fetches alone: 1 now, 2 before the optimization.
    assert_eq!(
        b_count.load(Relaxed),
        1,
        "a note merge fetches the remote note body exactly once"
    );
}

/// This device's one published index fragment, parsed. Every publish restamps `updated_at`, so
/// comparing that stamp across two passes is exactly "was a fragment uploaded?".
fn only_published_fragment(remote: &Path) -> crate::sync::CloudIndexFragment {
    let mut fragments: Vec<PathBuf> = std::fs::read_dir(remote.join(crate::sync::CLOUD_INDEX_DIR))
        .unwrap()
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    assert_eq!(fragments.len(), 1, "one device, one fragment");
    serde_json::from_slice(&std::fs::read(fragments.pop().unwrap()).unwrap()).unwrap()
}

#[test]
fn indexed_quiet_pass_does_not_republish_an_unchanged_index() {
    // Auto-sync runs on a timer, so a book nobody touched must cost the remote nothing at all —
    // not even a fragment whose only difference is a fresh `updated_at`.
    let (_tmp, a, _b) = two_devices();
    add_note(&a, "n", "content");
    a.indexed_engine().0.sync().unwrap();
    let published_after_push = only_published_fragment(&a.remote);

    let quiet = a.indexed_engine().0.sync().unwrap();
    assert!(quiet.is_noop(), "nothing changed on either side");
    assert_eq!(
        only_published_fragment(&a.remote).updated_at,
        published_after_push.updated_at,
        "a quiet pass must not upload an index fragment"
    );

    // A genuinely changed entry set still publishes, and the new fragment covers the new note.
    let second = add_note(&a, "second", "more content");
    let changed = a.indexed_engine().0.sync().unwrap();
    assert!(changed
        .pushed
        .iter()
        .any(|path| path.contains(second.as_str())));
    let published_after_change = only_published_fragment(&a.remote);
    assert!(
        published_after_change.updated_at > published_after_push.updated_at,
        "a changed entry set must publish"
    );
    assert!(
        published_after_change
            .entries
            .keys()
            .any(|path| path.contains(second.as_str())),
        "the republished fragment carries the new note: {:?}",
        published_after_change.entries.keys().collect::<Vec<_>>()
    );
    // ...and settling back down leaves that fragment alone again.
    assert!(a.indexed_engine().0.sync().unwrap().is_noop());
    assert_eq!(
        only_published_fragment(&a.remote).updated_at,
        published_after_change.updated_at
    );
}
