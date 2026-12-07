//! The watcher keeps the open book's live config in line with `_config.yaml` by revision.

use std::sync::atomic::AtomicBool;

use syllepsis_core::storage::{config_revision_for_bytes, layout, Book};

use super::tests::{batch, book_root, state_with_open_book};
use super::*;
use crate::commands::config_dto::BookConfigDto;

fn apply_config_batch(state: &AppState, root: &Path) -> Option<NotesChangedExternallyPayload> {
    apply_external_changes(
        state,
        root,
        &batch(&[layout::CONFIG_FILE]),
        &AtomicBool::new(false),
    )
}

#[test]
fn an_external_config_edit_reloads_the_live_config_and_its_revision() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let root = book_root(&state);
    let revision_before = lock_book(&state.book)
        .as_ref()
        .unwrap()
        .config_revision()
        .to_string();
    let config_path = layout::config_path(&root);
    let edited = std::fs::read_to_string(&config_path).unwrap().replacen(
        "result_limit: ",
        "result_limit: 4",
        1,
    );
    std::fs::write(&config_path, &edited).unwrap();

    let payload = apply_external_changes(
        &state,
        &root,
        &batch(&[layout::CONFIG_FILE]),
        &AtomicBool::new(false),
    )
    .unwrap();

    assert!(payload.book_wide && payload.config_changed);
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    assert_ne!(book.config_revision(), revision_before);
    assert_eq!(
        book.config_revision(),
        config_revision_for_bytes(Some(edited.as_bytes()))
    );
    let edited_limit = Book::open(&root).unwrap().config.search.result_limit;
    assert_eq!(book.config.search.result_limit, edited_limit);
}

#[test]
fn reverting_the_config_to_the_apps_own_bytes_after_an_adopted_external_edit_reloads_it() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let root = book_root(&state);
    let config_path = layout::config_path(&root);
    {
        let mut guard = lock_book(&state.book);
        let book = guard.as_mut().unwrap();
        let revision = book.config_revision().to_string();
        book.update_config_if_unchanged(&revision, |config| config.search.result_limit = 33)
            .unwrap();
    }
    let own_bytes = std::fs::read(&config_path).unwrap();
    assert_eq!(
        apply_config_batch(&state, &root),
        None,
        "the app's own save is not a change"
    );

    let own_text = String::from_utf8(own_bytes.clone()).unwrap();
    std::fs::write(
        &config_path,
        own_text.replacen("result_limit: 33", "result_limit: 45", 1),
    )
    .unwrap();
    assert!(apply_config_batch(&state, &root).unwrap().config_changed);
    assert_eq!(
        lock_book(&state.book)
            .as_ref()
            .unwrap()
            .config
            .search
            .result_limit,
        45
    );

    // The file now holds the app's last write again, which the own-write ledger recognises.
    std::fs::write(&config_path, &own_bytes).unwrap();
    let payload = apply_config_batch(&state, &root).unwrap();

    assert!(payload.config_changed && payload.book_wide);
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    assert_eq!(book.config.search.result_limit, 33);
    assert_eq!(
        book.config_revision(),
        config_revision_for_bytes(Some(&own_bytes))
    );
}

#[test]
fn an_unparseable_external_config_edit_reaches_settings_until_it_is_fixed() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let root = book_root(&state);
    let config_path = layout::config_path(&root);
    let good_bytes = std::fs::read(&config_path).unwrap();
    std::fs::write(&config_path, b"search: [unclosed\n").unwrap();

    let payload = apply_config_batch(&state, &root).unwrap();

    assert!(
        payload.config_changed,
        "Settings must refetch to learn of it"
    );
    let dto = BookConfigDto::of_book(lock_book(&state.book).as_ref().unwrap());
    assert!(dto.config_file_error.is_some());

    std::fs::write(&config_path, &good_bytes).unwrap();
    assert!(apply_config_batch(&state, &root).unwrap().config_changed);
    let dto = BookConfigDto::of_book(lock_book(&state.book).as_ref().unwrap());
    assert_eq!(dto.config_file_error, None);
}
