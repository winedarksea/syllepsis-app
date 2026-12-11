use super::*;
use syllepsis_core::model::ObjectType;
use syllepsis_core::storage::layout;
use syllepsis_core::sync::NoLocalApplyGate;
use tempfile::tempdir;

#[test]
fn cloud_book_metadata_parses_human_readable_book_file() {
    let metadata = BookMetadata {
        book_id: "book-123".to_string(),
        name: "Field Notes".to_string(),
        ..BookMetadata::new("ignored")
    };
    let yaml = serde_yaml::to_string(&metadata).unwrap();
    let bytes = format!("---\n{yaml}---\n").into_bytes();

    let parsed = book_metadata_from_markdown_bytes(&bytes).unwrap();

    assert_eq!(parsed.book_id, "book-123");
    assert_eq!(parsed.name, "Field Notes");
}

#[test]
fn local_cloud_book_root_reuses_matching_book_and_avoids_unrelated_folder() {
    let temp = tempdir().unwrap();
    let preferred = temp.path().join("Field-Notes");
    let mut existing = Book::create(&preferred, "Field Notes").unwrap();
    existing.metadata.book_id = "existing-book".to_string();
    existing.save_metadata().unwrap();
    let matching = BookMetadata {
        book_id: "existing-book".to_string(),
        name: "Field Notes".to_string(),
        ..BookMetadata::new("ignored")
    };
    let unrelated = BookMetadata {
        book_id: "other-book".to_string(),
        name: "Field Notes".to_string(),
        ..BookMetadata::new("ignored")
    };

    assert_eq!(
        local_cloud_book_root(temp.path(), &matching).unwrap(),
        preferred
    );
    assert_eq!(
        local_cloud_book_root(temp.path(), &unrelated).unwrap(),
        temp.path().join("Field-Notes-2")
    );
}

fn human_readable_book_file(book_id: &str, name: &str) -> Vec<u8> {
    format!("---\nbook_id: {book_id}\nname: {name}\n---\n").into_bytes()
}

#[test]
fn one_unreadable_cloud_book_file_is_reported_without_hiding_the_others() {
    let mut store = syllepsis_core::sync::MemoryManagedObjectStore::default();
    store
        .put(
            "Syllepsis/Good-aaaa1111/_book.md",
            &human_readable_book_file("aaaa1111", "Good"),
        )
        .unwrap();
    store
        .put("Syllepsis/Broken-bbbb2222/_book.md", b"no frontmatter here")
        .unwrap();
    store
        .put(
            "syllepsis-sync/books/cccc3333/manifest.json",
            b"{ truncated",
        )
        .unwrap();

    let listing = list_cloud_books_from_store(&store).unwrap();

    assert_eq!(listing.books.len(), 1);
    assert_eq!(listing.books[0].book_id, "aaaa1111");
    let mut unreadable = listing
        .unreadable_entries
        .iter()
        .map(|entry| entry.remote_path.as_str())
        .collect::<Vec<_>>();
    unreadable.sort();
    assert_eq!(
        unreadable,
        vec![
            "Syllepsis/Broken-bbbb2222/_book.md",
            "syllepsis-sync/books/cccc3333/manifest.json"
        ]
    );
}

#[test]
fn opening_an_existing_local_copy_with_sync_disabled_never_runs_the_engine() {
    let temp = tempdir().unwrap();
    let mut book = Book::create(temp.path().join("Field-Notes"), "Field Notes").unwrap();
    book.config.sync.enabled = false;

    let outcome = sync_existing_local_book_on_open(&book, Arc::new(NoLocalApplyGate), || {
        panic!("the remote must not be contacted when sync is disabled")
    })
    .unwrap();

    assert_eq!(outcome, OpenTimeSyncOutcome::SkippedBecauseSyncDisabled);
}

#[test]
fn opening_an_existing_local_copy_with_sync_enabled_runs_the_engine() {
    let temp = tempdir().unwrap();
    let book = Book::create(temp.path().join("Field-Notes"), "Field Notes").unwrap();
    let remote_dir = temp.path().join("remote");
    fs::create_dir_all(&remote_dir).unwrap();

    let outcome = sync_existing_local_book_on_open(&book, Arc::new(NoLocalApplyGate), || {
        let remote = syllepsis_core::sync::LocalFolderSync::open(&remote_dir, &book.root)
            .map_err(|e| e.to_string())?;
        Ok(Box::new(remote) as Box<dyn SyncProvider>)
    })
    .unwrap();

    assert_eq!(
        outcome,
        OpenTimeSyncOutcome::Synced {
            git_exclusion_refresh_failure: None
        }
    );
    assert!(
        fs::read_dir(&remote_dir).unwrap().next().is_some(),
        "the engine pushed the local notebook"
    );
}

#[test]
fn cloud_download_refuses_paths_that_escape_the_local_notebook_folder() {
    for hostile_relative in ["../x", "/etc/passwd", "a/../../b"] {
        let temp = tempdir().unwrap();
        let local_root = temp.path().join("downloaded");
        let mut store = syllepsis_core::sync::MemoryManagedObjectStore::default();
        let remote_root = "Syllepsis/Field Notes-aaaa1111/";
        store
            .put(&format!("{remote_root}_book.md"), b"---\nname: x\n---\n")
            .unwrap();
        store
            .put(&format!("{remote_root}{hostile_relative}"), b"evil")
            .unwrap();

        let error =
            download_human_readable_cloud_book(&store, remote_root, &local_root).unwrap_err();

        assert!(error.contains("escape"), "{hostile_relative}: {error}");
        assert!(
            !local_root.exists(),
            "{hostile_relative}: nothing is written before every path is checked"
        );
        assert!(!temp.path().join("x").exists());
        assert!(!temp.path().join("b").exists());
    }
}

#[test]
fn cloud_download_writes_nested_files_inside_the_local_notebook_folder() {
    let temp = tempdir().unwrap();
    let local_root = temp.path().join("downloaded");
    let mut store = syllepsis_core::sync::MemoryManagedObjectStore::default();
    let remote_root = "Syllepsis/Field Notes-aaaa1111/";
    store
        .put(&format!("{remote_root}Ideas/first.md"), b"note")
        .unwrap();

    download_human_readable_cloud_book(&store, remote_root, &local_root).unwrap();

    assert_eq!(
        fs::read(local_root.join("Ideas").join("first.md")).unwrap(),
        b"note"
    );
}

fn sync_on_open_with_folder_remote(book: &Book, remote_dir: &Path) -> OpenTimeSyncOutcome {
    sync_existing_local_book_on_open(book, Arc::new(NoLocalApplyGate), || {
        let remote = syllepsis_core::sync::LocalFolderSync::open(remote_dir, &book.root)
            .map_err(|e| e.to_string())?;
        Ok(Box::new(remote) as Box<dyn SyncProvider>)
    })
    .unwrap()
}

fn assert_synced_without_git_exclusion_failure(outcome: OpenTimeSyncOutcome) {
    assert_eq!(
        outcome,
        OpenTimeSyncOutcome::Synced {
            git_exclusion_refresh_failure: None
        }
    );
}

#[test]
fn open_time_sync_pass_refreshes_the_git_exclusion_for_a_private_note() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("Field-Notes");
    let book = Book::create(&root, "Field Notes").unwrap();
    crate::git_test_support::init_git_repository_or_fail(&root);
    // Saved straight to disk, so the gitignore block is stale until the pass refreshes it.
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "secret".into();
    note.metadata.lifecycle.exclude_from_publish = true;
    book.save_note(&note).unwrap();
    let note_file = layout::note_filename(&note.id);
    let gitignore_path = root.join(".gitignore");
    let before = fs::read_to_string(&gitignore_path).unwrap_or_default();
    assert!(
        !before.contains(&note_file),
        "precondition: note not yet withheld"
    );
    let remote_dir = temp.path().join("remote");
    fs::create_dir_all(&remote_dir).unwrap();

    assert_synced_without_git_exclusion_failure(sync_on_open_with_folder_remote(
        &book,
        &remote_dir,
    ));

    let gitignore = fs::read_to_string(&gitignore_path).unwrap_or_default();
    assert!(
        gitignore.contains(&note_file),
        "open-time sync left the private note out of the git exclusion: {gitignore}"
    );
}

fn copy_folder_recursively(source: &Path, destination: &Path) {
    fs::create_dir_all(destination).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let target = destination.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder_recursively(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

#[test]
fn open_time_sync_withholds_a_private_note_it_pulls_from_the_remote() {
    let temp = tempdir().unwrap();
    let remote_dir = temp.path().join("remote");
    fs::create_dir_all(&remote_dir).unwrap();
    let root = temp.path().join("Field-Notes");
    let book = Book::create(&root, "Field Notes").unwrap();
    crate::git_test_support::init_git_repository_or_fail(&root);
    assert_synced_without_git_exclusion_failure(sync_on_open_with_folder_remote(
        &book,
        &remote_dir,
    ));

    // Another device downloads the notebook, writes a private note and syncs it up.
    let other_device_root = temp.path().join("other-device");
    copy_folder_recursively(&remote_dir, &other_device_root);
    let other_device_book = Book::open(&other_device_root).unwrap();
    let mut private_note = other_device_book
        .new_note(ObjectType::Note, "diary")
        .unwrap();
    private_note.body = "secret".into();
    private_note.metadata.lifecycle.exclude_from_publish = true;
    other_device_book.save_note(&private_note).unwrap();
    assert_synced_without_git_exclusion_failure(sync_on_open_with_folder_remote(
        &other_device_book,
        &remote_dir,
    ));
    let note_file = layout::note_filename(&private_note.id);
    assert!(
        !root.join(&note_file).exists(),
        "precondition: the private note is only on the remote"
    );

    // `book` was opened before the pass, so its in-memory index has never seen the note.
    assert_synced_without_git_exclusion_failure(sync_on_open_with_folder_remote(
        &book,
        &remote_dir,
    ));

    assert!(root.join(&note_file).exists(), "the pass pulled the note");
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
    assert!(
        gitignore.contains(&note_file),
        "a private note pulled at open is missing from the git exclusion: {gitignore}"
    );
    let staged = crate::git_test_support::paths_staged_by_add_all(&root);
    assert!(
        !staged.iter().any(|path| path.ends_with(&note_file)),
        "`git add -A` would commit the pulled private note: {staged:?}"
    );
}

#[test]
fn open_time_sync_reports_a_failed_git_exclusion_refresh_instead_of_failing_the_open() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("Field-Notes");
    let book = Book::create(&root, "Field Notes").unwrap();
    crate::git_test_support::init_git_repository_or_fail(&root);
    // An unterminated managed block: the refresh refuses rather than guess where it ends.
    fs::write(
        root.join(".gitignore"),
        format!(
            "{}\n/old.md\n",
            syllepsis_core::publish::GITIGNORE_BLOCK_START
        ),
    )
    .unwrap();
    let remote_dir = temp.path().join("remote");
    fs::create_dir_all(&remote_dir).unwrap();

    let outcome = sync_on_open_with_folder_remote(&book, &remote_dir);

    let OpenTimeSyncOutcome::Synced {
        git_exclusion_refresh_failure: Some(message),
    } = outcome
    else {
        panic!("expected a synced pass carrying the refresh failure, got {outcome:?}");
    };
    assert!(
        message.starts_with("notebook synced, but updating the git exclusion failed"),
        "got: {message}"
    );
    assert!(
        fs::read_dir(&remote_dir).unwrap().next().is_some(),
        "the pass itself still pushed the notebook"
    );
}

/// Records whether a run of the gate is the one that first adds `note_file` to `.gitignore`.
struct GitignoreWriteRecordingGate {
    gitignore_path: PathBuf,
    note_file: String,
    gitignore_gained_note_inside_the_gate: std::sync::Mutex<bool>,
}

impl syllepsis_core::sync::LocalApplyGate for GitignoreWriteRecordingGate {
    fn run(
        &self,
        apply: &mut dyn FnMut() -> syllepsis_core::CoreResult<()>,
    ) -> syllepsis_core::CoreResult<()> {
        let withheld_before = fs::read_to_string(&self.gitignore_path)
            .unwrap_or_default()
            .contains(&self.note_file);
        let result = apply();
        let withheld_after = fs::read_to_string(&self.gitignore_path)
            .unwrap_or_default()
            .contains(&self.note_file);
        if !withheld_before && withheld_after {
            *self.gitignore_gained_note_inside_the_gate.lock().unwrap() = true;
        }
        result
    }
}

#[test]
fn open_time_git_exclusion_refresh_runs_inside_the_local_apply_gate() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("Field-Notes");
    let book = Book::create(&root, "Field Notes").unwrap();
    crate::git_test_support::init_git_repository_or_fail(&root);
    let mut note = book.new_note(ObjectType::Note, "diary").unwrap();
    note.body = "secret".into();
    note.metadata.lifecycle.exclude_from_publish = true;
    book.save_note(&note).unwrap();
    let remote_dir = temp.path().join("remote");
    fs::create_dir_all(&remote_dir).unwrap();
    let gate = Arc::new(GitignoreWriteRecordingGate {
        gitignore_path: root.join(".gitignore"),
        note_file: layout::note_filename(&note.id),
        gitignore_gained_note_inside_the_gate: std::sync::Mutex::new(false),
    });

    let outcome = sync_existing_local_book_on_open(&book, gate.clone(), || {
        let remote = syllepsis_core::sync::LocalFolderSync::open(&remote_dir, &book.root)
            .map_err(|e| e.to_string())?;
        Ok(Box::new(remote) as Box<dyn SyncProvider>)
    })
    .unwrap();

    assert_synced_without_git_exclusion_failure(outcome);
    assert!(
        *gate.gitignore_gained_note_inside_the_gate.lock().unwrap(),
        "the exclusion rewrite must hold the book lock so it cannot interleave with a save"
    );
}

/// A refusal at open applies nothing and is not an open failure: it is recorded as pending, like a
/// manual or background refusal, so the workspace dialog finds it once the notebook is open.
#[test]
fn an_open_time_mass_deletion_refusal_is_recorded_as_pending_and_the_open_proceeds() {
    const SYNCED_NOTE_COUNT: usize = 6;
    let temp = tempdir().unwrap();
    let book = Book::create(temp.path().join("Field-Notes"), "Field Notes").unwrap();
    let note_ids: Vec<_> = (0..SYNCED_NOTE_COUNT)
        .map(|n| {
            let mut note = book
                .new_note(ObjectType::Note, format!("note {n}"))
                .unwrap();
            note.body = format!("body {n}");
            book.save_note(&note).unwrap();
            note.id
        })
        .collect();
    let remote_dir = temp.path().join("remote");
    fs::create_dir_all(&remote_dir).unwrap();
    assert_synced_without_git_exclusion_failure(sync_on_open_with_folder_remote(
        &book,
        &remote_dir,
    ));
    // Another device or a wrong folder emptied the remote: the next pass plans deleting every note here.
    for note_id in &note_ids {
        fs::remove_file(remote_dir.join(layout::note_filename(note_id))).unwrap();
    }

    let outcome = sync_on_open_with_folder_remote(&book, &remote_dir);

    let OpenTimeSyncOutcome::MassDeletionRefused(refusal) = &outcome else {
        panic!("expected a mass-deletion refusal, got {outcome:?}");
    };
    let state = AppState::new();
    let event = record_open_time_sync_outcome_for_pending_refusals(
        &state,
        &refusal.provider,
        &book.metadata.book_id,
        &outcome,
    )
    .expect("a refusal is announced once the notebook opens");
    assert_eq!(event.mass_deletion_refusal.as_ref(), Some(refusal));
    assert_eq!(
        event.book_id.as_deref(),
        Some(book.metadata.book_id.as_str())
    );
    assert_eq!(
        state
            .pending_mass_deletion_refusals
            .for_book(&book.metadata.book_id),
        vec![(**refusal).clone()]
    );
    for note_id in &note_ids {
        assert!(
            book.root.join(layout::note_filename(note_id)).exists(),
            "a refused pass deletes nothing"
        );
    }

    // Answering it elsewhere and opening again with a committed pass settles the pending refusal.
    record_open_time_sync_outcome_for_pending_refusals(
        &state,
        &refusal.provider,
        &book.metadata.book_id,
        &OpenTimeSyncOutcome::Synced {
            git_exclusion_refresh_failure: None,
        },
    );
    assert!(state
        .pending_mass_deletion_refusals
        .for_book(&book.metadata.book_id)
        .is_empty());
}
