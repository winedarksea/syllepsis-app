use super::*;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

/// A saved plain note holding `body` (shared by the merge, split and extract tests).
fn note_with_body(book: &Book, title: &str, body: &str) -> NoteDto {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.into();
    update_note_with_prior(book, note).unwrap()
}

/// The body as stored on disk.
fn stored_body(book: &Book, id: &str) -> String {
    book.store
        .read_note(&NoteId::parse(id).unwrap())
        .unwrap()
        .body
}

/// A split request at `split_at` carrying the stored text on both sides, as the editor sends it
/// for the body it previewed. An offset that is no character boundary gets empty expectations, so
/// the boundary check is what refuses it.
fn split_request(
    book: &Book,
    note_id: &str,
    split_at: usize,
    second_title: Option<String>,
) -> SplitNoteRequest {
    let body = stored_body(book, note_id);
    let (before, after) = if body.is_char_boundary(split_at) {
        body.split_at(split_at)
    } else {
        ("", "")
    };
    SplitNoteRequest {
        note_id: note_id.to_string(),
        split_at,
        expected_text_before_split: before.to_string(),
        expected_text_after_split: after.to_string(),
        second_title,
    }
}

mod book_view_gaps;
mod categories;
mod category_cleanup_safety;
mod category_hidden_views;
mod clean_save_noop;
mod code_region_tags;
mod export_html_assets;
mod merge_follow_through;
mod merge_fork_split;
mod merge_split_correctness;
mod merge_split_safety;
mod note_creation;
mod note_extract_range;
mod note_listings;
mod pin_locked_stale_save;
mod placement_accept;
mod placement_failures;
mod placement_fixtures;
mod placement_place_note;
mod placement_removal;
mod reference_only_and_bulk_category;
mod save_and_status;
mod save_category_cleanup_gating;
mod save_path;
mod sidebar_summary;
mod table_csv;
mod unknown_keys;
mod unreadable_sidecar;
