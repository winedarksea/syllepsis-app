use super::*;

#[test]
fn delete_cloud_book_prefix_cleans_all_matching_objects() {
    let mut store = syllepsis_core::sync::MemoryManagedObjectStore::default();
    store
        .put("syllepsis-sync/books/book-1/manifest.json", b"{}")
        .unwrap();
    store
        .put(
            "syllepsis-sync/books/book-1/notes/note-a/patches/1.loro_patch",
            b"x",
        )
        .unwrap();
    store
        .put(
            "syllepsis-sync/books/book-2/notes/note-b/patches/1.loro_patch",
            b"y",
        )
        .unwrap();

    let prefix = "syllepsis-sync/books/book-1/";
    let entries = store.list(prefix).unwrap();
    for entry in entries {
        store.delete(&entry.path).unwrap();
    }

    assert!(store
        .list("syllepsis-sync/books/book-1/")
        .unwrap()
        .is_empty());
    assert_eq!(store.list("syllepsis-sync/books/book-2/").unwrap().len(), 1);
}
