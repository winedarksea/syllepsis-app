//! The one search-hit shape the REST `GET /api/search`, the MCP `search` tool and the Settings
//! sample result all return, so a client sees the same fields whichever surface it uses.

use serde::Serialize;

use syllepsis_core::{
    id::NoteId,
    model::SourceOrigin,
    search::{SearchHit, SearchHitPassage, SearchResults},
    storage::{Book, NoteStore},
};

/// Where an imported note's text came from (its `metadata.origin.source`), so an API client can
/// cite it. Only served notes' sources are read: every hit already passed the API gate.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ApiSearchHitSource {
    pub source_id: String,
    pub title: String,
    /// `pdf`, `web`, ... (free-form); `None` when the importer did not say.
    pub kind: Option<String>,
    pub original_filename: Option<String>,
    pub page_start: Option<u32>,
    pub page_end: Option<u32>,
}

impl ApiSearchHitSource {
    fn from_origin(source: &SourceOrigin) -> Self {
        ApiSearchHitSource {
            source_id: source.source_id.clone(),
            title: source.title.clone(),
            kind: (!source.kind.is_empty()).then(|| source.kind.clone()),
            original_filename: source.original_filename.clone(),
            page_start: source.page_start,
            page_end: source.page_end,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ApiSearchHit {
    pub id: String,
    pub title: String,
    pub summary: String,
    /// First body line as plain text, for labelling untitled notes.
    pub first_line: String,
    pub relevance: f32,
    pub score: f32,
    pub object_type: String,
    pub categories: Vec<String>,
    pub updated: String,
    /// Where in the note the query matched, best first: rendered text plus a body byte range
    /// (see `SearchHitPassage`), the same shape the app's own search returns.
    pub passages: Vec<SearchHitPassage>,
    /// Set for notes imported from an external document.
    pub source: Option<ApiSearchHitSource>,
}

impl ApiSearchHit {
    fn from_hit(hit: &SearchHit, source: Option<ApiSearchHitSource>) -> Self {
        ApiSearchHit {
            id: hit.note_id.clone(),
            title: hit.title.clone(),
            summary: hit.summary.clone(),
            first_line: hit.first_line.clone(),
            relevance: hit.relevance,
            score: hit.score,
            object_type: serde_json::to_value(hit.object_type)
                .ok()
                .and_then(|v| v.as_str().map(String::from))
                .unwrap_or_default(),
            categories: hit.categories.clone(),
            updated: hit.updated.to_rfc3339(),
            passages: hit.passages.clone(),
            source,
        }
    }
}

/// Most hits one API search returns, whatever `n` asks for. Each hit costs one note read (its
/// source) while the book mutex is held, so an uncapped `n` would let one localhost request hold
/// the lock for a read of every matching note.
pub(crate) const MAX_API_SEARCH_HIT_COUNT: usize = 100;

/// The note's source as recorded in its front matter. A note that cannot be read now (deleted
/// since the search, unparseable) gets no source rather than failing the whole search: the hit
/// itself is still valid, only its citation is unknown. The failure is logged so it is not silent.
fn source_of_note(book: &Book, note_id: &str) -> Option<ApiSearchHitSource> {
    let note = NoteId::parse(note_id)
        .and_then(|parsed_id| book.store.read_note(&parsed_id))
        .inspect_err(|error| {
            tracing::warn!(
                "search API: no source for hit {note_id}, its note did not read: {error}"
            )
        })
        .ok()?;
    note.metadata
        .origin
        .source
        .as_ref()
        .map(ApiSearchHitSource::from_origin)
}

/// The first `max_hits` (at most [`MAX_API_SEARCH_HIT_COUNT`]) hits of an API search (already
/// gated and category-filtered), with each note's source read from `book`. Call with the same
/// book the search ran on.
pub(crate) fn api_search_hits(
    book: &Book,
    results: &SearchResults,
    max_hits: usize,
) -> Vec<ApiSearchHit> {
    results
        .hits
        .iter()
        .take(max_hits.min(MAX_API_SEARCH_HIT_COUNT))
        .map(|hit| ApiSearchHit::from_hit(hit, source_of_note(book, &hit.note_id)))
        .collect()
}
