//! Search-API surface tests that need no live `AppHandle`: the REST/MCP privacy gate (driven
//! through the book-level responders the handlers delegate to) and MCP protocol messages.

use axum::{http::StatusCode, response::Response};
use serde_json::{json, Value};
use syllepsis_core::{
    app::{
        lifecycle::{set_category_private, set_note_exclude_from_search},
        pinlock::{set_book_pin, set_note_pin_locked},
    },
    model::{ObjectType, PriorEdge, Priority},
    storage::Book,
};

use super::mcp::{call_book_tool, respond_without_book, JsonRpcRequest};
use super::rest::{category_response, core_response, note_response, recent_response};

const SHARED_CATEGORY: &str = "science";

/// A served note plus an excluded-from-search note, a PIN-locked note, and a note in a private
/// category, all Core priority and in one shared category, so every endpoint would return all of
/// them if the gate were missing.
struct GatedBook {
    _dir: tempfile::TempDir,
    book: Book,
    served_id: String,
    excluded_id: String,
    locked_id: String,
    private_category_id: String,
}

impl GatedBook {
    fn gated_ids(&self) -> [(&'static str, &str); 3] {
        [
            ("excluded", self.excluded_id.as_str()),
            ("locked", self.locked_id.as_str()),
            ("private-category", self.private_category_id.as_str()),
        ]
    }
}

/// How each fixture note is written: its body and prior, from its title.
type NoteShape = dyn Fn(&str) -> (String, Option<PriorEdge>);

fn default_note_shape(title: &str) -> (String, Option<PriorEdge>) {
    (format!("{title} body"), None)
}

fn create_core_note_in_shared_category(book: &Book, shape: &NoteShape, title: &str) -> String {
    create_core_note_in_categories(book, shape, title, &[SHARED_CATEGORY])
}

fn create_core_note_in_categories(
    book: &Book,
    shape: &NoteShape,
    title: &str,
    categories: &[&str],
) -> String {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    (note.body, note.prior) = shape(title);
    note.categories = categories.iter().map(|c| c.to_string()).collect();
    note.metadata.classification.priority = Priority::Core;
    book.save_note(&note).unwrap();
    note.id.as_str().to_string()
}

fn gated_book() -> GatedBook {
    gated_book_with_shape(&default_note_shape)
}

fn gated_book_with_shape(shape: &NoteShape) -> GatedBook {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    let served_id = create_core_note_in_shared_category(&book, shape, "served");
    let excluded_id = create_core_note_in_shared_category(&book, shape, "excluded");
    set_note_exclude_from_search(&book, &excluded_id, true).unwrap();
    let locked_id = create_core_note_in_shared_category(&book, shape, "locked");
    let key = set_book_pin(&book, "123456", None).unwrap();
    set_note_pin_locked(&book, &locked_id, true, &key).unwrap();
    let private_category_id =
        create_core_note_in_categories(&book, shape, "diary entry", &[SHARED_CATEGORY, "diary"]);
    set_category_private(&book, "diary", true).unwrap();
    GatedBook {
        _dir: dir,
        book,
        served_id,
        excluded_id,
        locked_id,
        private_category_id,
    }
}

fn response_status_and_body(response: Response) -> (StatusCode, Vec<u8>) {
    let status = response.status();
    let bytes =
        tauri::async_runtime::block_on(axum::body::to_bytes(response.into_body(), usize::MAX))
            .unwrap();
    (status, bytes.to_vec())
}

fn response_json(response: Response) -> Value {
    let (status, body) = response_status_and_body(response);
    assert_eq!(status, StatusCode::OK);
    serde_json::from_slice(&body).unwrap()
}

fn ids_in_note_array(notes: &Value) -> Vec<String> {
    notes
        .as_array()
        .expect("note array")
        .iter()
        .map(|note| note["id"].as_str().unwrap().to_string())
        .collect()
}

fn assert_list_serves_only_the_served_note(fixture: &GatedBook, notes: &Value, endpoint: &str) {
    let ids = ids_in_note_array(notes);
    for (reason, gated_id) in fixture.gated_ids() {
        assert!(
            !ids.iter().any(|id| id == gated_id),
            "{endpoint} leaked the {reason} note"
        );
    }
    assert_eq!(ids, vec![fixture.served_id.clone()], "{endpoint}");
}

// ── REST ──────────────────────────────────────────────────────────────────────

#[test]
fn rest_list_endpoints_serve_only_searchable_notes() {
    let fixture = gated_book();
    let book = &fixture.book;
    for (endpoint, response) in [
        ("recent", recent_response(book, 50)),
        ("core", core_response(book)),
        ("category", category_response(book, SHARED_CATEGORY)),
    ] {
        assert_list_serves_only_the_served_note(&fixture, &response_json(response), endpoint);
    }
}

#[test]
fn rest_note_by_id_returns_the_missing_note_404_for_gated_notes() {
    let fixture = gated_book();
    let served = response_json(note_response(&fixture.book, &fixture.served_id));
    assert_eq!(served["id"], fixture.served_id.as_str());

    let missing_id = syllepsis_core::NoteId::generate("note", "missing");
    let missing = response_status_and_body(note_response(&fixture.book, missing_id.as_str()));
    assert_eq!(missing.0, StatusCode::NOT_FOUND);
    for (reason, gated_id) in fixture.gated_ids() {
        assert_eq!(
            response_status_and_body(note_response(&fixture.book, gated_id)),
            missing,
            "the {reason} note must be indistinguishable from a missing one"
        );
    }
}

#[test]
fn rest_note_by_id_answers_an_unparseable_note_file_with_the_missing_note_404() {
    let fixture = gated_book();
    let note_path = fixture.book.root.join(format!("{}.md", fixture.served_id));
    assert!(note_path.is_file());
    std::fs::write(&note_path, "---\nid: [unclosed\n---\nbody\n").unwrap();

    let missing_id = syllepsis_core::NoteId::generate("note", "missing");
    let missing = response_status_and_body(note_response(&fixture.book, missing_id.as_str()));
    assert_eq!(
        response_status_and_body(note_response(&fixture.book, &fixture.served_id)),
        missing
    );
}

// ── MCP tools ─────────────────────────────────────────────────────────────────

fn mcp_tool_payload(book: &Book, tool: &str, args: Value) -> Value {
    let result = call_book_tool(book, tool, &args).unwrap_or_else(|failure| {
        panic!("{tool} failed: {}", failure.message);
    });
    let text = result["content"][0]["text"].as_str().unwrap();
    serde_json::from_str(text).unwrap()
}

#[test]
fn mcp_list_tools_serve_only_searchable_notes() {
    let fixture = gated_book();
    let book = &fixture.book;
    for (tool, args) in [
        ("recent_notes", json!({ "n": 50 })),
        ("core_notes", json!({})),
        ("notes_by_category", json!({ "category": SHARED_CATEGORY })),
    ] {
        let notes = mcp_tool_payload(book, tool, args);
        assert_list_serves_only_the_served_note(&fixture, &notes, tool);
    }
}

#[test]
fn mcp_get_note_reports_gated_notes_exactly_like_missing_ones() {
    let fixture = gated_book();
    let served = mcp_tool_payload(
        &fixture.book,
        "get_note",
        json!({ "id": fixture.served_id }),
    );
    assert_eq!(served["id"], fixture.served_id.as_str());

    let failure_for = |id: &str| {
        let failure = call_book_tool(&fixture.book, "get_note", &json!({ "id": id }))
            .expect_err("gated or missing note must not be returned");
        (failure.code, failure.message)
    };
    let missing_id = syllepsis_core::NoteId::generate("note", "missing");
    let missing = failure_for(missing_id.as_str());
    for (reason, gated_id) in fixture.gated_ids() {
        assert_eq!(failure_for(gated_id), missing, "{reason} note");
    }
}

// ── References inside served notes ────────────────────────────────────────────

/// A served note whose `prior` names the PIN-locked note and whose fork origin names the
/// excluded one: both ids embed a title slug, so neither may reach a client.
fn save_served_note_referencing_gated_notes(fixture: &GatedBook) -> String {
    use syllepsis_core::model::{ForkInfo, PriorKind};
    use syllepsis_core::NoteId;
    let book = &fixture.book;
    let mut note = book.new_note(ObjectType::Note, "referencing").unwrap();
    note.categories = vec![SHARED_CATEGORY.to_string()];
    note.prior = Some(PriorEdge::follows(
        NoteId::parse(&fixture.locked_id).unwrap(),
        PriorKind::NewParagraph,
    ));
    note.metadata.fork = Some(ForkInfo {
        forked_from: NoteId::parse(&fixture.excluded_id).unwrap(),
        forked_at: chrono::Utc::now(),
        extra: Default::default(),
    });
    book.save_note(&note).unwrap();
    note.id.as_str().to_string()
}

fn assert_payload_names_no_gated_note(fixture: &GatedBook, payload: &Value, surface: &str) {
    let text = payload.to_string();
    for (reason, gated_id) in fixture.gated_ids() {
        assert!(
            !text.contains(gated_id),
            "{surface} named the {reason} note"
        );
    }
}

#[test]
fn rest_and_mcp_payloads_drop_references_to_gated_notes() {
    let fixture = gated_book();
    let referencing_id = save_served_note_referencing_gated_notes(&fixture);
    let book = &fixture.book;
    let rest_note = response_json(note_response(book, &referencing_id));
    assert!(rest_note["prior"].is_null());
    assert_payload_names_no_gated_note(&fixture, &rest_note, "REST note");
    assert_payload_names_no_gated_note(
        &fixture,
        &response_json(recent_response(book, 50)),
        "REST recent",
    );
    let mcp_note = mcp_tool_payload(book, "get_note", json!({ "id": referencing_id }));
    assert_payload_names_no_gated_note(&fixture, &mcp_note, "MCP get_note");
    let mcp_list = mcp_tool_payload(book, "core_notes", json!({}));
    assert_payload_names_no_gated_note(&fixture, &mcp_list, "MCP core_notes");
}

// ── MCP protocol ──────────────────────────────────────────────────────────────

fn json_rpc_message(id: Option<Value>, method: &str) -> JsonRpcRequest {
    JsonRpcRequest {
        jsonrpc: Some("2.0".to_string()),
        id,
        method: method.to_string(),
        params: None,
    }
}

#[test]
fn mcp_notifications_get_202_with_an_empty_body() {
    for method in ["notifications/initialized", "notifications/cancelled"] {
        let response = respond_without_book(&json_rpc_message(None, method))
            .expect("notifications never reach tool dispatch");
        let (status, body) = response_status_and_body(response);
        assert_eq!(status, StatusCode::ACCEPTED, "{method}");
        assert!(body.is_empty(), "{method} must not get a JSON-RPC body");
    }
}

#[test]
fn mcp_ping_returns_an_empty_result() {
    let response = respond_without_book(&json_rpc_message(Some(json!(7)), "ping")).unwrap();
    assert_eq!(
        response_json(response),
        json!({ "jsonrpc": "2.0", "id": 7, "result": {} })
    );
}

#[test]
fn mcp_unknown_request_method_still_gets_method_not_found() {
    let response = respond_without_book(&json_rpc_message(Some(json!(1)), "bogus")).unwrap();
    assert_eq!(response_json(response)["error"]["code"], -32601);
    assert!(respond_without_book(&json_rpc_message(Some(json!(2)), "tools/call")).is_none());
}

// ── Semantic and outline tools ────────────────────────────────────────────────

#[path = "privacy_tests_tools.rs"]
mod tools;

// ── Search ────────────────────────────────────────────────────────────────────

#[path = "privacy_tests_search.rs"]
mod search;
