//! The gated-note cases for the semantic and outline tools (related_notes, note_overlaps,
//! duplicate_pairs, book_outline, unsorted_notes) on both surfaces. Uses the parent module's
//! [`GatedBook`] fixture, with bodies that overlap the served note so every tool would surface
//! the gated notes if the gate were missing.

use super::*;
use crate::book_lock::lock_book;
use crate::state::AppState;
use syllepsis_core::model::Category;
use syllepsis_core::storage::NoteStore;

use super::super::mcp::call_semantic_tool;
use super::super::rest::{outline_response, semantic_tool_response, unsorted_response};
use super::super::semantic_tools::{
    duplicate_pairs_without_holding_lock, note_overlaps_without_holding_lock,
    related_notes_for_api, ApiToolFailure,
};

const WORDS_PER_PARAGRAPH: usize = 40;
const SERVED_NOTE_PARAGRAPHS: std::ops::Range<usize> = 0..12;

/// Paragraphs of unique words; the same index always gives the same paragraph, so a note made of
/// a subset is contained in one made of a superset.
fn paragraphs(indices: impl IntoIterator<Item = usize>) -> String {
    indices
        .into_iter()
        .map(|paragraph| {
            (0..WORDS_PER_PARAGRAPH)
                .map(|word| format!("p{paragraph}w{word}"))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// The served note holds paragraphs 0..12; every gated note repeats three of them, and every note
/// opens the shared chapter, so overlaps, duplicates and the outline would all list them.
fn overlapping_placed_note_shape(title: &str) -> (String, Option<PriorEdge>) {
    let body = if title == "served" {
        paragraphs(SERVED_NOTE_PARAGRAPHS)
    } else {
        paragraphs([2, 3, 4])
    };
    (body, Some(PriorEdge::starts_category(SHARED_CATEGORY)))
}

const GATED_TITLES: [&str; 3] = ["excluded", "locked", "diary entry"];

struct GatedState {
    _dir: tempfile::TempDir,
    state: AppState,
    served_id: String,
    gated_ids: Vec<(&'static str, String)>,
}

/// The overlapping fixture opened in an app state, plus a served copy of paragraphs 6..9 so the
/// tools have a real result to return.
fn gated_state() -> (GatedState, String) {
    let fixture = gated_book_with_shape(&overlapping_placed_note_shape);
    fixture
        .book
        .store
        .write_category(&Category::new(SHARED_CATEGORY))
        .unwrap();
    let mut served_copy = fixture
        .book
        .new_note(ObjectType::Note, "served copy")
        .unwrap();
    served_copy.body = paragraphs([6, 7, 8]);
    fixture.book.save_note(&served_copy).unwrap();
    let gated_ids = fixture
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
    let gated = GatedState {
        _dir,
        state,
        served_id,
        gated_ids,
    };
    (gated, served_copy.id.to_string())
}

fn assert_names_no_gated_note(gated: &GatedState, payload: &Value, surface: &str) {
    let text = payload.to_string();
    for (reason, gated_id) in &gated.gated_ids {
        assert!(
            !text.contains(gated_id.as_str()),
            "{surface} named the {reason} note"
        );
    }
    for title in GATED_TITLES {
        assert!(
            !text.contains(&format!("\"title\":\"{title}\"")),
            "{surface} carried the gated title {title}"
        );
    }
    assert!(
        !text.contains("diary"),
        "{surface} named the private category"
    );
}

fn mcp_semantic_payload(state: &AppState, tool: &str, args: Value) -> Value {
    let result = call_semantic_tool(state, tool, &args)
        .unwrap_or_else(|failure| panic!("{tool} failed: {}", failure.message));
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[test]
fn semantic_tools_answer_a_gated_note_exactly_like_a_missing_one() {
    let (gated, _) = gated_state();
    let state = &gated.state;
    let missing_id = syllepsis_core::NoteId::generate("note", "missing").to_string();
    let get_note_missing = {
        let guard = lock_book(&state.book);
        let failure = call_book_tool(
            guard.as_ref().unwrap(),
            "get_note",
            &json!({ "id": missing_id }),
        )
        .expect_err("missing note");
        (failure.code, failure.message)
    };
    let rest_missing = response_status_and_body(note_response(
        lock_book(&state.book).as_ref().unwrap(),
        &missing_id,
    ));
    for (reason, gated_id) in &gated.gated_ids {
        for (tool, outcome) in [
            (
                "related_notes",
                related_notes_for_api(state, gated_id, 10).map(|_| ()),
            ),
            (
                "note_overlaps",
                note_overlaps_without_holding_lock(state, gated_id, 10).map(|_| ()),
            ),
        ] {
            assert_eq!(
                outcome,
                Err(ApiToolFailure::NoteNotFound),
                "{tool}: {reason}"
            );
            let rest = response_status_and_body(semantic_tool_response(outcome));
            assert_eq!(rest, rest_missing, "REST {tool} must 404 the {reason} note");
            let mcp_failure = call_semantic_tool(state, tool, &json!({ "id": gated_id }))
                .expect_err("gated note must not be returned");
            assert_eq!(
                (mcp_failure.code, mcp_failure.message),
                get_note_missing,
                "MCP {tool}: {reason}"
            );
        }
    }
}

#[test]
fn overlaps_and_duplicates_list_served_notes_but_never_gated_ones() {
    let (gated, served_copy_id) = gated_state();
    let state = &gated.state;

    let overlaps = note_overlaps_without_holding_lock(state, &gated.served_id, 10).unwrap();
    let overlap_ids: Vec<&str> = overlaps.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(overlap_ids, vec![served_copy_id.as_str()]);
    let mcp_overlaps =
        mcp_semantic_payload(state, "note_overlaps", json!({ "id": gated.served_id }));
    assert_names_no_gated_note(&gated, &mcp_overlaps, "MCP note_overlaps");

    let pairs = duplicate_pairs_without_holding_lock(state, 10).unwrap();
    assert_eq!(pairs.len(), 1, "{pairs:?}");
    let mut pair_ids = [pairs[0].a_id.clone(), pairs[0].b_id.clone()];
    pair_ids.sort();
    let mut expected = [gated.served_id.clone(), served_copy_id];
    expected.sort();
    assert_eq!(pair_ids, expected);
    let rest_pairs = response_json(semantic_tool_response(
        duplicate_pairs_without_holding_lock(state, 10),
    ));
    assert_names_no_gated_note(&gated, &rest_pairs, "REST duplicates");
    let mcp_pairs = mcp_semantic_payload(state, "duplicate_pairs", json!({}));
    assert_names_no_gated_note(&gated, &mcp_pairs, "MCP duplicate_pairs");

    // No embedder in tests, so the related list is empty; this checks it is served, not gated.
    let related = mcp_semantic_payload(state, "related_notes", json!({ "id": gated.served_id }));
    assert_names_no_gated_note(&gated, &related, "MCP related_notes");
}

#[test]
fn outline_lists_only_served_titles_on_both_surfaces() {
    let (gated, _) = gated_state();
    let guard = lock_book(&gated.state.book);
    let book = guard.as_ref().unwrap();
    let expected = json!([
        {
            "kind": "heading",
            "level": Category::new(SHARED_CATEGORY).heading_level,
            "text": SHARED_CATEGORY
        },
        { "kind": "note", "id": gated.served_id, "title": "served" }
    ]);
    let rest_outline = response_json(outline_response(book));
    assert_eq!(rest_outline, expected);
    assert_names_no_gated_note(&gated, &rest_outline, "REST outline");
    let mcp_outline = mcp_tool_payload(book, "book_outline", json!({}));
    assert_eq!(mcp_outline, expected);
}

#[test]
fn unsorted_notes_serve_only_searchable_notes_on_both_surfaces() {
    // The default fixture leaves every note unsorted, gated ones included.
    let fixture = gated_book();
    let book = &fixture.book;
    assert_list_serves_only_the_served_note(
        &fixture,
        &response_json(unsorted_response(book, 50)),
        "REST unsorted",
    );
    assert_list_serves_only_the_served_note(
        &fixture,
        &mcp_tool_payload(book, "unsorted_notes", json!({ "n": 50 })),
        "MCP unsorted_notes",
    );
}

#[test]
fn duplicate_pairs_with_no_book_open_is_a_409_not_a_500() {
    let state = AppState::new();
    let outcome = duplicate_pairs_without_holding_lock(&state, 10);
    assert_eq!(outcome, Err(ApiToolFailure::NoBookOpen));
    let (status, _) = response_status_and_body(semantic_tool_response(outcome));
    assert_eq!(status, StatusCode::CONFLICT);
}
