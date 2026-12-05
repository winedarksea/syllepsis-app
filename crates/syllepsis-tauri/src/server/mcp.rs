//! Hand-rolled MCP "Streamable HTTP" handler (JSON-RPC 2.0 over POST /mcp).
//!
//! Supports: initialize, ping, tools/list, tools/call, and notifications (any message without an
//! `id`), which get `202 Accepted` with no body as the Streamable HTTP transport requires.
//! The five read-only tools delegate directly to the core query helpers, which serve only notes
//! the default search corpus would contain.

use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Json, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::Manager;

use syllepsis_core::{
    app::{
        query::{core_notes, notes_by_category, recent_notes, served_note_by_id},
        search::search_with_query_embedding,
    },
    search::SearchFilter,
    storage::Book,
};

use crate::state::AppState;

use super::rest::NOTE_NOT_FOUND_MESSAGE;
use super::ApiState;
use crate::book_lock::lock_book;

const JSONRPC_METHOD_NOT_FOUND: i32 = -32601;
const JSONRPC_INVALID_PARAMS: i32 = -32602;
const JSONRPC_SERVER_ERROR: i32 = -32000;
const DEFAULT_TOOL_RESULT_COUNT: u64 = 10;

// ── JSON-RPC shapes ───────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: Option<String>,
    pub id: Option<Value>,
    pub method: String,
    pub params: Option<Value>,
}

#[derive(Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Serialize)]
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

// ── Tool catalogue ────────────────────────────────────────────────────────────

const TOOL_NAMES: [&str; 5] = [
    "search",
    "get_note",
    "recent_notes",
    "core_notes",
    "notes_by_category",
];

fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "search",
                "description": "Full hybrid search (exact + BM25 + vector fused with RRF).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "q": { "type": "string", "description": "Search query" },
                        "n": { "type": "integer", "description": "Max results (default 10)" }
                    },
                    "required": ["q"]
                }
            },
            {
                "name": "get_note",
                "description": "Fetch a single note by its ULID.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "Note ULID" }
                    },
                    "required": ["id"]
                }
            },
            {
                "name": "recent_notes",
                "description": "Most recently updated visible notes.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "n": { "type": "integer", "description": "Max results (default 10)" }
                    }
                }
            },
            {
                "name": "core_notes",
                "description": "Notes marked as Core priority.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "notes_by_category",
                "description": "All visible notes in a category.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "category": { "type": "string", "description": "Category name (case-sensitive)" }
                    },
                    "required": ["category"]
                }
            }
        ]
    })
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
        let guard = lock_book(&state.book);
        let Some(book) = guard.as_ref() else {
            return rpc_err(id, JSONRPC_SERVER_ERROR, "no book is open");
        };
        let outcome = if tool == "search" {
            call_search_tool(book, &state, &args)
        } else {
            call_book_tool(book, &tool, &args)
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

fn call_search_tool(book: &Book, state: &AppState, args: &Value) -> Result<Value, ToolFailure> {
    let q = required_string_argument(args, "q")?.to_string();
    let n = result_count_argument(args);
    let filter = SearchFilter::default();
    let embedding = state.local_ai.submit_query(book, q.clone()).ok();
    let results = search_with_query_embedding(book, &q, &filter, embedding.as_ref())
        .map_err(ToolFailure::server)?;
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

/// The book-only tools (everything but `search`, which also needs the local AI query lane).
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
