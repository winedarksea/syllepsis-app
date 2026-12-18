//! The shapes search returns. These cross the app boundary directly (like
//! [`crate::sort::RenderItem`]), so they are `Serialize`/`Deserialize` and hold owned,
//! UI-ready strings rather than note handles.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::embeddings::AwaitingEmbeddingReason;
use crate::model::{ClassificationKind, NoteStatus, ObjectType, SourceOrigin};
use crate::search::overlap::PassageRange;
use crate::search::overlap_scan::PairDirection;

/// Per-retriever contribution to a hit's final reciprocal-rank-fusion score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchRankingSignals {
    /// Contribution from exact-match ranking.
    pub exact: f32,
    /// Contribution from BM25/FTS ranking.
    pub bm25: f32,
    /// Contribution from vector ranking.
    pub vector: f32,
    /// Sum of the individual contributions (equal to `SearchHit::score`).
    pub total: f32,
    /// Raw cosine similarity of the best matching chunk to the query embedding (0 when no vector
    /// hit — e.g. empty note or no query embedding). Complements the rank-based `vector` signal.
    pub vector_similarity: f32,
}

/// One result row: enough to render a card and open the note, plus its fused relevance score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchHit {
    pub note_id: String,
    pub title: String,
    pub summary: String,
    /// A short body excerpt around the match (or the start of the note).
    pub snippet: String,
    /// The body's first line with visible text, as plain text (markdown, comments and image alt
    /// text removed, clozes masked as "…"), capped at `SEARCH_HIT_FIRST_LINE_MAX_CHARS`: the
    /// label for an untitled note.
    pub first_line: String,
    pub categories: Vec<String>,
    /// Fused RRF score; only comparable within one result set.
    pub score: f32,
    /// Display relevance in [0, 1] that, unlike `score`, can be compared across searches
    /// ([`relevance_from_ranking_signals`]).
    pub relevance: f32,
    /// Subtle explainability metadata for the ranking UI.
    pub ranking_signals: SearchRankingSignals,
    /// The note's storage type.
    pub object_type: ObjectType,
    /// The note's semantic classification or note subtype.
    pub classification: ClassificationKind,
    /// When the note was last updated — ISO timestamp for the UI date badge.
    pub updated: DateTime<Utc>,
    /// Whether the note is starred.
    pub starred: bool,
    /// Body length in Unicode scalar values (characters), for the length filter feedback badge.
    pub body_len: usize,
    /// Optional user-managed note status.
    pub status: Option<NoteStatus>,
    /// Lifecycle badges for explicit archived/trash search modes.
    pub archived: bool,
    pub marked_for_deletion_at: Option<DateTime<Utc>>,
    /// Where in the note the query matched, best first, at most `search.max_passages_per_hit`.
    /// Empty when the note has no matching paragraph and no fresh passage vectors.
    pub passages: Vec<SearchHitPassage>,
    /// The external source the note was imported from (title, kind, pages), for the row's source
    /// badge; `None` for the user's own notes.
    pub source: Option<SourceOrigin>,
}

/// Why a passage was chosen for a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum PassageMatchKind {
    /// The paragraph contains query words.
    Literal,
    /// No paragraph contains the words; this stored passage is the closest by meaning.
    Meaning,
}

/// One place inside a hit's note worth opening at. The texts are rendered text (what Read mode
/// shows); `passage_range` is the one byte range, into the note's body, so a client can mark the
/// passage exactly and read its markdown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchHitPassage {
    /// Text of the nearest heading at or before the passage; `None` above the first heading.
    pub heading: Option<String>,
    /// That heading's `#<heading-slug>` (the note-link rule, counted over the headings the reader
    /// sees), for a link that lands on the passage's section; `None` with `heading`.
    pub heading_slug: Option<String>,
    /// Display excerpt of the paragraph, windowed around the match, with "…" where cut.
    pub excerpt: String,
    /// A short run of the paragraph's rendered text, copied verbatim (never cut mid-word nor
    /// ellipsized), for Find to locate the passage in the open note. Contains the match for a
    /// literal passage.
    pub quote: String,
    pub match_kind: PassageMatchKind,
    /// Byte range of the passage in the note's body (after frontmatter, as `NoteDto.body`), on
    /// UTF-8 char boundaries: from the passage's first shown character to the end of its last.
    /// Literal: the paragraph (heading, list item, table cell, code block) holding the match.
    /// Meaning: the stored passage, less headings at its start or end. Block markers before the
    /// first character (`## `, `- `) and closing markup after the last (`**`, `](url)`) lie
    /// outside it, so widen to whole lines for the passage's full markdown. `None` when not
    /// expressible (a body past 4 GiB); entries stored by older builds lack it.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub passage_range: Option<PassageRange>,
    /// 32-bit FNV-1a of the UTF-8 bytes `passage_range` covered at search time; set with it. A
    /// client checks it before trusting the range on a body that may have changed since: an edit
    /// before the passage shifts every offset, one inside it changes the text.
    #[serde(default)]
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub passage_fingerprint: Option<u32>,
}

/// 32-bit FNV-1a over `text`'s UTF-8 bytes: [`SearchHitPassage::passage_fingerprint`]. A change
/// detector, not a security hash; simple enough to recompute byte for byte in any client.
pub fn passage_fingerprint(text: &str) -> u32 {
    const FNV_OFFSET_BASIS: u32 = 0x811c_9dc5;
    const FNV_PRIME: u32 = 0x0100_0193;
    text.bytes().fold(FNV_OFFSET_BASIS, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(FNV_PRIME)
    })
}

/// Display relevance in [0, 1] from a hit's ranking signals: the "74%" on a search row and the
/// REST/MCP `relevance`. RRF scores only rank within one result set, so this maps them to a scale
/// a reader can compare across searches: the cosine similarity for meaning, a capped lexical
/// strength for words, and a small boost when several retrievers agree.
pub fn relevance_from_ranking_signals(signals: &SearchRankingSignals) -> f32 {
    /// One retriever ranking the note first contributes 1/(k+1) at the default RRF k = 60.
    const STRONG_RRF_CHANNEL_CONTRIBUTION: f32 = 1.0 / 61.0;
    const STRONG_LEXICAL_SIGNAL: f32 = STRONG_RRF_CHANNEL_CONTRIBUTION * 2.0;
    /// Word matches alone never read as a near-certain match.
    const MAX_LEXICAL_RELEVANCE: f32 = 0.72;
    const TWO_CHANNEL_AGREEMENT_BOOST: f32 = 0.04;
    const THREE_CHANNEL_AGREEMENT_BOOST: f32 = 0.08;

    fn clamp01(v: f32) -> f32 {
        if !v.is_finite() {
            return 0.0;
        }
        v.clamp(0.0, 1.0)
    }

    let semantic_relevance = clamp01(signals.vector_similarity);
    let lexical_signal = clamp01((signals.exact + signals.bm25) / STRONG_LEXICAL_SIGNAL);
    let lexical_relevance = lexical_signal * MAX_LEXICAL_RELEVANCE;
    let channel_count = [signals.exact, signals.bm25, signals.vector]
        .iter()
        .filter(|&&v| v > 0.0)
        .count();
    let agreement_boost = match channel_count {
        3.. => THREE_CHANNEL_AGREEMENT_BOOST,
        2 => TWO_CHANNEL_AGREEMENT_BOOST,
        _ => 0.0,
    };
    let primary = semantic_relevance.max(lexical_relevance);
    clamp01(primary + (1.0 - primary) * agreement_boost)
}

/// How many results fall under a category — the facet sidebar of [`SearchResults`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct FacetCount {
    pub category: String,
    pub count: usize,
}

/// A full search response: ranked hits plus the category facet breakdown of the *unfiltered*
/// matches, so the UI can show "Electrical (12)" even while a filter is active.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub facets: Vec<FacetCount>,
}

/// A neighbor in the related carousel: a note near the focused one in embedding space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct RelatedNote {
    pub note_id: String,
    pub title: String,
    pub summary: String,
    pub categories: Vec<String>,
    /// Ranking score: cosine similarity to the focused note after any category upweight (capped
    /// at 1). Orders the carousel; not a similarity to show.
    pub similarity: f32,
    /// Plain cosine similarity of the two centroids, the value the UI shows as "% similar".
    pub raw_similarity: f32,
    /// Whether this neighbor shares a category with the focused note (drove the upweight).
    pub shares_category: bool,
}

/// Why two notes were paired in the diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum DuplicateKind {
    /// Whole-note centroids at least `search.duplicate_similarity` apart.
    NearDuplicate,
    /// One note's passages or shingles are (largely) inside the other (`search::overlap`).
    Containment,
}

/// Two notes that may be duplicates worth merging, or where one repeats part of the other.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct DuplicatePair {
    pub a_id: String,
    pub a_title: String,
    pub b_id: String,
    pub b_title: String,
    /// Cosine of the two whole-note centroids (0 when either has none).
    pub similarity: f32,
    pub kind: DuplicateKind,
    /// Orders the list: the similarity for a near-duplicate, the containment for a containment.
    pub score: f32,
    /// Which note holds the other; always `mutual` for a near-duplicate.
    pub direction: PairDirection,
}

/// A note so dissimilar from everything else that it may be an orphan idea ("blind spot").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct BlindSpot {
    pub note_id: String,
    pub title: String,
    /// Similarity to its single nearest neighbor — low means weakly connected.
    pub nearest_similarity: f32,
}

/// A note with no title, summary or body text: nothing to embed, so it is left out of vectors
/// and every embedding-based feature until text is added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct EmptyNote {
    pub note_id: String,
    pub title: String,
}

/// A note with text but no usable vector yet: left out of vector search, related notes and these
/// diagnostics until the embedding worker catches up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct AwaitingEmbeddingNote {
    pub note_id: String,
    pub title: String,
    pub reason: AwaitingEmbeddingReason,
}

/// The embedding-health report surfaced in the diagnostics view (llm-ai-features.md: duplication
/// and reverse-similarity / blind-spot detection).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct EmbeddingDiagnostics {
    pub duplicates: Vec<DuplicatePair>,
    pub blind_spots: Vec<BlindSpot>,
    pub empty_notes: Vec<EmptyNote>,
    pub awaiting_embedding: Vec<AwaitingEmbeddingNote>,
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
