//! Revision naming round-trips and the three-way whole-note decision.

use super::*;

const NOTES_PREFIX: &str = "syllepsis-sync/books/b/notes/";
const ULID: &str = "01hzzzzzzzzzzzzzzzzzzzzzzz";

fn revision(sha: &str, parent: Option<&str>, pin_locked: bool) -> WholeNoteRevision {
    let path = whole_note_revision_path("b", ULID, &ActorId::new("actor"), pin_locked, sha, parent);
    group_whole_note_revisions(NOTES_PREFIX, entries([path]))
        .remove(ULID)
        .unwrap()
        .head()
        .unwrap()
        .clone()
}

fn entries<const N: usize>(paths: [String; N]) -> Vec<ManagedObjectEntry> {
    paths
        .into_iter()
        .map(|path| ManagedObjectEntry { path, size: 0 })
        .collect()
}

fn history(revisions: &[WholeNoteRevision]) -> WholeNoteHistory {
    let mut history = WholeNoteHistory::default();
    for revision in revisions {
        history.push(revision.clone());
    }
    history
}

fn local(sha: &str, pin_locked: bool) -> LocalWholeNote {
    LocalWholeNote {
        file_sha256: sha.to_string(),
        pin_locked,
    }
}

#[test]
fn revision_path_round_trips_hash_parent_and_lock_state() {
    let parsed = revision("aaaa", Some("bbbb"), true);
    assert_eq!(parsed.file_sha256, "aaaa");
    assert_eq!(parsed.parent_sha256.as_deref(), Some("bbbb"));
    assert!(parsed.pin_locked);
    let root = revision("cccc", None, false);
    assert_eq!(root.parent_sha256, None);
    assert!(!root.pin_locked);
}

#[test]
fn patches_snapshots_and_malformed_names_are_not_revisions() {
    let grouped = group_whole_note_revisions(
        NOTES_PREFIX,
        entries([
            format!("{NOTES_PREFIX}{ULID}/patches/1_actor.loro_patch"),
            format!("{NOTES_PREFIX}{ULID}/snapshots/1.loro_snapshot"),
            format!("{NOTES_PREFIX}{ULID}/whole/not-a-revision.md"),
        ]),
    );
    assert!(grouped.is_empty());
}

#[test]
fn descent_follows_parent_links_through_intermediate_revisions() {
    let history = history(&[
        revision("a", None, true),
        revision("b", Some("a"), true),
        revision("c", Some("b"), true),
    ]);
    assert!(history.descends_from("c", "a"));
    assert!(!history.descends_from("a", "c"));
}

#[test]
fn remote_only_locked_head_is_adopted_and_plain_head_left_to_loro() {
    let locked = history(&[revision("a", None, true)]);
    assert_eq!(
        decide_whole_note_exchange(None, Some(&locked), None),
        WholeNoteDecision::AdoptHead
    );
    let plain = history(&[revision("a", None, false)]);
    assert_eq!(
        decide_whole_note_exchange(None, Some(&plain), None),
        WholeNoteDecision::NotEngaged
    );
}

#[test]
fn local_only_locked_note_is_uploaded_without_parent() {
    assert_eq!(
        decide_whole_note_exchange(Some(&local("a", true)), None, None),
        WholeNoteDecision::UploadLocal {
            parent_sha256: None
        }
    );
    assert_eq!(
        decide_whole_note_exchange(Some(&local("a", false)), None, None),
        WholeNoteDecision::NotEngaged
    );
}

#[test]
fn fast_forward_in_either_direction() {
    let history = history(&[revision("a", None, true), revision("b", Some("a"), true)]);
    assert_eq!(
        decide_whole_note_exchange(Some(&local("a", true)), Some(&history), Some("a")),
        WholeNoteDecision::AdoptHead
    );
    assert_eq!(
        decide_whole_note_exchange(Some(&local("c", true)), Some(&history), Some("b")),
        WholeNoteDecision::UploadLocal {
            parent_sha256: Some("b".into())
        }
    );
    assert_eq!(
        decide_whole_note_exchange(Some(&local("b", true)), Some(&history), Some("a")),
        WholeNoteDecision::InSync
    );
}

#[test]
fn both_changed_or_concurrent_head_is_a_conflict() {
    let both_from_root = history(&[revision("a", None, true), revision("b", Some("a"), true)]);
    assert_eq!(
        decide_whole_note_exchange(Some(&local("c", true)), Some(&both_from_root), Some("a")),
        WholeNoteDecision::Conflict
    );
    // Local "c" was uploaded, then a concurrent sibling "d" (also from "a") became head.
    let siblings = history(&[
        revision("a", None, true),
        revision("c", Some("a"), true),
        revision("d", Some("a"), true),
    ]);
    assert_eq!(
        decide_whole_note_exchange(Some(&local("c", true)), Some(&siblings), Some("c")),
        WholeNoteDecision::Conflict
    );
}

#[test]
fn missing_base_recovers_from_cloud_history_or_conflicts() {
    let history = history(&[revision("a", None, true), revision("b", Some("a"), true)]);
    assert_eq!(
        decide_whole_note_exchange(Some(&local("a", true)), Some(&history), None),
        WholeNoteDecision::AdoptHead
    );
    assert_eq!(
        decide_whole_note_exchange(Some(&local("z", true)), Some(&history), None),
        WholeNoteDecision::Conflict
    );
}

#[test]
fn both_plain_is_left_to_loro() {
    let history = history(&[revision("a", None, false)]);
    assert_eq!(
        decide_whole_note_exchange(Some(&local("z", false)), Some(&history), Some("y")),
        WholeNoteDecision::NotEngaged
    );
}
