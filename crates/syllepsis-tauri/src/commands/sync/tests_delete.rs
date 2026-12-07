use super::*;
use syllepsis_core::sync::{ManagedObjectListDepth, MemoryManagedObjectStore};

const HUMAN_READABLE_ROOT: &str = "/Syllepsis/Field Notes-book-1aa/";

fn human_readable_book_file(book_id: &str) -> Vec<u8> {
    format!("---\nbook_id: {book_id}\nname: Field Notes\n---\n").into_bytes()
}

fn store_with_two_notebooks() -> MemoryManagedObjectStore {
    let mut store = MemoryManagedObjectStore::default();
    for (path, bytes) in [
        (
            "syllepsis-sync/books/book-1aa/manifest.json",
            b"{}".to_vec(),
        ),
        (
            "syllepsis-sync/books/book-1aa/notes/note-a/patches/1.loro_patch",
            b"x".to_vec(),
        ),
        (
            "syllepsis-sync/books/book-1aa/notes/note-a/snapshot.loro",
            b"s".to_vec(),
        ),
        (
            "syllepsis-sync/books/book-2bb/notes/note-b/patches/1.loro_patch",
            b"y".to_vec(),
        ),
        (
            "Syllepsis/Field Notes-book-1aa/_book.md",
            human_readable_book_file("book-1aa"),
        ),
        (
            "Syllepsis/Field Notes-book-1aa/Ideas/first.md",
            b"note".to_vec(),
        ),
        (
            "Syllepsis/Field Notes-book-1aa/_sync_index/author/actor.json",
            b"{}".to_vec(),
        ),
        (
            "Syllepsis/Other-book-2bb/_book.md",
            human_readable_book_file("book-2bb"),
        ),
    ] {
        store.put(path, &bytes).unwrap();
    }
    store
}

#[test]
fn memory_store_lists_only_immediate_children_unless_recursive_like_opendal() {
    let store = store_with_two_notebooks();
    let prefix = "syllepsis-sync/books/book-1aa/";

    let immediate = store
        .list(prefix, ManagedObjectListDepth::ImmediateChildren)
        .unwrap();
    let recursive = store
        .list(prefix, ManagedObjectListDepth::Recursive)
        .unwrap();

    assert_eq!(immediate.len(), 1, "only manifest.json is a direct child");
    assert_eq!(recursive.len(), 3);
}

#[test]
fn deleting_legacy_prefix_removes_nested_note_patches_and_snapshots() {
    let mut store = store_with_two_notebooks();

    let deleted = delete_legacy_managed_cloud_objects(&mut store, "book-1aa").unwrap();

    assert_eq!(deleted, 3);
    assert!(store
        .list(
            "syllepsis-sync/books/book-1aa/",
            ManagedObjectListDepth::Recursive
        )
        .unwrap()
        .is_empty());
    assert_eq!(
        store
            .list(
                "syllepsis-sync/books/book-2bb/",
                ManagedObjectListDepth::Recursive
            )
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn post_upload_legacy_cleanup_removes_only_the_manifest_and_keeps_unimported_patches() {
    let mut store = store_with_two_notebooks();

    let deleted = retire_legacy_managed_manifest(&mut store, "book-1aa").unwrap();

    assert_eq!(deleted, 1);
    let objects = store.objects();
    assert!(!objects.contains_key("syllepsis-sync/books/book-1aa/manifest.json"));
    assert!(objects.contains_key("syllepsis-sync/books/book-1aa/notes/note-a/patches/1.loro_patch"));
    assert!(objects.contains_key("syllepsis-sync/books/book-1aa/notes/note-a/snapshot.loro"));
}

#[test]
fn deleting_notebook_removes_human_readable_folder_and_leaves_other_notebooks() {
    let mut store = store_with_two_notebooks();

    let deleted =
        delete_notebook_cloud_copies(&mut store, "book-1aa", HUMAN_READABLE_ROOT).unwrap();

    assert_eq!(deleted, 6);
    assert!(store
        .objects()
        .keys()
        .all(|path| !path.contains("book-1aa")));
    assert!(store
        .objects()
        .contains_key("Syllepsis/Other-book-2bb/_book.md"));
}

#[test]
fn deleting_notebook_also_removes_its_folders_under_earlier_names() {
    let mut store = store_with_two_notebooks();
    // Uploaded before `_book.md`'s name was edited, and under the pre-suffix `{name}/` layout.
    for (path, bytes) in [
        (
            "Syllepsis/Trip-book-1aa/_book.md",
            human_readable_book_file("book-1aa"),
        ),
        ("Syllepsis/Trip-book-1aa/Days/one.md", b"old".to_vec()),
        (
            "Syllepsis/Field Notes/_book.md",
            human_readable_book_file("book-1aa"),
        ),
        ("Syllepsis/Field Notes/first.md", b"older".to_vec()),
        // A note file that happens to be called `_book.md` deep inside another notebook is not a
        // notebook folder of its own.
        (
            "Syllepsis/Other-book-2bb/Deep/_book.md",
            human_readable_book_file("book-1aa"),
        ),
    ] {
        store.put(path, &bytes).unwrap();
    }

    delete_notebook_cloud_copies(&mut store, "book-1aa", HUMAN_READABLE_ROOT).unwrap();

    let remaining: Vec<&String> = store.objects().keys().collect();
    assert_eq!(
        remaining,
        vec![
            "Syllepsis/Other-book-2bb/Deep/_book.md",
            "Syllepsis/Other-book-2bb/_book.md",
            "syllepsis-sync/books/book-2bb/notes/note-b/patches/1.loro_patch",
        ]
    );
}

#[test]
fn deleting_notebook_refuses_human_readable_folder_owned_by_another_notebook() {
    let mut store = store_with_two_notebooks();
    store
        .put(
            "Syllepsis/Field Notes-book-1aa/_book.md",
            &human_readable_book_file("someone-else"),
        )
        .unwrap();
    let before = store.objects().len();

    let error =
        delete_notebook_cloud_copies(&mut store, "book-1aa", HUMAN_READABLE_ROOT).unwrap_err();

    assert!(error.contains("different notebook"), "{error}");
    assert_eq!(store.objects().len(), before, "refusal deletes nothing");
}

#[test]
fn deleting_notebook_refuses_a_root_wider_than_one_notebook_folder() {
    for root in ["/Syllepsis/", "/", "/Syllepsis/a/b/", "/Syllepsis/../"] {
        let mut store = store_with_two_notebooks();
        let before = store.objects().len();
        assert!(
            delete_notebook_cloud_copies(&mut store, "book-1aa", root).is_err(),
            "{root}"
        );
        assert_eq!(
            store.objects().len(),
            before,
            "{root}: refusal deletes nothing"
        );
    }
}

#[test]
fn deleting_notebook_refuses_a_populated_folder_without_book_md() {
    let mut store = store_with_two_notebooks();
    // A folder of the user's own, chosen as the sync folder before anything synced into it.
    let chosen_root = "/Syllepsis/My Files-book-1aa/";
    store
        .put("Syllepsis/My Files-book-1aa/taxes.md", b"mine")
        .unwrap();
    let before = store.objects().len();

    let error = delete_notebook_cloud_copies(&mut store, "book-1aa", chosen_root).unwrap_err();

    assert!(error.contains("no _book.md"), "{error}");
    assert_eq!(store.objects().len(), before, "refusal deletes nothing");
}

#[test]
fn deleting_notebook_never_uploaded_to_its_folder_still_removes_other_copies() {
    let mut store = store_with_two_notebooks();

    let deleted =
        delete_notebook_cloud_copies(&mut store, "book-1aa", "/Syllepsis/Never Synced-book-1aa/")
            .unwrap();

    assert_eq!(deleted, 6, "legacy prefix and the folder found by identity");
    assert!(store
        .objects()
        .keys()
        .all(|path| !path.contains("book-1aa")));
}
