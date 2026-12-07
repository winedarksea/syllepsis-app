//! The MCP tool catalogue (`tools/list`): names, descriptions and input schemas of the
//! read-only tools [`super::mcp`] dispatches.

use serde_json::{json, Value};

pub(crate) const TOOL_NAMES: [&str; 10] = [
    "search",
    "get_note",
    "recent_notes",
    "core_notes",
    "notes_by_category",
    "related_notes",
    "note_overlaps",
    "duplicate_pairs",
    "book_outline",
    "unsorted_notes",
];

fn count_property() -> Value {
    json!({ "type": "integer", "description": "Max results (default 10)" })
}

fn note_id_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string", "description": "Note ID" },
            "n": count_property()
        },
        "required": ["id"]
    })
}

fn count_only_schema() -> Value {
    json!({ "type": "object", "properties": { "n": count_property() } })
}

pub(crate) fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "search",
                "description": "Full hybrid search (exact + BM25 + vector fused with RRF).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "q": { "type": "string", "description": "Search query" },
                        "n": count_property()
                    },
                    "required": ["q"]
                }
            },
            {
                "name": "get_note",
                "description": "Fetch a single note by its ID.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string", "description": "Note ID" }
                    },
                    "required": ["id"]
                }
            },
            {
                "name": "recent_notes",
                "description": "Most recently updated visible notes.",
                "inputSchema": count_only_schema()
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
            },
            {
                "name": "related_notes",
                "description": "Notes semantically related to a note (vector neighbours): id, title, summary, categories, cosine similarity. Empty until notes are embedded.",
                "inputSchema": note_id_schema()
            },
            {
                "name": "note_overlaps",
                "description": "Notes that repeat part of a note or that it repeats: id, title, containment score, direction, and the queried note's matched passages.",
                "inputSchema": note_id_schema()
            },
            {
                "name": "duplicate_pairs",
                "description": "Likely duplicate note pairs (near-duplicates and containment), best first. Pairs the user dismissed or already linked are left out.",
                "inputSchema": count_only_schema()
            },
            {
                "name": "book_outline",
                "description": "The book in reading order: chapter headings and note titles only (entries tagged kind=heading or kind=note).",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "unsorted_notes",
                "description": "Newest notes not yet placed in the book (the unsorted queue).",
                "inputSchema": count_only_schema()
            }
        ]
    })
}
