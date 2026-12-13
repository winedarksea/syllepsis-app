//! Self-documenting endpoints: GET / and GET /openapi.json (no auth required).

use axum::response::{IntoResponse, Json};
use serde_json::{json, Value};

use super::api_search_hit::MAX_API_SEARCH_HIT_COUNT;

pub async fn index_handler() -> impl IntoResponse {
    Json(index_document())
}

pub async fn openapi_handler() -> impl IntoResponse {
    Json(openapi_document())
}

fn index_document() -> Value {
    json!({
        "name": "Syllepsis Search API",
        "description": "Localhost-only read-only REST + MCP RAG API. All /api/* and /mcp routes require Authorization: Bearer <token>.",
        "endpoints": {
            "GET /": "This index",
            "GET /openapi.json": "OpenAPI 3.1 specification",
            "GET /api/search?q=<query>&n=<count>": "Hybrid search results",
            "GET /api/notes/{id}": "Single note by ID",
            "GET /api/notes/recent?n=<count>": "Most recently updated notes",
            "GET /api/notes/core": "Notes with Core priority",
            "GET /api/notes/category/{cat}": "Notes in a category",
            "GET /api/notes/unsorted?n=<count>": "Newest notes not yet placed in the book",
            "GET /api/notes/{id}/related?n=<count>": "Semantically related notes (id, title, summary, categories, similarity)",
            "GET /api/notes/{id}/overlaps?n=<count>": "Notes repeating part of this note or that it repeats (id, title, score, direction, this note's matched passages)",
            "GET /api/duplicates?n=<count>": "Likely duplicate pairs; pairs the user dismissed or already linked are left out",
            "GET /api/outline": "Book outline in reading order: chapter headings and note titles only",
            "POST /mcp": "MCP JSON-RPC 2.0 endpoint (tools: search, get_note, recent_notes, core_notes, notes_by_category, related_notes, note_overlaps, duplicate_pairs, book_outline, unsorted_notes)"
        },
        "privacy": "Every route serves only notes in the default search corpus: hidden, archived, trashed, search-excluded and PIN-locked notes (directly or through a category) are never returned, and a request naming one gets the same 404 / error as a missing note. Withheld category names are left out of every payload."
    })
}

/// `ApiSearchHit` (`super::api_search_hit`), shared by REST search and the MCP `search` tool.
/// Its own function: inlined, the document's `json!` exceeds the macro recursion limit.
fn search_hit_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string" },
            "title": { "type": "string" },
            "summary": { "type": "string" },
            "first_line": { "type": "string" },
            "relevance": { "type": "number" },
            "score": { "type": "number" },
            "object_type": { "type": "string" },
            "categories": { "type": "array", "items": { "type": "string" } },
            "updated": { "type": "string", "format": "date-time" },
            "passages": {
                "type": "array",
                "description": "Where in the note the query matched, best first",
                "items": {
                    "type": "object",
                    "properties": {
                        "heading": { "type": ["string", "null"] },
                        "heading_slug": { "type": ["string", "null"] },
                        "excerpt": { "type": "string" },
                        "quote": { "type": "string" },
                        "match_kind": { "type": "string", "enum": ["literal", "meaning"] }
                    }
                }
            },
            "source": {
                "type": ["object", "null"],
                "description": "The external document an imported note came from",
                "properties": {
                    "source_id": { "type": "string" },
                    "title": { "type": "string" },
                    "kind": { "type": ["string", "null"] },
                    "original_filename": { "type": ["string", "null"] },
                    "page_start": { "type": ["integer", "null"] },
                    "page_end": { "type": ["integer", "null"] }
                }
            }
        }
    })
}

fn openapi_document() -> Value {
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Syllepsis Search API",
            "description": "Localhost read-only search API for the open Syllepsis book.",
            "version": "1.0.0"
        },
        "servers": [{ "url": "http://127.0.0.1:{port}", "description": "Local Syllepsis instance" }],
        "security": [{ "BearerAuth": [] }],
        "components": {
            "securitySchemes": {
                "BearerAuth": { "type": "http", "scheme": "bearer" }
            }
        },
        "paths": {
            "/api/search": {
                "get": {
                    "summary": "Hybrid search",
                    "parameters": [
                        { "name": "q", "in": "query", "required": true, "schema": { "type": "string" } },
                        { "name": "n", "in": "query", "schema": { "type": "integer", "default": 10, "maximum": MAX_API_SEARCH_HIT_COUNT } }
                    ],
                    "responses": {
                        "200": {
                            "description": "Search hits",
                            "content": {
                                "application/json": {
                                    "schema": { "type": "array", "items": search_hit_schema() }
                                }
                            }
                        },
                        "401": { "description": "Unauthorized" },
                        "409": { "description": "No book open" }
                    }
                }
            },
            "/api/notes/{id}": {
                "get": {
                    "summary": "Get a single note",
                    "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": {
                        "200": { "description": "Note DTO" },
                        "401": { "description": "Unauthorized" },
                        "404": { "description": "Note not found" },
                        "409": { "description": "No book open" }
                    }
                }
            },
            "/api/notes/recent": {
                "get": {
                    "summary": "Recently updated notes",
                    "parameters": [{ "name": "n", "in": "query", "schema": { "type": "integer", "default": 10 } }],
                    "responses": {
                        "200": { "description": "Array of note DTOs" },
                        "401": { "description": "Unauthorized" },
                        "409": { "description": "No book open" }
                    }
                }
            },
            "/api/notes/core": {
                "get": {
                    "summary": "Notes with Core priority",
                    "responses": {
                        "200": { "description": "Array of note DTOs" },
                        "401": { "description": "Unauthorized" },
                        "409": { "description": "No book open" }
                    }
                }
            },
            "/api/notes/category/{cat}": {
                "get": {
                    "summary": "Notes in a category",
                    "parameters": [{ "name": "cat", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": {
                        "200": { "description": "Array of note DTOs" },
                        "401": { "description": "Unauthorized" },
                        "409": { "description": "No book open" }
                    }
                }
            },
            "/api/notes/unsorted": {
                "get": {
                    "summary": "Unsorted notes, newest first",
                    "parameters": [count_parameter()],
                    "responses": list_responses("Array of note DTOs")
                }
            },
            "/api/notes/{id}/related": {
                "get": {
                    "summary": "Semantically related notes (empty until notes are embedded)",
                    "parameters": [id_parameter(), count_parameter()],
                    "responses": note_scoped_responses("Array of { id, title, summary, categories, similarity }")
                }
            },
            "/api/notes/{id}/overlaps": {
                "get": {
                    "summary": "Notes that repeat part of this note or that it repeats",
                    "description": "Each match carries the candidate's id, title, containment score and direction, and only this note's matched passages (query_passages).",
                    "parameters": [id_parameter(), count_parameter()],
                    "responses": note_scoped_responses("Array of { id, title, score, direction, query_passages }")
                }
            },
            "/api/duplicates": {
                "get": {
                    "summary": "Likely duplicate note pairs, best first",
                    "description": "The duplicate review queue: pairs the user dismissed (while neither note changed) and pairs that already link each other are left out.",
                    "parameters": [count_parameter()],
                    "responses": list_responses("Array of { a_id, a_title, b_id, b_title, kind, direction, score, similarity }")
                }
            },
            "/api/outline": {
                "get": {
                    "summary": "Book outline: chapter headings and note titles in reading order",
                    "responses": list_responses("Array of { kind: heading, level, text } | { kind: note, id, title }")
                }
            },
            "/mcp": {
                "post": {
                    "summary": "MCP JSON-RPC 2.0 endpoint",
                    "description": "Tools: search, get_note, recent_notes, core_notes, notes_by_category, related_notes, note_overlaps, duplicate_pairs, book_outline, unsorted_notes",
                    "responses": {
                        "200": { "description": "JSON-RPC response" },
                        "401": { "description": "Unauthorized" }
                    }
                }
            }
        }
    })
}

fn count_parameter() -> Value {
    json!({ "name": "n", "in": "query", "schema": { "type": "integer", "default": 10 } })
}

fn id_parameter() -> Value {
    json!({ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } })
}

fn list_responses(description: &str) -> Value {
    json!({
        "200": { "description": description },
        "401": { "description": "Unauthorized" },
        "409": { "description": "No book open" }
    })
}

/// A missing note and a gated one both answer 404, so the API never confirms a private note.
fn note_scoped_responses(description: &str) -> Value {
    json!({
        "200": { "description": description },
        "401": { "description": "Unauthorized" },
        "404": { "description": "Note not found (or not served)" },
        "409": { "description": "No book open" }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::mcp_catalogue::TOOL_NAMES;

    #[test]
    fn docs_name_every_mcp_tool() {
        let index_mcp = index_document()["endpoints"]["POST /mcp"].to_string();
        let openapi_mcp = openapi_document()["paths"]["/mcp"]["post"]["description"].to_string();
        for tool in TOOL_NAMES {
            assert!(index_mcp.contains(tool), "index omits {tool}");
            assert!(openapi_mcp.contains(tool), "openapi omits {tool}");
        }
    }
}
