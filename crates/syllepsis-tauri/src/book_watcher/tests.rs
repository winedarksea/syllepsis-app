//! Watcher path classification, own-write filtering, privacy gating and batching.

use std::collections::BTreeSet;
use std::path::Path;

use syllepsis_core::model::{Category, Note, ObjectType};
use syllepsis_core::pinlock::{encrypt_note, BookKey};
use syllepsis_core::storage::{layout, Book, NoteStore};

use super::classify::{classify_book_relative_path, watch_activity_kind, WatchedPathKind};
use super::resolve::resolve_external_changes;
use super::*;
use crate::local_ai::LocalAiDevicePolicy;
use crate::state::CacheScope;
use std::sync::atomic::AtomicBool;

const NOTE_FILE: &str = "note-tasks-syllepsis-01KVR92EBCQZQZ4ENNG2HJQ5KB.md";

fn paths(relative_paths: &[&str]) -> BTreeSet<String> {
    relative_paths.iter().map(|path| path.to_string()).collect()
}

fn batch(relative_paths: &[&str]) -> EventBatch {
    EventBatch {
        relative_paths: paths(relative_paths),
        needs_full_rescan: false,
    }
}

fn saved_note(book: &Book, title: &str, configure: impl FnOnce(&mut Note)) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = format!("{title} body");
    configure(&mut note);
    book.store.write_note(&note).unwrap();
    note
}

fn relative_note_path(book: &Book, note: &Note) -> String {
    book.store.note_relative_path(&note.id).unwrap()
}

/// Rewrite the note's body the way another editor would: plain write, not through the store.
fn edit_externally(book: &Book, note: &Note, new_body: &str) -> String {
    let relative_path = relative_note_path(book, note);
    let full_path = book.root.join(&relative_path);
    let content = std::fs::read_to_string(&full_path).unwrap();
    std::fs::write(&full_path, content.replace(&note.body, new_body)).unwrap();
    relative_path
}

/// An open-book `AppState` whose worker never runs note jobs, so queued jobs stay inspectable.
fn state_with_open_book(directory: &Path) -> AppState {
    let book = Book::create(directory.join("book"), "Watched")
        .unwrap()
        .with_models_root(directory.join("models"));
    let state = AppState::new();
    state
        .local_ai
        .update_policy(LocalAiDevicePolicy {
            generate_note_embeddings: false,
            ..LocalAiDevicePolicy::default()
        })
        .unwrap();
    *lock_book(&state.book) = Some(book);
    state
}

fn book_root(state: &AppState) -> PathBuf {
    lock_book(&state.book).as_ref().unwrap().root.clone()
}

#[test]
fn classify_ignores_local_state_caches_and_scratch_files() {
    for ignored in [
        "_sync/activity.jsonl",
        "_derived/search.db",
        "_crdt/01KVR92EBCQZQZ4ENNG2HJQ5KB.crdt",
        "note-tasks-syllepsis-01KVR92EBCQZQZ4ENNG2HJQ5KB.md.sb-1b9b6d00",
        "note-a-01KVR92EBCQZQZ4ENNG2HJQ5KB.md.tmp-123-4",
        ".note.swp",
        "note.md~",
    ] {
        assert_eq!(
            classify_book_relative_path(ignored),
            WatchedPathKind::Ignored,
            "{ignored}"
        );
    }
}

#[test]
fn classify_recognises_notes_sidecars_and_book_wide_files() {
    assert_eq!(
        classify_book_relative_path(NOTE_FILE),
        WatchedPathKind::NoteFile
    );
    assert_eq!(
        classify_book_relative_path("chapter/one.md"),
        WatchedPathKind::NoteFile
    );
    assert_eq!(
        classify_book_relative_path("_embeddings/01KVR92EBCQZQZ4ENNG2HJQ5KB.svec"),
        WatchedPathKind::EmbeddingSidecar
    );
    assert_eq!(
        classify_book_relative_path("_categories/tasks.md"),
        WatchedPathKind::BookWideFile
    );
    assert_eq!(
        classify_book_relative_path("_config.yaml"),
        WatchedPathKind::BookWideFile
    );
    for other in [
        "_commentary/x.md",
        "_book.md",
        "assets/a.png",
        "chapter/_worlds/w.md",
        // Review-queue dismissals: synced bookkeeping, never notes; the queue rereads them.
        "_review/duplicate_dismissals/01KVR92EBCQZQZ4ENNG2HJQ5KB_01KVR92EBCQZQZ4ENNG2HJQ5KC.json",
        "_review/notes-like-name.md",
    ] {
        assert_eq!(
            classify_book_relative_path(other),
            WatchedPathKind::Other,
            "{other}"
        );
    }
}

#[test]
fn watch_kind_detects_real_conflict_copies() {
    assert_eq!(
        watch_activity_kind("note-a-01KVR92EBCQZQZ4ENNG2HJQ5KB.conflict-ab12.md"),
        "conflict_detected"
    );
    assert_eq!(watch_activity_kind(NOTE_FILE), "external_update");
}

#[test]
fn the_apps_own_note_category_and_config_writes_are_not_external_changes() {
    let directory = tempfile::tempdir().unwrap();
    let mut book = Book::create(directory.path().join("book"), "Own").unwrap();
    let note = saved_note(&book, "Own save", |_| {});
    book.store.write_category(&Category::new("tasks")).unwrap();
    book.config.search.related_minimum_similarity = 0.4;
    book.save_config().unwrap();

    let resolution = resolve_external_changes(
        &book,
        &paths(&[
            &relative_note_path(&book, &note),
            "_categories/tasks.md",
            "_config.yaml",
        ]),
    )
    .unwrap();
    assert!(!resolution.note_files_changed && !resolution.book_wide_change);
    assert!(resolution.changed_note_ids.is_empty() && resolution.activity.is_empty());
    // ...but derived caches still drop the note (see `own_write_note_ulids`).
    assert_eq!(
        resolution.derived_cache_scope(),
        CacheScope::Notes(vec![note.id.ulid().to_string()])
    );
}

#[test]
fn external_note_edits_and_new_files_are_resolved_to_note_ids() {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "External").unwrap();
    let edited = saved_note(&book, "Edited", |_| {});
    let edited_path = edit_externally(&book, &edited, "changed elsewhere");
    // Another process (here a second handle with its own store and ledger) adds a note.
    let other_process = Book::open(&book.root).unwrap();
    let created = saved_note(&other_process, "Dropped in", |_| {});
    let created_id = created.id.clone();
    let created_path = relative_note_path(&other_process, &created);

    let resolution =
        resolve_external_changes(&book, &paths(&[&edited_path, &created_path])).unwrap();
    assert!(resolution.note_files_changed);
    assert_eq!(
        resolution.changed_note_ids,
        paths(&[edited.id.as_str(), created_id.as_str()])
    );
    // The rescan made the new note readable through the open book.
    assert!(book
        .store
        .read_note_if_exists(&created_id)
        .unwrap()
        .is_some());
}

#[test]
fn sidecars_only_invalidate_and_external_category_edits_are_book_wide() {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path().join("book"), "Sidecars").unwrap();
    let sidecar = resolve_external_changes(
        &book,
        &paths(&[
            "_embeddings/01KVR92EBCQZQZ4ENNG2HJQ5KB.svec",
            "_derived/search.db",
        ]),
    )
    .unwrap();
    assert!(sidecar.embedding_sidecar_changed);
    assert!(!sidecar.note_files_changed && !sidecar.book_wide_change);
    assert_eq!(
        sidecar.derived_cache_scope(),
        CacheScope::Notes(vec!["01KVR92EBCQZQZ4ENNG2HJQ5KB".into()])
    );

    std::fs::write(
        layout::categories_dir(&book.root).join("synced.md"),
        "---\nname: synced\n---\n",
    )
    .unwrap();
    let category = resolve_external_changes(&book, &paths(&["_categories/synced.md"])).unwrap();
    assert!(category.book_wide_change);
    assert_eq!(category.derived_cache_scope(), CacheScope::All);
}

#[test]
fn external_edit_refreshes_the_cached_search_corpus() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let edited_path = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let note = saved_note(book, "Cached", |_| {});
        state.search_cache.engine(book).unwrap();
        edit_externally(book, &note, "rewritten in another app")
    };

    apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&[&edited_path]),
        &AtomicBool::new(false),
    )
    .unwrap();
    let guard = lock_book(&state.book);
    let snapshot = state.search_cache.engine(guard.as_ref().unwrap()).unwrap();
    assert_eq!(
        snapshot.engine().notes()[0].body,
        "rewritten in another app"
    );
}

#[test]
fn external_edit_queues_a_permitted_note_and_tells_the_frontend() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let (note, edited_path) = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let note = saved_note(book, "Permitted", |_| {});
        let path = edit_externally(book, &note, "edited in another app");
        (note, path)
    };

    let payload = apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&[&edited_path]),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(payload.note_ids, vec![note.id.to_string()]);
    assert!(!payload.book_wide);
    assert_eq!(
        state.local_ai.pending_note_job_ids(),
        vec![note.id.to_string()]
    );
}

#[test]
fn external_edits_never_queue_locked_excluded_or_category_hidden_notes() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let edited_paths = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let mut hiding = Category::new("diary");
        hiding.hide_tagged_notes = true;
        book.store.write_category(&hiding).unwrap();
        let mut search_excluded = Category::new("drafts");
        search_excluded.exclude_from_search = true;
        book.store.write_category(&search_excluded).unwrap();

        let key = BookKey::new([7u8; 32], "test-key");
        let locked = saved_note(book, "Locked", |note| encrypt_note(note, &key).unwrap());
        let excluded = saved_note(book, "Excluded", |note| {
            note.metadata.lifecycle.exclude_from_search = true
        });
        let hidden_by_category = saved_note(book, "Hidden", |note| {
            note.categories = vec!["diary".into()]
        });
        let excluded_by_category = saved_note(book, "Drafted", |note| {
            note.categories = vec!["drafts".into()]
        });
        let mut edited = Vec::new();
        for note in [&excluded, &hidden_by_category, &excluded_by_category] {
            edited.push(edit_externally(book, note, "edited elsewhere"));
        }
        // A locked body is ciphertext; append to the file instead of replacing the body.
        let locked_path = relative_note_path(book, &locked);
        let full_locked_path = book.root.join(&locked_path);
        let mut content = std::fs::read_to_string(&full_locked_path).unwrap();
        content.push('\n');
        std::fs::write(&full_locked_path, content).unwrap();
        edited.push(locked_path);
        edited
    };
    let edited_path_refs: Vec<&str> = edited_paths.iter().map(String::as_str).collect();

    let payload = apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&edited_path_refs),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(
        payload.note_ids.len(),
        4,
        "views still refresh for gated notes"
    );
    assert!(state.local_ai.pending_note_job_ids().is_empty());
}

#[test]
fn the_apps_own_save_and_its_sidecar_neither_queue_nor_reach_the_frontend() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let note_path = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let note = saved_note(book, "Saved by the editor", |_| {});
        relative_note_path(book, &note)
    };
    let sidecar_path = "_embeddings/01KVR92EBCQZQZ4ENNG2HJQ5KB.svec";

    assert!(apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&[&note_path]),
        &AtomicBool::new(false)
    )
    .is_none());
    assert!(apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&[sidecar_path]),
        &AtomicBool::new(false)
    )
    .is_none());
    assert!(state.local_ai.pending_note_job_ids().is_empty());
}

#[test]
fn a_batch_for_a_book_that_is_no_longer_open_is_dropped() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let edited_path = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let note = saved_note(book, "Old book", |_| {});
        edit_externally(book, &note, "late event")
    };
    let other_root = directory.path().join("another-book");
    assert!(apply_external_changes(
        &state,
        &other_root,
        &batch(&[&edited_path]),
        &AtomicBool::new(false)
    )
    .is_none());
    assert!(state.local_ai.pending_note_job_ids().is_empty());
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
        syllepsis_core::storage::config_revision_for_bytes(Some(edited.as_bytes()))
    );
    let edited_limit = Book::open(&root).unwrap().config.search.result_limit;
    assert_eq!(book.config.search.result_limit, edited_limit);
}

#[test]
fn a_full_rescan_finds_new_notes_and_refreshes_every_view() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let root = book_root(&state);
    let other_process = Book::open(&root).unwrap();
    let pulled = saved_note(&other_process, "Pulled by git", |_| {});

    let payload = apply_external_changes(
        &state,
        &root,
        &EventBatch {
            relative_paths: BTreeSet::new(),
            needs_full_rescan: true,
        },
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(payload.book_wide);
    assert!(
        !payload.config_changed,
        "an unchanged config is not reloaded"
    );
    let guard = lock_book(&state.book);
    assert!(guard
        .as_ref()
        .unwrap()
        .store
        .read_note_if_exists(&pulled.id)
        .unwrap()
        .is_some());
    drop(guard);
    assert_eq!(
        state.local_ai.pending_note_job_ids(),
        vec![pulled.id.to_string()]
    );
}

#[test]
fn without_a_running_watcher_the_search_cache_rebuilds_every_call() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    stop(&state);
    let guard = lock_book(&state.book);
    let book = guard.as_ref().unwrap();
    let first = state.search_cache.engine(book).unwrap();
    let second = state.search_cache.engine(book).unwrap();
    assert_ne!(first.generation(), second.generation());
}

#[test]
fn a_batch_after_the_watcher_was_told_to_stop_is_dropped() {
    let directory = tempfile::tempdir().unwrap();
    let state = state_with_open_book(directory.path());
    let edited_path = {
        let guard = lock_book(&state.book);
        let book = guard.as_ref().unwrap();
        let note = saved_note(book, "Late batch", |_| {});
        edit_externally(book, &note, "edited while stopping")
    };
    let stop_requested = AtomicBool::new(true);
    assert!(apply_external_changes(
        &state,
        &book_root(&state),
        &batch(&[&edited_path]),
        &stop_requested
    )
    .is_none());
    assert!(state.local_ai.pending_note_job_ids().is_empty());
}
