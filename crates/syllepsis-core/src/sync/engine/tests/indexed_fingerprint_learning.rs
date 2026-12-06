//! Receipts that carry no fingerprint (Drive, Dropbox, the local folder) and the later pass that
//! learns it: a foreign version must never be bound to this device's revision, so a foreign edit
//! is always pulled, never skipped.

use super::indexed_preconditions::{indexed_sync, save_body, synced_note, synced_record};
use super::*;
use crate::sync::folder_remote_files::folder_file_fingerprint;
use std::sync::atomic::Ordering::Relaxed;

/// With receipts tied to B's bytes (OneDrive) or carrying none (Drive, Dropbox, plain folder),
/// a write landing right after B's put is never mistaken for B's version.
fn foreign_write_right_after_our_put_is_pulled(receipts_without_fingerprint: bool) {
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
fn foreign_write_right_after_a_put_with_receipt_fingerprint_is_pulled() {
    foreign_write_right_after_our_put_is_pulled(false);
}

#[test]
fn foreign_write_right_after_a_put_without_receipt_fingerprint_is_pulled() {
    foreign_write_right_after_our_put_is_pulled(true);
}

/// Save a local edit on B and push it through a remote whose receipts carry no fingerprint.
fn push_without_receipt_fingerprint(b: &Device, id: &crate::id::NoteId, rel: &str) -> Vec<u8> {
    let ours = save_body(b, id, "local edit on B");
    let provider = b.indexed_provider();
    provider.return_receipts_without_fingerprint();
    let pushing = b.indexed_engine_over(provider).sync().unwrap();
    assert!(pushing.pushed.iter().any(|path| path == rel), "{pushing:?}");
    assert_eq!(synced_record(b, rel).unwrap().remote_fingerprint, None);
    ours
}

#[test]
fn a_receipt_without_fingerprint_is_learned_by_the_next_pass_then_trusted() {
    let (_tmp, _a, b, id, rel) = synced_note("original body");
    push_without_receipt_fingerprint(&b, &id, &rel);
    let pushed_record = synced_record(&b, &rel).unwrap();

    let (engine, fetched) = b.indexed_engine();
    let learning = engine.sync().unwrap();
    assert!(
        learning.is_noop(),
        "learning marks nothing else: {learning:?}"
    );
    assert!(fetched.load(Relaxed) >= 1);
    let learned = synced_record(&b, &rel).unwrap();
    assert!(learned.remote_fingerprint.is_some());
    assert_eq!(learned.remote_revision, pushed_record.remote_revision);
    assert_eq!(learned.local_hash, pushed_record.local_hash);

    let (engine, fetched) = b.indexed_engine();
    assert!(engine.sync().unwrap().is_noop());
    assert_eq!(fetched.load(Relaxed), 0);
}

/// The listing sees a foreign version, but the file reverts to B's bytes before the pricing
/// download: the download hashes to B's revision while the listed fingerprint is the foreign
/// version's. The stat after the download disagrees with the listing, so nothing is learned.
#[test]
fn a_change_between_listing_and_download_is_not_learned() {
    let (_tmp, a, b, id, rel) = synced_note("original body");
    let ours = push_without_receipt_fingerprint(&b, &id, &rel);
    let remote_note = b.remote.join(&rel);
    std::fs::write(
        &remote_note,
        serialized_with_body(&a.book, &id, "foreign edit, listed but never downloaded"),
    )
    .unwrap();
    let provider = b.indexed_provider();
    let reverted_note = remote_note.clone();
    provider.change_remote_before_listing_download_of(rel.clone(), move || {
        std::fs::write(reverted_note, ours).unwrap()
    });

    b.indexed_engine_over(provider).sync().unwrap();

    assert_eq!(
        synced_record(&b, &rel).unwrap().remote_fingerprint,
        None,
        "the foreign version's fingerprint must not be bound to B's revision"
    );
    // The next pass sees one consistent version and learns its fingerprint.
    indexed_sync(&b);
    assert_eq!(
        synced_record(&b, &rel).unwrap().remote_fingerprint,
        folder_file_fingerprint(&remote_note).unwrap()
    );
}
