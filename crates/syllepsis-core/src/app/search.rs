//! Application command surface for retrieval (search, related notes, overlap candidates,
//! embedding diagnostics).
//!
//! Like the rest of [`crate::app`], these are framework-agnostic functions over a [`Book`] that
//! the Tauri shell wraps as commands. The default (`Active`) corpus comes from a
//! [`SearchCorpusCache`] the caller owns (one per app), so related notes and diagnostics reuse one
//! built engine; other visibilities build a fresh engine per call. Search persists the engine's
//! snapshot into `_derived` SQLite/FTS5 storage before querying.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::app::search_cache::SearchCorpusCache;
use crate::embeddings::{
    category_vector, load_embedding_corpus, load_embedding_corpus_on_device, try_select_embedder,
    Embedding, EmbeddingCoverage, EmbeddingDeviceCapability, NoteVectors,
};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::Note;
use crate::model::NoteVisibility;
use crate::search::search_stage_timings::time_stage;
use crate::search::{
    CategoryPrivacyFlags, EmbeddingDiagnostics, OverlapCandidate, RelatedNote, SearchEngine,
    SearchFilter, SearchResults, SearchStageTimings, SqliteSearchIndex,
};
use crate::storage::layout;
use crate::storage::{Book, NoteStore};

/// Build an uncached search engine over the book's *searchable* notes for `visibility` (see
/// [`searchable_notes`]). The `Active` corpus is served by [`SearchCorpusCache`] instead.
fn engine_for(
    book: &Book,
    visibility: NoteVisibility,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<(SearchEngine, EmbeddingCoverage)> {
    let notes = searchable_notes(book, visibility, category_privacy)?;
    let loaded = load_embedding_corpus(book, &notes)?;
    Ok((
        SearchEngine::build_from_vectors(notes, loaded.vectors, &book.config),
        loaded.coverage,
    ))
}

/// The book's searchable notes for a given visibility, sorted by id. For the default `Active`
/// corpus this excludes hidden/archived/pending-deletion notes; every mode excludes PIN-locked and
/// `exclude_from_search` notes, by their own flags or their categories' (see
/// [`CategoryPrivacyFlags::note_is_searchable_in`]).
pub(crate) fn searchable_notes(
    book: &Book,
    visibility: NoteVisibility,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<Vec<Note>> {
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| category_privacy.note_is_searchable_in(note, visibility))
        .collect();
    notes.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    Ok(notes)
}

/// The book's category privacy flags (see [`CategoryPrivacyFlags::for_book`]). Every view,
/// search, index and REST/MCP read path takes its note gate from this.
pub fn category_privacy_flags(book: &Book) -> CoreResult<CategoryPrivacyFlags> {
    CategoryPrivacyFlags::for_book(book)
}

pub(crate) use crate::search::category_privacy::unreadable_category_names_from_last_scan;

/// Full search: exact + FTS + vector fused with RRF, optionally narrowed by `filter`.
pub fn search(
    book: &Book,
    cache: &SearchCorpusCache,
    query: &str,
    filter: &SearchFilter,
) -> CoreResult<SearchResults> {
    let query_embedding = try_select_embedder(book.models_root(), &book.config.embedding)
        .and_then(|provider| provider.try_embed_query(query))
        .ok();
    search_with_query_embedding(book, cache, query, filter, query_embedding.as_ref())
}

pub fn search_with_query_embedding(
    book: &Book,
    cache: &SearchCorpusCache,
    query: &str,
    filter: &SearchFilter,
    query_embedding: Option<&Embedding>,
) -> CoreResult<SearchResults> {
    search_recording_stage_timings(
        book,
        cache,
        query,
        filter,
        query_embedding,
        &mut SearchStageTimings::default(),
    )
}

/// [`search_with_query_embedding`], adding each stage's time to `timings` (also logged).
pub fn search_recording_stage_timings(
    book: &Book,
    cache: &SearchCorpusCache,
    query: &str,
    filter: &SearchFilter,
    query_embedding: Option<&Embedding>,
    timings: &mut SearchStageTimings,
) -> CoreResult<SearchResults> {
    let started = std::time::Instant::now();
    let (mut results, category_privacy) = if filter.visibility == NoteVisibility::Active {
        // The cache reads the category flags on every call (fail-closed privacy) and hands them
        // back, so the facet filter below reuses that read.
        let (cached, category_privacy) = time_stage(&mut timings.corpus_refresh, || {
            cache.engine_and_category_privacy(book)
        })?;
        // Built before the sync so its time is not counted as index time.
        time_stage(&mut timings.lexical_build, || {
            cached.engine().lexical_documents()
        });
        let results = cache.with_search_index(book, |index| {
            // Only notes whose indexed text changed are rewritten, and nothing at all when the
            // index was already synced from this generation.
            time_stage(&mut timings.index_sync, || {
                index.sync_from_cached_engine(cached.engine(), cached.generation())
            })?;
            index.search_timed(cached.engine(), query, filter, query_embedding, timings)
        })?;
        (results, category_privacy)
    } else {
        let category_privacy = time_stage(&mut timings.category_privacy_scan, || {
            category_privacy_flags(book)
        })?;
        let (engine, _) = time_stage(&mut timings.corpus_refresh, || {
            engine_for(book, filter.visibility, &category_privacy)
        })?;
        time_stage(&mut timings.lexical_build, || engine.lexical_documents());
        let results = cache.with_search_index(book, |index| {
            time_stage(&mut timings.index_sync, || index.sync_from_engine(&engine))?;
            index.search_timed(&engine, query, filter, query_embedding, timings)
        })?;
        (results, category_privacy)
    };
    // A hidden category is left out of the facet list (decision 8); its notes still match.
    results
        .facets
        .retain(|facet| !category_privacy.hides_category(&facet.category));
    timings.log(filter.visibility);
    // The query is user text (often lifted from a note), so only its size is logged.
    tracing::info!(
        query_chars = query.chars().count(),
        hits = results.hits.len(),
        elapsed_ms = started.elapsed().as_millis(),
        "search: query complete"
    );
    Ok(results)
}

/// Get the `Active` search ready before the first query (Search just opened): refresh the cached
/// corpus, build its document text and sync the index, so the query pays only for ranking. Runs
/// the same privacy-gated refresh as a search.
pub fn prepare_search(book: &Book, cache: &SearchCorpusCache) -> CoreResult<()> {
    let (cached, _) = cache.engine_and_category_privacy(book)?;
    cached.engine().lexical_documents();
    cache.with_search_index(book, |index| {
        index.sync_from_cached_engine(cached.engine(), cached.generation())
    })?;
    Ok(())
}

/// Notes related to `id` for the related carousel (vector neighbors, category-upweighted).
pub fn related_notes(
    book: &Book,
    cache: &SearchCorpusCache,
    id: &str,
) -> CoreResult<Vec<RelatedNote>> {
    Ok(cache.engine(book)?.engine().related(id))
}

/// Embedding health report: near-duplicates, blind spots, notes with no text, and notes awaiting
/// embedding. The corpus is the searchable notes, so a note that may not have search artifacts
/// (locked, excluded, or withheld by a category) is never listed as awaiting.
pub fn embedding_diagnostics(
    book: &Book,
    cache: &SearchCorpusCache,
) -> CoreResult<EmbeddingDiagnostics> {
    cache.embedding_diagnostics(book)
}

/// Notes that repeat (part of) note `id` or that it repeats, with the matched passages and both
/// notes' book positions. Only notes of the cached `Active` corpus take part, so a gated note is
/// never a candidate and a gated `id` gets an empty list.
pub fn overlap_candidates(
    book: &Book,
    cache: &SearchCorpusCache,
    id: &str,
) -> CoreResult<Vec<OverlapCandidate>> {
    cache.overlap_candidates(book, id)
}

pub fn embedding_coverage(book: &Book) -> CoreResult<EmbeddingCoverage> {
    embedding_coverage_on_device(book, &EmbeddingDeviceCapability::default())
}

/// [`embedding_coverage`] split by what this device can complete (see
/// [`EmbeddingCoverage::awaiting_other_device_notes`]).
pub fn embedding_coverage_on_device(
    book: &Book,
    capability: &EmbeddingDeviceCapability,
) -> CoreResult<EmbeddingCoverage> {
    // Coverage only needs the loaded vector corpus, not a built engine.
    let notes = searchable_notes(book, NoteVisibility::Active, &category_privacy_flags(book)?)?;
    Ok(load_embedding_corpus_on_device(book, &notes, capability)?.coverage)
}

/// Embedding coverage for a single category.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CategoryEmbeddingStats {
    pub total_notes: usize,
    pub embedded_notes: usize,
    pub has_vector: bool,
}

/// Counts only notes the default views show, so a note hidden by its category (not just by its
/// own flags) is left out, matching `book_view`.
pub fn category_embedding_stats(book: &Book, name: &str) -> CoreResult<CategoryEmbeddingStats> {
    let category_privacy = category_privacy_flags(book)?;
    let notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|n| {
            n.object_type != crate::model::ObjectType::Commentary
                && category_privacy.note_matches_visibility(n, NoteVisibility::Active)
                && n.categories.iter().any(|c| c == name)
        })
        .collect();

    let corpus = load_embedding_corpus(book, &notes)?;

    let embedded_notes = corpus
        .vectors
        .iter()
        .filter(|v| v.has_semantic_signal())
        .count();

    let cat = book
        .store
        .categories()?
        .into_iter()
        .find(|c| c.name == name);
    let has_vector = if let Some(cat) = cat {
        let pairs: Vec<(&Note, &NoteVectors)> = notes.iter().zip(corpus.vectors.iter()).collect();
        category_vector(&cat, &pairs).is_some()
    } else {
        false
    };

    Ok(CategoryEmbeddingStats {
        total_notes: notes.len(),
        embedded_notes,
        has_vector,
    })
}

/// Remove one note's rows from `_derived/search.sqlite` right away (secure-deleted). Call after a
/// note is PIN-locked, excluded from search, or permanently purged, so its plaintext does not wait
/// for the next search to be rewritten. A missing index file is left uncreated.
pub fn purge_note_from_index(book: &Book, id: &NoteId) -> CoreResult<()> {
    if let Some(mut index) = SqliteSearchIndex::open_existing(&layout::derived_dir(&book.root))? {
        index.delete_note_rows(id.as_str())?;
    }
    Ok(())
}

/// Self-heal derived search artifacts: drop index rows whose note no longer exists or may no
/// longer have search artifacts (locked, excluded, or hidden by a category), and delete those
/// notes' embedding sidecars. Returns how many notes' index rows were dropped. Suited to book open
/// and to bulk changes such as a category exclusion or hide-tagged-notes toggle.
pub fn prune_unsearchable_index_rows(book: &Book) -> CoreResult<usize> {
    let category_privacy = category_privacy_flags(book)?;
    let (indexable_notes, withheld_notes): (Vec<Note>, Vec<Note>) = book
        .store
        .read_all_notes()?
        .into_iter()
        .partition(|note| category_privacy.note_may_have_search_artifacts(note));
    // Sidecars are synced plaintext-derived vectors: a withheld note must not keep one.
    for note in &withheld_notes {
        crate::pinlock::sidecar_hygiene::purge_embedding_sidecar(book, &note.id)?;
    }
    let Some(mut index) = SqliteSearchIndex::open_existing(&layout::derived_dir(&book.root))?
    else {
        return Ok(0);
    };
    let indexable_note_ids: HashSet<String> = indexable_notes
        .into_iter()
        .map(|note| note.id.to_string())
        .collect();
    index.retain_note_rows(|note_id| indexable_note_ids.contains(note_id))
}

/// Drop one note's index rows and embedding sidecar when its categories withhold it (excluded
/// from search or hiding it), e.g. right after a save tagged it into such a category.
pub(crate) fn purge_artifacts_if_withheld_by_category(
    book: &Book,
    note: &Note,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<()> {
    if category_privacy.hides_note(note) || category_privacy.excludes_note_from_search(note) {
        purge_note_from_index(book, &note.id)?;
        crate::pinlock::sidecar_hygiene::purge_embedding_sidecar(book, &note.id)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "search_tests_privacy.rs"]
mod privacy_tests;

#[cfg(test)]
#[path = "search_tests_category_privacy.rs"]
mod category_privacy_tests;

#[cfg(test)]
#[path = "search_tests_stale_vectors.rs"]
mod stale_vector_tests;

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "search_test_fixture.rs"]
pub(crate) mod search_test_fixture;

#[cfg(test)]
#[path = "search_tests_golden.rs"]
mod golden_tests;

#[cfg(test)]
#[path = "search_tests_benchmark.rs"]
mod benchmark_tests;

#[cfg(test)]
#[path = "search_tests_incremental.rs"]
mod incremental_tests;

#[cfg(test)]
#[path = "search_tests_provenance.rs"]
mod provenance_tests;
