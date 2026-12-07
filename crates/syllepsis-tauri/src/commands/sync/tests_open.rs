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
        let remote =
            syllepsis_core::sync::LocalFolderSync::open(&remote_dir).map_err(|e| e.to_string())?;
        Ok(Box::new(remote) as Box<dyn SyncProvider>)
    })
    .unwrap();

    assert_eq!(outcome, OpenTimeSyncOutcome::Synced);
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

#[test]
fn open_time_sync_pass_refreshes_the_git_exclusion_for_a_private_note() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("Field-Notes");
    let book = Book::create(&root, "Field Notes").unwrap();
    let git_ready = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .status()
        .is_ok_and(|status| status.success());
    if !git_ready {
        return; // no git on this machine
    }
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

    let outcome = sync_existing_local_book_on_open(&book, Arc::new(NoLocalApplyGate), || {
        let remote =
            syllepsis_core::sync::LocalFolderSync::open(&remote_dir).map_err(|e| e.to_string())?;
        Ok(Box::new(remote) as Box<dyn SyncProvider>)
    })
    .unwrap();

    assert_eq!(outcome, OpenTimeSyncOutcome::Synced);
    let gitignore = fs::read_to_string(&gitignore_path).unwrap_or_default();
    assert!(
        gitignore.contains(&note_file),
        "open-time sync left the private note out of the git exclusion: {gitignore}"
    );
}
