use super::*;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

mod book_view_gaps;
mod categories;
mod merge_fork_split;
mod note_creation;
mod save_and_status;
mod save_path;
mod unknown_keys;
