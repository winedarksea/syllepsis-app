use super::*;
use crate::app::commands::create_note;
use crate::app::commentary::{create_commentary, list_commentary};
use crate::model::{Category, ObjectType};
use crate::sync::AssetRegistry;

mod confirmation_delay;
mod image_object_deletion;
mod lock_downgrade;
mod purge_and_category;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

#[test]
fn private_note_drops_out_of_default_listings() {
    let (_d, book) = book();
    let note = create_note(&book, ObjectType::Note, "secret", None).unwrap();
    assert_eq!(crate::app::commands::list_notes(&book).unwrap().len(), 1);

    set_note_private(&book, &note.id, true).unwrap();
    // The preset turns on all three capabilities.
    let stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    assert!(stored.metadata.lifecycle.hidden);
    assert!(stored.metadata.lifecycle.exclude_from_search);
    assert!(stored.metadata.lifecycle.exclude_from_publish);
    assert!(
        crate::app::commands::list_notes(&book).unwrap().is_empty(),
        "private notes are hidden from default views"
    );
    // Still directly fetchable (the editor can open it).
    assert!(crate::app::commands::get_note(&book, &note.id).is_ok());
}

#[test]
fn granular_hidden_only_keeps_note_searchable_and_publishable() {
    let (_d, book) = book();
    let note = create_note(&book, ObjectType::Note, "tucked away", None).unwrap();

    set_note_hidden(&book, &note.id, true).unwrap();
    let stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    assert!(stored.metadata.lifecycle.hidden);
    assert!(!stored.metadata.lifecycle.exclude_from_search);
    assert!(!stored.metadata.lifecycle.exclude_from_publish);
    // Hidden drops it from default listings...
    assert!(crate::app::commands::list_notes(&book).unwrap().is_empty());
    // ...but it is neither search-excluded nor publish-excluded.
    assert!(!stored.metadata.is_searchable()); // hidden ⇒ not searchable by default
}

#[test]
fn granular_exclude_from_search_leaves_note_visible() {
    let (_d, book) = book();
    let note = create_note(&book, ObjectType::Note, "visible but unsearchable", None).unwrap();

    set_note_exclude_from_search(&book, &note.id, true).unwrap();
    let stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    assert!(!stored.metadata.lifecycle.hidden);
    assert!(stored.metadata.lifecycle.exclude_from_search);
    // Still shown in default views, but not searchable.
    assert_eq!(crate::app::commands::list_notes(&book).unwrap().len(), 1);
    assert!(stored.metadata.is_visible_in_default_views());
    assert!(!stored.metadata.is_searchable());
}

#[test]
fn deletion_is_delayed_then_purged() {
    let (_d, book) = book();
    let note = create_note(&book, ObjectType::Note, "doomed", None).unwrap();

    // Marking for deletion keeps the file but hides it.
    request_deletion(&book, &note.id).unwrap();
    assert!(crate::app::commands::list_notes(&book).unwrap().is_empty());
    assert!(crate::app::commands::get_note(&book, &note.id).is_ok());

    // A purge run before the delay elapses removes nothing.
    let just_after = Utc::now() + Duration::hours(1);
    assert!(purge_expired(&book, just_after).unwrap().purged.is_empty());

    // A purge run past the configured delay removes it for good.
    let past_delay =
        Utc::now() + Duration::days(book.config.cleanup.deletion_delay_days as i64 + 1);
    let purged = purge_expired(&book, past_delay).unwrap().purged;
    assert_eq!(purged, vec![note.id.clone()]);
    assert!(crate::app::commands::get_note(&book, &note.id).is_err());
}

#[test]
fn purge_expired_survives_a_corrupt_note() {
    let (_d, book) = book();
    let doomed = create_note(&book, ObjectType::Note, "doomed", None).unwrap();
    request_deletion(&book, &doomed.id).unwrap();

    // A sibling note with hand-corrupted frontmatter must not take the purge pass down.
    let corrupt = create_note(&book, ObjectType::Note, "corrupt", None).unwrap();
    let corrupt_id = NoteId::parse(&corrupt.id).unwrap();
    let corrupt_path = book
        .root
        .join(crate::storage::layout::note_filename(&corrupt_id));
    std::fs::write(&corrupt_path, "---\nid: not valid frontmatter [\n---\nbody").unwrap();
    book.store.refresh().unwrap();

    let past_delay =
        Utc::now() + Duration::days(book.config.cleanup.deletion_delay_days as i64 + 1);
    let purged = purge_expired(&book, past_delay).unwrap().purged;
    assert_eq!(purged, vec![doomed.id.clone()]);
    // The corrupt file is left completely untouched on disk.
    assert_eq!(
        std::fs::read_to_string(&corrupt_path).unwrap(),
        "---\nid: not valid frontmatter [\n---\nbody"
    );
}

#[test]
fn restore_cancels_a_pending_deletion() {
    let (_d, book) = book();
    let note = create_note(&book, ObjectType::Note, "saved", None).unwrap();
    request_deletion(&book, &note.id).unwrap();
    restore_note(&book, &note.id).unwrap();

    let past_delay = Utc::now() + Duration::days(3650);
    assert!(purge_expired(&book, past_delay).unwrap().purged.is_empty());
    assert_eq!(crate::app::commands::list_notes(&book).unwrap().len(), 1);
}

#[test]
fn restore_note_restores_open_and_pinned_parent_commentary() {
    let (_d, book) = book();
    let note = create_note(&book, ObjectType::Note, "saved", None).unwrap();
    let open = create_commentary(
        &book,
        &note.id,
        crate::model::CommentaryKind::Comment,
        "open",
    )
    .unwrap();
    let pinned = create_commentary(
        &book,
        &note.id,
        crate::model::CommentaryKind::Comment,
        "pinned",
    )
    .unwrap();
    crate::app::commentary::pin_commentary(&book, &pinned.id).unwrap();

    request_deletion(&book, &note.id).unwrap();
    assert!(list_commentary(&book, &note.id, false).unwrap().is_empty());

    restore_note(&book, &note.id).unwrap();

    let restored = list_commentary(&book, &note.id, false).unwrap();
    assert_eq!(restored.len(), 2);
    assert!(restored.iter().any(|item| item.id == open.id));
    assert!(restored.iter().any(|item| item.id == pinned.id));
}

#[test]
fn vanishing_note_self_destructs_at_its_time() {
    let (_d, book) = book();
    let mut note = create_note(&book, ObjectType::Note, "ephemeral", None).unwrap();
    let mut stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    stored.metadata.lifecycle.vanish_at = Some(Utc::now() + Duration::hours(2));
    book.save_note(&stored).unwrap();
    note.id = stored.id.to_string();

    assert!(purge_expired(&book, Utc::now()).unwrap().purged.is_empty());
    let after = Utc::now() + Duration::hours(3);
    assert_eq!(purge_expired(&book, after).unwrap().purged.len(), 1);
}

#[test]
fn purge_expired_deletes_parent_commentary_for_vanishing_note() {
    let (_d, book) = book();
    let note = create_note(&book, ObjectType::Note, "ephemeral", None).unwrap();
    create_commentary(
        &book,
        &note.id,
        crate::model::CommentaryKind::Comment,
        "linked",
    )
    .unwrap();
    let mut stored = book
        .store
        .read_note(&NoteId::parse(&note.id).unwrap())
        .unwrap();
    stored.metadata.lifecycle.vanish_at = Some(Utc::now() + Duration::hours(1));
    book.save_note(&stored).unwrap();

    let after = Utc::now() + Duration::hours(2);
    let purged = purge_expired(&book, after).unwrap().purged;

    assert_eq!(purged, vec![note.id.clone()]);
    assert!(book.read_all_commentary_notes().unwrap().is_empty());
}

#[test]
fn picture_delete_removes_note_asset_and_uuid_sidecar_immediately() {
    let (directory, book) = book();
    let source = directory.path().join("photo.png");
    image::DynamicImage::new_rgb8(3, 2)
        .save_with_format(&source, image::ImageFormat::Png)
        .unwrap();
    let imported =
        crate::app::image_assets::import_image_object(&book, source.to_str().unwrap(), None)
            .unwrap();
    let asset = imported.asset.as_ref().unwrap();
    let relative_path = AssetRegistry::scan(&book.root)
        .unwrap()
        .resolve(&asset.uuid)
        .unwrap()
        .to_string();
    let asset_path = book.root.join(&relative_path);
    let sidecar_path = asset_path.with_file_name(format!(
        "{}.uuid",
        asset_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap()
    ));
    assert!(asset_path.exists());
    assert!(sidecar_path.exists());

    delete_image_object_now(&book, &imported.id).unwrap();

    assert!(crate::app::commands::get_note(&book, &imported.id).is_err());
    assert!(!asset_path.exists());
    assert!(!sidecar_path.exists());
}

#[test]
fn delete_image_object_now_deletes_parent_commentary() {
    let (_directory, book) = book();
    let drawing = crate::app::image_assets::create_drawing_object(&book, "sketch").unwrap();
    create_commentary(
        &book,
        &drawing.id,
        crate::model::CommentaryKind::Comment,
        "linked",
    )
    .unwrap();

    delete_image_object_now(&book, &drawing.id).unwrap();

    assert!(crate::app::commands::get_note(&book, &drawing.id).is_err());
    assert!(book.read_all_commentary_notes().unwrap().is_empty());
}

#[test]
fn policy_overview_collects_every_restriction() {
    let (_d, book) = book();
    let p = create_note(&book, ObjectType::Note, "private one", None).unwrap();
    set_note_private(&book, &p.id, true).unwrap();
    let l = create_note(&book, ObjectType::Note, "locked one", None).unwrap();
    set_note_lock(&book, &l.id, LockMode::UnlockDelay).unwrap();
    let d = create_note(&book, ObjectType::Note, "trashed one", None).unwrap();
    request_deletion(&book, &d.id).unwrap();

    let mut secret_cat = Category::new("secret");
    secret_cat.hidden = true;
    secret_cat.exclude_from_search = true;
    secret_cat.exclude_from_publish = true;
    book.store.write_category(&secret_cat).unwrap();
    let mut vault_cat = Category::new("vault");
    vault_cat.hide_tagged_notes = true;
    book.store.write_category(&vault_cat).unwrap();

    let overview = policy_overview(&book).unwrap();
    // The `private` preset sets all three note capabilities, so the note appears in each list.
    assert_eq!(overview.hidden_notes.len(), 1);
    assert_eq!(overview.search_excluded_notes.len(), 1);
    assert_eq!(overview.publish_excluded_notes.len(), 1);
    assert_eq!(overview.locked_notes[0].mode, LockMode::UnlockDelay);
    assert_eq!(overview.pending_deletion.len(), 1);
    assert!(overview.pending_deletion[0].purge_at > overview.pending_deletion[0].marked_at);
    assert_eq!(overview.hidden_categories, vec!["secret".to_string()]);
    assert_eq!(overview.notes_hidden_categories, vec!["vault".to_string()]);
    assert_eq!(
        overview.search_excluded_categories,
        vec!["secret".to_string()]
    );
    assert_eq!(
        overview.publish_excluded_categories,
        vec!["secret".to_string()]
    );
}

#[test]
fn category_private_preset_persists_all_capabilities() {
    let (_d, book) = book();
    book.store.write_category(&Category::new("rooms")).unwrap();
    set_category_private(&book, "rooms", true).unwrap();
    let stored = book.store.read_category("rooms").unwrap();
    assert!(stored.hidden);
    assert!(stored.hide_tagged_notes);
    assert!(stored.exclude_from_search);
    assert!(stored.exclude_from_publish);
}

#[test]
fn category_granular_publish_exclusion_persists() {
    let (_d, book) = book();
    book.store.write_category(&Category::new("drafts")).unwrap();
    set_category_exclude_from_publish(&book, "drafts", true).unwrap();
    let stored = book.store.read_category("drafts").unwrap();
    assert!(!stored.hidden);
    assert!(!stored.exclude_from_search);
    assert!(stored.exclude_from_publish);
}

#[test]
fn unlock_delay_gate_blocks_then_allows_after_the_window() {
    let cfg = crate::config::PrivacyConfig::default(); // 24h
    let proposed = Utc::now();
    // Immediately after proposing: blocked with a future eligibility time.
    match evaluate_merge_gate(LockMode::UnlockDelay, proposed, false, &cfg, proposed) {
        MergeGate::WaitUntil(when) => assert!(when > proposed),
        other => panic!("expected WaitUntil, got {other:?}"),
    }
    // After the delay: allowed.
    let later = proposed + Duration::hours(cfg.unlock_delay_hours as i64 + 1);
    assert_eq!(
        evaluate_merge_gate(LockMode::UnlockDelay, proposed, false, &cfg, later),
        MergeGate::Allowed
    );
}

#[test]
fn fact_check_gate_requires_a_passing_check() {
    let cfg = crate::config::PrivacyConfig::default();
    let now = Utc::now();
    assert_eq!(
        evaluate_merge_gate(LockMode::FactCheckGate, now, false, &cfg, now),
        MergeGate::NeedsFactCheck
    );
    assert_eq!(
        evaluate_merge_gate(LockMode::FactCheckGate, now, true, &cfg, now),
        MergeGate::Allowed
    );
}

#[test]
fn unlocked_note_is_always_allowed() {
    let cfg = crate::config::PrivacyConfig::default();
    let now = Utc::now();
    assert_eq!(
        evaluate_merge_gate(LockMode::None, now, false, &cfg, now),
        MergeGate::Allowed
    );
}
