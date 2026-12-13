//! Search on both surfaces: REST `GET /api/search` and the MCP `search` tool return one hit shape
//! (passages and source included), and neither a gated note nor a passage from one ever appears.
//! Uses the parent module's [`GatedBook`] fixture with bodies that all match one query.

use super::*;
use crate::book_lock::{lock_book, OffLockQueryError};
use crate::state::AppState;
use std::sync::Mutex;
use syllepsis_core::app::lifecycle::{
    request_deletion, set_category_hidden, set_note_archived, set_note_hidden,
};
use syllepsis_core::model::SourceOrigin;

use super::super::api_search_hit::MAX_API_SEARCH_HIT_COUNT;
use super::super::api_visibility::{
    read_all_notes_without_the_book_lock, search_api_book_visibility_off_lock,
    SearchApiBookVisibility,
};
use super::super::mcp::call_search_tool;
use super::super::rest::search_response;

/// Every fixture body contains it, gated or not, so only the gate keeps gated notes out.
const SHARED_QUERY_WORD: &str = "marker";
const PASSAGE_HEADING: &str = "Findings";
const HIDDEN_CATEGORY_ONLY: &str = "drafts";
const SOURCED_NOTE_TITLE: &str = "sourced";
const SOURCE_TITLE: &str = "Chen et al. 2024";
const SOURCE_FIRST_PAGE: u32 = 12;
const SOURCE_LAST_PAGE: u32 = 13;
const SEARCH_HIT_LIMIT: usize = 50;

/// The passage text names its note, so a leaked passage is recognisable by title.
fn passage_text_for(title: &str) -> String {
    format!("{SHARED_QUERY_WORD} paragraph written in {title}")
}

fn note_with_marker_passage(title: &str) -> (String, Option<PriorEdge>) {
    (
        format!(
            "{title} opening\n\n## {PASSAGE_HEADING}\n\n{}",
            passage_text_for(title)
        ),
        None,
    )
}

struct SearchableState {
    _dir: tempfile::TempDir,
    state: AppState,
    served_id: String,
    sourced_id: String,
    gated: Vec<(&'static str, String)>,
}

/// The gated fixture plus a served note imported from a source and tagged with a category that
/// is hidden itself (category-only `hidden`: its notes stay served, its name must not appear).
fn searchable_gated_state() -> SearchableState {
    let fixture = gated_book_with_shape(&note_with_marker_passage);
    let book = &fixture.book;
    let mut sourced = book.new_note(ObjectType::Note, SOURCED_NOTE_TITLE).unwrap();
    sourced.body = note_with_marker_passage(SOURCED_NOTE_TITLE).0;
    sourced.categories = vec![
        HIDDEN_CATEGORY_ONLY.to_string(),
        SHARED_CATEGORY.to_string(),
    ];
    sourced.metadata.origin.source = Some(SourceOrigin {
        source_id: "01jf3k6w0000000000000000cd".into(),
        title: SOURCE_TITLE.into(),
        kind: "pdf".into(),
        original_filename: Some("chen-2024.pdf".into()),
        page_start: Some(SOURCE_FIRST_PAGE),
        page_end: Some(SOURCE_LAST_PAGE),
        extra: Default::default(),
    });
    book.save_note(&sourced).unwrap();
    set_category_hidden(book, HIDDEN_CATEGORY_ONLY, true).unwrap();
    let gated = fixture
        .gated_ids()
        .iter()
        .map(|(reason, id)| (*reason, id.to_string()))
        .collect();
    let GatedBook {
        _dir,
        book,
        served_id,
        ..
    } = fixture;
    let state = AppState::new();
    *lock_book(&state.book) = Some(book);
    SearchableState {
        _dir,
        state,
        served_id,
        sourced_id: sourced.id.to_string(),
        gated,
    }
}

fn rest_search_payload(state: &AppState) -> Value {
    response_json(search_response(state, SHARED_QUERY_WORD, SEARCH_HIT_LIMIT))
}

fn mcp_search_payload(state: &AppState) -> Value {
    let result = call_search_tool(
        state,
        &json!({ "q": SHARED_QUERY_WORD, "n": SEARCH_HIT_LIMIT }),
    )
    .unwrap_or_else(|failure| panic!("MCP search failed: {}", failure.message));
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

fn hit_with_id<'a>(hits: &'a Value, id: &str) -> &'a Value {
    hits.as_array()
        .unwrap()
        .iter()
        .find(|hit| hit["id"] == id)
        .unwrap_or_else(|| panic!("no hit for {id} in {hits}"))
}

#[test]
fn rest_and_mcp_search_return_the_same_hits_with_passages_and_source() {
    let searchable = searchable_gated_state();
    let rest_hits = rest_search_payload(&searchable.state);
    assert_eq!(rest_hits, mcp_search_payload(&searchable.state));

    let served = hit_with_id(&rest_hits, &searchable.served_id);
    let passage = &served["passages"][0];
    assert_eq!(passage["heading"], PASSAGE_HEADING);
    assert_eq!(passage["match_kind"], "literal");
    assert!(passage["excerpt"]
        .as_str()
        .unwrap()
        .contains(&passage_text_for("served")));
    assert!(served["source"].is_null());

    let sourced = hit_with_id(&rest_hits, &searchable.sourced_id);
    assert_eq!(sourced["source"]["title"], SOURCE_TITLE);
    assert_eq!(sourced["source"]["kind"], "pdf");
    assert_eq!(sourced["source"]["page_start"], SOURCE_FIRST_PAGE);
    assert_eq!(sourced["source"]["page_end"], SOURCE_LAST_PAGE);
    assert_eq!(sourced["categories"], json!([SHARED_CATEGORY]));
}

#[test]
fn search_on_both_surfaces_never_returns_gated_notes_or_their_passages() {
    let searchable = searchable_gated_state();
    for (surface, hits) in [
        ("REST search", rest_search_payload(&searchable.state)),
        ("MCP search", mcp_search_payload(&searchable.state)),
    ] {
        let mut hit_ids: Vec<&str> = hits
            .as_array()
            .unwrap()
            .iter()
            .map(|hit| hit["id"].as_str().unwrap())
            .collect();
        hit_ids.sort();
        let mut expected = [
            searchable.served_id.as_str(),
            searchable.sourced_id.as_str(),
        ];
        expected.sort();
        assert_eq!(hit_ids, expected, "{surface}");
        let text = hits.to_string();
        for (reason, gated_id) in &searchable.gated {
            assert!(!text.contains(gated_id.as_str()), "{surface}: {reason} id");
        }
        for gated_title in ["excluded", "locked", "diary entry"] {
            assert!(
                !text.contains(&passage_text_for(gated_title)),
                "{surface} leaked a passage of the {gated_title} note"
            );
        }
        for withheld_category in ["diary", HIDDEN_CATEGORY_ONLY] {
            assert!(
                !text.contains(withheld_category),
                "{surface} named the withheld category {withheld_category}"
            );
        }
    }
}

#[test]
fn search_with_no_book_open_is_a_409() {
    let state = AppState::new();
    let (status, _) = response_status_and_body(search_response(&state, SHARED_QUERY_WORD, 1));
    assert_eq!(status, StatusCode::CONFLICT);
}

#[test]
fn api_search_returns_at_most_the_hit_cap_whatever_n_asks_for() {
    let searchable = searchable_gated_state();
    {
        let guard = lock_book(&searchable.state.book);
        let book = guard.as_ref().unwrap();
        for note_number in 0..MAX_API_SEARCH_HIT_COUNT {
            create_core_note_in_shared_category(
                book,
                &note_with_marker_passage,
                &format!("extra {note_number}"),
            );
        }
    }
    let uncapped_request = MAX_API_SEARCH_HIT_COUNT * 1000;
    let hits = response_json(search_response(
        &searchable.state,
        SHARED_QUERY_WORD,
        uncapped_request,
    ));
    assert_eq!(hits.as_array().unwrap().len(), MAX_API_SEARCH_HIT_COUNT);
}

/// One archived, one hidden and one trashed note on top of the gated fixture: every withheld
/// bucket, the final fallback one included, has notes to count.
#[test]
fn settings_visibility_counts_each_withheld_note_once_by_reason() {
    let fixture = gated_book();
    for (title, withhold) in [
        ("archived", set_note_archived as fn(&Book, &str, bool) -> _),
        ("hidden", set_note_hidden),
    ] {
        let id = create_core_note_in_shared_category(&fixture.book, &default_note_shape, title);
        withhold(&fixture.book, &id, true).unwrap();
    }
    let trashed_id =
        create_core_note_in_shared_category(&fixture.book, &default_note_shape, "trashed");
    request_deletion(&fixture.book, &trashed_id).unwrap();
    let book_mutex = Mutex::new(Some(fixture.book));
    let mut scan_ran_unlocked = false;
    let visibility = search_api_book_visibility_off_lock(&book_mutex, |book_root| {
        scan_ran_unlocked = book_mutex.try_lock().is_ok();
        read_all_notes_without_the_book_lock(book_root)
    })
    .unwrap();
    assert!(
        scan_ran_unlocked,
        "the note scan must not hold the book mutex"
    );
    assert_eq!(
        visibility,
        SearchApiBookVisibility {
            book_name: "Test".into(),
            served_note_count: 1,
            withheld_pin_locked_count: 1,
            withheld_excluded_from_search_count: 1,
            withheld_by_category_count: 1,
            withheld_archived_hidden_or_trashed_count: 3,
        }
    );
}

#[test]
fn settings_visibility_refuses_when_another_book_opened_during_the_scan() {
    let first = gated_book();
    let second = gated_book();
    let book_mutex = Mutex::new(Some(first.book));
    let outcome = search_api_book_visibility_off_lock(&book_mutex, |book_root| {
        let notes = read_all_notes_without_the_book_lock(book_root);
        *book_mutex.lock().unwrap() = Some(second.book);
        notes
    });
    assert_eq!(outcome, Err(OffLockQueryError::BookChanged));
}
