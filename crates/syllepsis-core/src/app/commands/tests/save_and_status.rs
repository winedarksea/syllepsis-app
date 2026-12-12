//! Note save (stale/baseline handling), workflow status, and pack-member modification flag.

use super::*;
use chrono::NaiveDate;

#[test]
fn workflow_status_update_preserves_note_content_and_stamps_missing_dates() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "task", None).unwrap();
    note.body = "do the careful thing".into();
    note.categories = vec!["work".into()];
    let note = update_note(&book, note).unwrap();

    let active =
        set_note_workflow_status(&book, &note.id, Some(NoteStatus::Active), "2026-06-30").unwrap();
    assert_eq!(active.body, "do the careful thing");
    assert_eq!(active.categories, vec!["work"]);
    assert_eq!(active.metadata.status, Some(NoteStatus::Active));
    assert_eq!(
        active.metadata.dates.started.unwrap().date,
        Some(NaiveDate::from_ymd_opt(2026, 6, 30).unwrap())
    );

    let done =
        set_note_workflow_status(&book, &note.id, Some(NoteStatus::Done), "2026-07-01").unwrap();
    assert_eq!(done.metadata.status, Some(NoteStatus::Done));
    assert_eq!(
        done.metadata.dates.started.unwrap().date,
        Some(NaiveDate::from_ymd_opt(2026, 6, 30).unwrap())
    );
    assert_eq!(
        done.metadata.dates.completed.unwrap().date,
        Some(NaiveDate::from_ymd_opt(2026, 7, 1).unwrap())
    );

    let cleared = set_note_workflow_status(&book, &note.id, None, "2026-07-02").unwrap();
    assert_eq!(cleared.metadata.status, None);
    assert!(cleared.metadata.dates.started.is_some());
    // Leaving Done reopens the task, so its completion date goes (the log lists only finished work).
    assert!(cleared.metadata.dates.completed.is_none());
}

#[test]
fn editing_a_pack_members_body_arms_the_locally_modified_flag() {
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "compost", None).unwrap();
    note.body = "v1 body".into();
    note.metadata.packs.packs.push("garden-pack".into());
    let note = update_note(&book, note).unwrap();
    assert!(!note.metadata.packs.locally_modified);

    // A body-changing edit to an existing pack member arms the flag, even though nothing in
    // this call path goes through the pack-import machinery directly.
    let mut edited = note.clone();
    edited.body = "my own notes".into();
    let edited = update_note(&book, edited).unwrap();
    assert!(edited.metadata.packs.locally_modified);

    // A metadata-only edit (body unchanged) must not arm it.
    let mut retitled = edited.clone();
    retitled.metadata.packs.locally_modified = false;
    retitled.title = "Compost (renamed)".into();
    let retitled = update_note(&book, retitled).unwrap();
    assert!(!retitled.metadata.packs.locally_modified);
}

#[test]
fn save_without_baseline_uses_legacy_overwrite_behavior() {
    // No `baseline_body` at all (older callers, plugin writes): blind overwrite, unchanged.
    let (_dir, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "n", None).unwrap();
    note.body = "first".into();
    let note = update_note(&book, note).unwrap();
    assert!(note.baseline_body.is_none());

    // Simulate disk moving on without going through this "editor"'s knowledge.
    let mut disk = note.clone();
    disk.body = "changed elsewhere".into();
    update_note(&book, disk).unwrap();

    // A save with no baseline still just overwrites, even though the stored body has moved on.
    let mut blind = note.clone();
    blind.body = "blind overwrite".into();
    let result = update_note(&book, blind).unwrap();
    assert_eq!(result.body, "blind overwrite");
}

#[test]
fn non_stale_save_keeps_body_and_refreshes_sidecar() {
    let (_dir, mut book) = book();
    book.config.sync.crdt_backend = crate::crdt::LWW_BACKEND.to_string();

    let mut note = create_note(&book, ObjectType::Note, "n", None).unwrap();
    note.body = "base".into();
    let note = update_note(&book, note).unwrap();

    let mut edit = note.clone();
    edit.baseline_body = Some(note.body.clone());
    edit.body = "edited normally".into();
    let result = update_note(&book, edit).unwrap();
    assert_eq!(result.body, "edited normally");

    // The sidecar reflects the saved body.
    let sidecar_path = crate::storage::layout::crdt_sidecar_path(
        &book.root,
        &crate::id::NoteId::parse(&result.id).unwrap(),
    );
    let backend = crate::crdt::select_crdt_backend(&book.config.sync);
    let actor = crate::sync::actor_id_for(&book.root).unwrap();
    let doc = backend
        .load_document(&actor, &std::fs::read(&sidecar_path).unwrap())
        .unwrap();
    assert_eq!(doc.text(), "edited normally");
}

#[test]
fn stale_save_with_lww_preserves_the_loser_as_a_commentary_proposal() {
    let (_dir, mut book) = book();
    book.config.sync.crdt_backend = crate::crdt::LWW_BACKEND.to_string();

    let mut note = create_note(&book, ObjectType::Note, "shared", None).unwrap();
    note.body = "base".into();
    let note = update_note(&book, note).unwrap();

    // Window 1 saves first, not stale (its baseline matches disk).
    let mut window1 = note.clone();
    window1.baseline_body = Some("base".into());
    window1.body = "disk edit".into();
    update_note(&book, window1).unwrap();

    // Window 2 still thinks the note reads "base" and saves its own edit.
    let mut window2 = note.clone();
    window2.baseline_body = Some("base".into());
    window2.body = "editor edit".into();
    let result = update_note(&book, window2).unwrap();

    // LWW can only keep one whole-body winner.
    assert!(result.body == "disk edit" || result.body == "editor edit");
    let loser = if result.body == "disk edit" {
        "editor edit"
    } else {
        "disk edit"
    };

    // Whichever lost is preserved as a commentary Proposal, never silently discarded.
    let commentaries = book.read_all_commentary_notes().unwrap();
    assert!(
        commentaries.iter().any(|c| c.body == loser),
        "expected a Proposal preserving {loser:?}, got {commentaries:?}"
    );
}

#[cfg(feature = "loro")]
#[test]
fn stale_save_with_loro_yields_both_edits_in_the_merged_body() {
    let (_dir, mut book) = book();
    book.config.sync.crdt_backend = crate::crdt::LORO_BACKEND.to_string();

    let mut note = create_note(&book, ObjectType::Note, "shared", None).unwrap();
    note.body = "base.".into();
    let note = update_note(&book, note).unwrap();

    // Window 1 saves first, not stale.
    let mut window1 = note.clone();
    window1.baseline_body = Some("base.".into());
    window1.body = "base. APPEND-1".into();
    update_note(&book, window1).unwrap();

    // Window 2 still thinks the note reads "base." and saves its own edit.
    let mut window2 = note.clone();
    window2.baseline_body = Some("base.".into());
    window2.body = "PREPEND-2 base.".into();
    let result = update_note(&book, window2).unwrap();

    assert!(
        result.body.contains("APPEND-1"),
        "kept window 1's edit: {:?}",
        result.body
    );
    assert!(
        result.body.contains("PREPEND-2"),
        "kept window 2's edit: {:?}",
        result.body
    );
    // No data was thrown away into a Proposal — Loro merged it inline.
    assert!(book.read_all_commentary_notes().unwrap().is_empty());
}
