//! Notebox badges (`syllepsis_core::app::notebox_badges`) and the open tracking behind
//! Evergreen and Dusty. Both run on workers: the editor records an open on every note it shows,
//! and the Notebox asks for badges as cards scroll into view.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use syllepsis_core::app::notebox_badges::{badges_by_note_id, NoteboxBadge};
use syllepsis_core::id::NoteId;
use syllepsis_core::storage::Book;
use tauri::AppHandle;

use crate::book_lock::{run_on_worker, with_book_on_worker};
use crate::state::AppState;

/// Count one open of note `id` on this device. Never takes the book lock and never writes the
/// book: the history is device-local (`note_open_history`).
#[tauri::command]
pub async fn record_note_open(app_handle: AppHandle, id: String) -> Result<(), String> {
    run_on_worker(app_handle, move |_app, state| {
        state
            .note_open_history
            .record_open_in_open_book(&id, Utc::now())
    })
    .await
}

/// Badges for each of `ids` the book holds: `{id: [Orphan|Dusty|Evergreen]}`, an empty list for
/// a note with none. Empty when `notebox_badges.enabled` is off.
#[tauri::command]
pub async fn notebox_badges(
    app_handle: AppHandle,
    ids: Vec<String>,
) -> Result<HashMap<String, Vec<NoteboxBadge>>, String> {
    with_book_on_worker(app_handle, move |_app, state, book| {
        notebox_badges_in_book(state, book, &ids)
    })
    .await
}

pub(crate) fn notebox_badges_in_book(
    state: &AppState,
    book: &Book,
    ids: &[String],
) -> Result<HashMap<String, Vec<NoteboxBadge>>, String> {
    let cfg = book.config.notebox_badges.sanitized();
    if !cfg.enabled {
        return Ok(HashMap::new());
    }
    let note_ids = ids
        .iter()
        .map(|id| NoteId::parse(id).map_err(|error| error.to_string()))
        .collect::<Result<Vec<NoteId>, String>>()?;
    let note_ulids: Vec<&str> = note_ids.iter().map(NoteId::ulid).collect();
    let book_facts = state
        .search_cache
        .notebox_badge_facts(book, &note_ulids)
        .map_err(|error| error.to_string())?;
    let now = Utc::now();
    // The badge facts above refreshed the store, so its index is the live note set.
    state.note_open_history.read_for_book(
        &book.metadata.book_id,
        cfg.evergreen_window_days,
        now,
        || live_note_ulids_if_complete(book),
        |history| badges_by_note_id(&note_ids, &book_facts, history, &cfg, now),
    )
}

/// Every note ulid the store indexes (lowercase), or `None` while some note file's id cannot
/// be read: that note is still in the book, and pruning would drop its open history.
fn live_note_ulids_if_complete(book: &Book) -> Option<HashSet<String>> {
    if !book.store.unparseable_note_paths().is_empty() {
        return None;
    }
    Some(
        book.store
            .indexed_note_ids_including_unparseable()
            .iter()
            .map(|note_id| note_id.ulid().to_ascii_lowercase())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use syllepsis_core::app::commands::{create_note, update_note};
    use syllepsis_core::model::ObjectType;

    fn open_book(state: &AppState) -> (tempfile::TempDir, Book) {
        let dir = tempfile::tempdir().unwrap();
        let book = Book::create(dir.path().join("book"), "Badges").unwrap();
        state
            .note_open_history
            .set_open_book(&book.metadata.book_id);
        (dir, book)
    }

    fn note_with_body(book: &Book, title: &str, body: &str) -> String {
        let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
        note.body = body.into();
        update_note(book, note).unwrap().id
    }

    #[test]
    fn badges_reflect_links_and_recorded_opens_and_the_enabled_toggle() {
        let state = AppState::new();
        let (_dir, mut book) = open_book(&state);
        book.config.notebox_badges.evergreen_min_opens = 2;
        let orphan = note_with_body(&book, "Orphan", "nobody links here");
        let linked = note_with_body(&book, "Linked", "target");
        note_with_body(
            &book,
            "Linker",
            &format!("[x](syllepsis://note/{linked}) [y](syllepsis://note/{orphan}x)"),
        );
        for _ in 0..2 {
            state
                .note_open_history
                .record_open_in_open_book(&linked, Utc::now())
                .unwrap();
        }

        let badges =
            notebox_badges_in_book(&state, &book, &[orphan.clone(), linked.clone()]).unwrap();
        assert_eq!(badges[&orphan], vec![NoteboxBadge::Orphan]);
        assert_eq!(badges[&linked], vec![NoteboxBadge::Evergreen]);

        book.config.notebox_badges.enabled = false;
        assert!(notebox_badges_in_book(&state, &book, &[orphan])
            .unwrap()
            .is_empty());
    }
}
