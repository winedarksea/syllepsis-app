use super::*;

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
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
