//! Hand-rolled MCP "Streamable HTTP" handler (JSON-RPC 2.0 over POST /mcp).
//!
//! Supports: initialize, ping, tools/list, tools/call, and notifications (any message without an
//! `id`), which get `202 Accepted` with no body as the Streamable HTTP transport requires.
//! The read-only tools delegate to the core query helpers, which serve only notes the default
//! search corpus would contain; a gated note answers exactly like a missing one.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Json, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Manager;

use syllepsis_core::{
    app::query::{
        core_notes, notes_by_category, recent_notes, served_note_by_id, served_unsorted_notes,
    },
    app::query_outline::served_book_outline,
    storage::Book,
};

use crate::state::AppState;

use super::mcp_catalogue::{tools_list, TOOL_NAMES};
use super::rest::NOTE_NOT_FOUND_MESSAGE;
use super::semantic_tools::{
    duplicate_pairs_without_holding_lock, note_overlaps_without_holding_lock,
    related_notes_for_api, ApiToolFailure,
};
use super::unlocked_search::search_open_book_without_holding_lock;
use super::ApiState;
use crate::book_lock::lock_book;

const JSONRPC_METHOD_NOT_FOUND: i32 = -32601;
const JSONRPC_INVALID_PARAMS: i32 = -32602;
const JSONRPC_SERVER_ERROR: i32 = -32000;
const DEFAULT_TOOL_RESULT_COUNT: u64 = 10;

// ── JSON-RPC shapes ───────────────────────────────────────────────────────────

#[derive(Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct JsonRpcRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-bindings", ts(optional))]
    error: Option<JsonRpcError>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
struct JsonRpcError {
    code: i32,
    message: String,
}

fn rpc_ok(id: Value, result: Value) -> Response {
    Json(JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: Some(result),
        error: None,
    })
    .into_response()
}

fn rpc_err(id: Value, code: i32, message: impl Into<String>) -> Response {
    Json(JsonRpcResponse {
        jsonrpc: "2.0",
        id,
        result: None,
        error: Some(JsonRpcError {
            code,
            message: message.into(),
        }),
    })
    .into_response()
}

/// A tool call that could not produce a result, carrying its JSON-RPC error code.
pub(crate) struct ToolFailure {
    pub code: i32,
    pub message: String,
}

impl ToolFailure {
    fn invalid_params(message: impl Into<String>) -> Self {
        ToolFailure {
            code: JSONRPC_INVALID_PARAMS,
            message: message.into(),
        }
    }

    fn server(message: impl std::fmt::Display) -> Self {
        ToolFailure {
            code: JSONRPC_SERVER_ERROR,
            message: message.to_string(),
        }
    }
}

// ── Handler ───────────────────────────────────────────────────────────────────

pub async fn mcp_handler(State(api): State<ApiState>, Json(req): Json<JsonRpcRequest>) -> Response {
    if let Some(response) = respond_without_book(&req) {
        return response;
    }
    // `respond_without_book` answers notifications and every method except `tools/call`.
    let id = req.id.unwrap_or(Value::Null);
    let params = req.params.unwrap_or(Value::Object(Default::default()));
    let tool = params
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or(Value::Object(Default::default()));
    dispatch_tool(id, tool, args, api).await
}

/// Answer every message that does not need the open book; `None` means it is a `tools/call`
/// request. A message without an `id` is a notification: JSON-RPC forbids replying to it, and the
/// Streamable HTTP transport acknowledges it with `202 Accepted` and an empty body.
pub(crate) fn respond_without_book(req: &JsonRpcRequest) -> Option<Response> {
    let Some(id) = req.id.clone() else {
        return Some(StatusCode::ACCEPTED.into_response());
    };
    match req.method.as_str() {
        "initialize" => Some(rpc_ok(
            id,
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "syllepsis-search", "version": "1.0" }
            }),
        )),
        "ping" => Some(rpc_ok(id, json!({}))),
        "tools/list" => Some(rpc_ok(id, tools_list())),
        "tools/call" => None,
        other => Some(rpc_err(
            id,
            JSONRPC_METHOD_NOT_FOUND,
            format!("method not found: {other}"),
        )),
    }
}

async fn dispatch_tool(id: Value, tool: String, args: Value, api: ApiState) -> Response {
    if !TOOL_NAMES.contains(&tool.as_str()) {
        return rpc_err(
            id,
            JSONRPC_METHOD_NOT_FOUND,
            format!("unknown tool: {tool}"),
        );
    }
    let worker_failure_id = id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = api.handle.state::<AppState>();
        let outcome = match tool.as_str() {
            // Locks the book itself, releasing it while the query embeds.
            "search" => call_search_tool(&state, &args),
            // These lock the book themselves too, releasing it while scoring where that is heavy.
            "related_notes" | "note_overlaps" | "duplicate_pairs" => {
                call_semantic_tool(&state, &tool, &args)
            }
            _ => {
                let guard = lock_book(&state.book);
                let Some(book) = guard.as_ref() else {
                    return rpc_err(id, JSONRPC_SERVER_ERROR, "no book is open");
                };
                call_book_tool(book, &tool, &args)
            }
        };
        match outcome {
            Ok(result) => rpc_ok(id, result),
            Err(failure) => rpc_err(id, failure.code, failure.message),
        }
    })
    .await
    .unwrap_or_else(|e| {
        rpc_err(
            worker_failure_id,
            JSONRPC_SERVER_ERROR,
            format!("worker failed: {e}"),
        )
    })
}

/// MCP tool results carry their payload as a single text content block.
fn tool_text_result(payload: &impl Serialize) -> Value {
    let text = serde_json::to_string(payload).unwrap_or_default();
    json!({ "content": [{ "type": "text", "text": text }] })
}

fn required_string_argument<'a>(args: &'a Value, name: &str) -> Result<&'a str, ToolFailure> {
    args.get(name)
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolFailure::invalid_params(format!("missing required argument: {name}")))
}

fn result_count_argument(args: &Value) -> usize {
    args.get("n")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_TOOL_RESULT_COUNT) as usize
}

fn call_search_tool(state: &AppState, args: &Value) -> Result<Value, ToolFailure> {
    let q = required_string_argument(args, "q")?;
    let n = result_count_argument(args);
    let results = search_open_book_without_holding_lock(state, q)
        .map_err(|failure| ToolFailure::server(failure.message()))?;
    let items: Vec<Value> = results
        .hits
        .iter()
        .take(n)
        .map(|hit| {
            json!({
                "id": hit.note_id,
                "title": hit.title,
                "summary": hit.summary,
                "relevance": hit.relevance(),
                "categories": hit.categories,
                "updated": hit.updated.to_rfc3339()
            })
        })
        .collect();
    Ok(tool_text_result(&items))
}

/// The tools that also need the shared search cache. A gated or missing note gets the same
/// failure as `get_note` on one.
pub(crate) fn call_semantic_tool(
    state: &AppState,
    tool: &str,
    args: &Value,
) -> Result<Value, ToolFailure> {
    let n = result_count_argument(args);
    let outcome = match tool {
        "related_notes" => related_notes_for_api(state, required_string_argument(args, "id")?, n)
            .map(|related| tool_text_result(&related)),
        "note_overlaps" => {
            note_overlaps_without_holding_lock(state, required_string_argument(args, "id")?, n)
                .map(|overlaps| tool_text_result(&overlaps))
        }
        "duplicate_pairs" => {
            duplicate_pairs_without_holding_lock(state, n).map(|pairs| tool_text_result(&pairs))
        }
        other => {
            return Err(ToolFailure {
                code: JSONRPC_METHOD_NOT_FOUND,
                message: format!("unknown tool: {other}"),
            })
        }
    };
    outcome.map_err(|failure: ApiToolFailure| ToolFailure::server(failure.message()))
}

/// The book-only tools (everything but `search` and the semantic tools, which also need the
/// local AI query lane or the search cache).
pub(crate) fn call_book_tool(book: &Book, tool: &str, args: &Value) -> Result<Value, ToolFailure> {
    match tool {
        "get_note" => {
            let note_id = required_string_argument(args, "id")?;
            // Gated and missing notes share one error so a client cannot probe for private notes.
            match served_note_by_id(book, note_id).map_err(ToolFailure::server)? {
                Some(note) => Ok(tool_text_result(&note)),
                None => Err(ToolFailure::server(NOTE_NOT_FOUND_MESSAGE)),
            }
        }
        "recent_notes" => recent_notes(book, result_count_argument(args))
            .map(|notes| tool_text_result(&notes))
            .map_err(ToolFailure::server),
        "core_notes" => core_notes(book)
            .map(|notes| tool_text_result(&notes))
            .map_err(ToolFailure::server),
        "unsorted_notes" => served_unsorted_notes(book, result_count_argument(args))
            .map(|notes| tool_text_result(&notes))
            .map_err(ToolFailure::server),
        "book_outline" => served_book_outline(book)
            .map(|outline| tool_text_result(&outline))
            .map_err(ToolFailure::server),
        "notes_by_category" => {
            let category = required_string_argument(args, "category")?;
            notes_by_category(book, category)
                .map(|notes| tool_text_result(&notes))
                .map_err(ToolFailure::server)
        }
        other => Err(ToolFailure {
            code: JSONRPC_METHOD_NOT_FOUND,
            message: format!("unknown tool: {other}"),
        }),
    }
}
