//! Notebox badges (`syllepsis_core::app::notebox_badges`) and the open tracking behind
//! Evergreen and Dusty. Both run on workers: the editor records an open on every note it shows,
//! and the Notebox asks for badges as cards scroll into view.

use std::collections::{HashMap, HashSet};

use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use syllepsis_core::app::notebox_badges::{badges_by_note_id, NoteboxBadge};
use syllepsis_core::id::NoteId;
use syllepsis_core::model::NoteVisibility;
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

/// The Notebox's "No incoming links or category" count, and the ids it counts. Covers the notes
/// the Notebox lists: active, plus archived and private when its filters include them. Not gated
/// on `notebox_badges.enabled`: the filter is not a badge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteboxOrphanSummary {
    pub count: usize,
    pub note_ids: Vec<String>,
}

#[tauri::command]
pub async fn notebox_orphans(
    app_handle: AppHandle,
    include_archived: bool,
    include_private: bool,
) -> Result<NoteboxOrphanSummary, String> {
    with_book_on_worker(app_handle, move |_app, state, book| {
        notebox_orphans_in_book(state, book, include_archived, include_private)
    })
    .await
}

pub(crate) fn notebox_orphans_in_book(
    state: &AppState,
    book: &Book,
    include_archived: bool,
    include_private: bool,
) -> Result<NoteboxOrphanSummary, String> {
    let mut listed_visibilities = vec![NoteVisibility::Active];
    if include_archived {
        listed_visibilities.push(NoteVisibility::Archived);
    }
    if include_private {
        listed_visibilities.push(NoteVisibility::Hidden);
    }
    let note_ids = state
        .search_cache
        .notebox_orphan_note_ids(book, &listed_visibilities)
        .map_err(|error| error.to_string())?;
    Ok(NoteboxOrphanSummary {
        count: note_ids.len(),
        note_ids,
    })
}

/// The Notebox's "Often opened on this device" filter: the notes it matches and the rule it used,
/// so the option can state the threshold. Ids only, so a note the list does not show (hidden,
/// in the trash) is never named by it. Like the orphan summary, not gated on
/// `notebox_badges.enabled`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteboxOftenOpenedSummary {
    pub note_ids: Vec<String>,
    pub min_opens: u32,
    pub window_days: u32,
}

#[tauri::command]
pub async fn notebox_often_opened(
    app_handle: AppHandle,
) -> Result<NoteboxOftenOpenedSummary, String> {
    with_book_on_worker(app_handle, move |_app, state, book| {
        notebox_often_opened_in_book(state, book)
    })
    .await
}

pub(crate) fn notebox_often_opened_in_book(
    state: &AppState,
    book: &Book,
) -> Result<NoteboxOftenOpenedSummary, String> {
    let cfg = book.config.notebox_badges.sanitized();
    let now = Utc::now();
    let often_opened_note_ulids = state.note_open_history.read_for_book(
        &book.metadata.book_id,
        cfg.evergreen_window_days,
        now,
        |recorded_note_ulids| deleted_note_ulids_among(book, recorded_note_ulids),
        |history| {
            history.note_ulids_opened_at_least(
                cfg.evergreen_min_opens as usize,
                now,
                Duration::days(i64::from(cfg.evergreen_window_days)),
            )
        },
    )?;
    let note_ids = book
        .store
        .indexed_note_ids_including_unparseable()
        .iter()
        .filter(|note_id| often_opened_note_ulids.contains(&note_id.ulid().to_ascii_lowercase()))
        .map(|note_id| note_id.to_string())
        .collect();
    Ok(NoteboxOftenOpenedSummary {
        note_ids,
        min_opens: cfg.evergreen_min_opens,
        window_days: cfg.evergreen_window_days,
    })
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
    state.note_open_history.read_for_book(
        &book.metadata.book_id,
        cfg.evergreen_window_days,
        now,
        |recorded_note_ulids| deleted_note_ulids_among(book, recorded_note_ulids),
        |history| badges_by_note_id(&note_ids, &book_facts, history, &cfg, now),
    )
}

/// Which of `recorded_note_ulids` (lowercase) name notes gone from the book, or `None` when that
/// cannot be told. The store index is only as fresh as the last open, pull or own write, so a
/// note that appeared on disk since (a cloud placeholder materializing) would look deleted:
/// a candidate is confirmed against a fresh scan first. The rescan runs only when some recorded
/// note is missing from the index, at most once per history load.
fn deleted_note_ulids_among(
    book: &Book,
    recorded_note_ulids: Vec<String>,
) -> Option<HashSet<String>> {
    let missing_from_index = |recorded_note_ulids: Vec<String>| -> HashSet<String> {
        let indexed: HashSet<String> = book
            .store
            .indexed_note_ids_including_unparseable()
            .iter()
            .map(|note_id| note_id.ulid().to_ascii_lowercase())
            .collect();
        recorded_note_ulids
            .into_iter()
            .filter(|note_ulid| !indexed.contains(note_ulid))
            .collect()
    };
    let candidates = missing_from_index(recorded_note_ulids);
    if candidates.is_empty() {
        return Some(candidates);
    }
    if let Err(error) = book.store.refresh() {
        tracing::warn!(%error, "note open history prune skipped: the book rescan failed");
        return None;
    }
    // A file whose id cannot be read may be one of the candidates; keep every record until it
    // parses again.
    if !book.store.unparseable_note_paths().is_empty() {
        return None;
    }
    Some(missing_from_index(candidates.into_iter().collect()))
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

    #[test]
    fn often_opened_lists_notes_over_the_threshold_with_the_rule_it_used() {
        let state = AppState::new();
        let (_dir, mut book) = open_book(&state);
        book.config.notebox_badges.evergreen_min_opens = 2;
        // The filter is not a badge, so turning badges off leaves it working.
        book.config.notebox_badges.enabled = false;
        let often = note_with_body(&book, "Often", "body");
        let once = note_with_body(&book, "Once", "body");
        for id in [&often, &often, &once] {
            state
                .note_open_history
                .record_open_in_open_book(id, Utc::now())
                .unwrap();
        }

        let summary = notebox_often_opened_in_book(&state, &book).unwrap();
        assert_eq!(summary.note_ids, vec![often]);
        assert_eq!((summary.min_opens, summary.window_days), (2, 30));
    }

    #[test]
    fn orphan_summary_counts_the_notes_the_list_shows_for_its_flags() {
        let state = AppState::new();
        let (_dir, book) = open_book(&state);
        let orphan = note_with_body(&book, "Orphan", "nobody links here");
        let mut archived = book.new_note(ObjectType::Note, "Archived").unwrap();
        archived.metadata.lifecycle.archived = true;
        book.save_note(&archived).unwrap();
        let archived_id = archived.id.to_string();

        let active = notebox_orphans_in_book(&state, &book, false, false).unwrap();
        assert_eq!(active.count, 1);
        assert_eq!(active.note_ids, vec![orphan.clone()]);
        let with_archived = notebox_orphans_in_book(&state, &book, true, false).unwrap();
        assert_eq!(with_archived.count, 2);
        assert!(with_archived.note_ids.contains(&archived_id));
    }

    #[test]
    fn a_note_written_behind_the_index_keeps_its_open_history() {
        let state = AppState::new();
        let (_dir, book) = open_book(&state);
        let kept = note_with_body(&book, "Kept", "body");
        let kept_ulid = NoteId::parse(&kept).unwrap().ulid().to_ascii_lowercase();
        // A note written through another handle: on disk, but not in this handle's index, as
        // a sync download or a materialized cloud placeholder would be.
        let other_handle = Book::open(&book.root).unwrap();
        let arrived = note_with_body(&other_handle, "Arrived", "body");
        let arrived_ulid = NoteId::parse(&arrived).unwrap().ulid().to_ascii_lowercase();
        assert!(!book
            .store
            .indexed_note_ids_including_unparseable()
            .iter()
            .any(|note_id| note_id.ulid().eq_ignore_ascii_case(&arrived_ulid)));
        let gone_ulid = "01jh5k3q2x9y8w7v6t5s4r3q2y".to_string();
        let recorded = vec![kept_ulid.clone(), arrived_ulid, gone_ulid.clone()];
        assert_eq!(
            deleted_note_ulids_among(&book, recorded),
            Some(HashSet::from([gone_ulid]))
        );
        assert_eq!(
            deleted_note_ulids_among(&book, vec![kept_ulid]),
            Some(HashSet::new())
        );
    }
}
