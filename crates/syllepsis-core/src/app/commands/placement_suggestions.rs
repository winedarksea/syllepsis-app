//! Similarity-ranked placement: for an unsorted note, the nearest already-sorted notes to insert
//! it after, and the category whose averaged vector is closest.
//!
//! Scoring runs on the cached `Active` search corpus ([`SemanticCorpus`]), so a gated note (hidden,
//! excluded from search, PIN-locked, commentary, or gated by a category) is never a candidate, an
//! anchor, or a contributor to a category vector. The cache side (snapshots, unlocked job) is in
//! `app/search_cache_placement.rs`.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::app::search_cache::SearchCorpusCache;
use crate::config::PlacementConfig;
use crate::embeddings::{category_vector, Embedding, NoteVectors};
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::model::{Category, Note, PriorRef};
use crate::search::SemanticCorpus;
use crate::sort::BookPositionIndex;
use crate::storage::Book;

/// Suggestions for one requested note. Empty when the note is not in the corpus (gated, or not
/// found) or has no fresh embedding yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PlacementSuggestions {
    pub note_id: String,
    /// Sorted notes to insert after, best first.
    pub anchors: Vec<PlacementAnchor>,
    pub category: Option<CategorySuggestion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct PlacementAnchor {
    pub note_id: String,
    pub title: String,
    pub summary: String,
    /// First non-blank body line, so an untitled anchor can still be told apart.
    pub body_first_line: String,
    /// Chapter headings down to the anchor's section; empty for a loose sorted note.
    pub chapter_path: Vec<String>,
    /// Raw centroid cosine.
    pub similarity: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct CategorySuggestion {
    pub name: String,
    pub heading: String,
    /// Raw cosine between the note and the category's averaged vector.
    pub similarity: f32,
}

/// Suggestions for each of `note_ids`, in request order. Runs under the caller's lock; the Tauri
/// shell instead prepares the job, scores with the book lock released, and re-checks.
pub fn placement_suggestions(
    cache: &SearchCorpusCache,
    book: &Book,
    note_ids: &[String],
) -> CoreResult<Vec<PlacementSuggestions>> {
    let mut job = cache.prepare_placement_suggestions(book, note_ids)?;
    let suggestions = job.run();
    cache.keep_placement_positions(&job);
    Ok(suggestions)
}

/// Everything the ranking reads, all snapshots so it can run with no lock held.
pub(crate) struct PlacementRankingInputs<'a> {
    pub corpus: &'a SemanticCorpus,
    pub positions: &'a BookPositionIndex,
    /// Note ulid → ulids of the notes whose stored `prior` names it, over every note in the store.
    pub successor_ulids_by_prior_ulid: &'a HashMap<String, Vec<String>>,
    /// Categories that may be suggested (privacy-withheld ones already left out).
    pub suggestible_categories: &'a [Category],
    pub cfg: &'a PlacementConfig,
}

pub(crate) fn rank_placement_suggestions(
    inputs: &PlacementRankingInputs<'_>,
    note_ids: &[String],
) -> Vec<PlacementSuggestions> {
    let category_vectors = suggestible_category_vectors(inputs);
    note_ids
        .iter()
        .map(|note_id| suggestions_for_note(inputs, &category_vectors, note_id))
        .collect()
}

fn suggestions_for_note(
    inputs: &PlacementRankingInputs<'_>,
    category_vectors: &[(&Category, Embedding)],
    note_id: &str,
) -> PlacementSuggestions {
    let mut suggestions = PlacementSuggestions {
        note_id: note_id.to_string(),
        anchors: Vec::new(),
        category: None,
    };
    let corpus = inputs.corpus;
    let Some(note_index) = corpus.index_of(note_id) else {
        return suggestions;
    };
    let note_vectors = &corpus.vectors()[note_index];
    if !note_vectors.has_semantic_signal() {
        return suggestions;
    }
    let note = &corpus.notes()[note_index];
    suggestions.anchors = nearest_sorted_anchors(inputs, note, note_vectors);
    suggestions.category = best_category(inputs.cfg, category_vectors, note, note_vectors);
    suggestions
}

fn nearest_sorted_anchors(
    inputs: &PlacementRankingInputs<'_>,
    note: &Note,
    note_vectors: &NoteVectors,
) -> Vec<PlacementAnchor> {
    // Placing a note after one of its own descendants would make the order loop
    // (`insert_note_after` refuses it), so those are never offered.
    let excluded_ulids = note_and_descendant_ulids(note, inputs.successor_ulids_by_prior_ulid);
    let corpus = inputs.corpus;
    let mut scored: Vec<(usize, f32)> = corpus
        .vectors()
        .iter()
        .enumerate()
        .filter(|(_, vectors)| vectors.has_semantic_signal())
        .filter(|(index, _)| {
            let candidate = &corpus.notes()[*index];
            // A position means the note is sorted and shown in the book view.
            !excluded_ulids.contains(candidate.id.ulid())
                && inputs.positions.position_of(candidate.id.ulid()).is_some()
        })
        .map(|(index, vectors)| (index, vectors.centroid.dot(&note_vectors.centroid)))
        .filter(|(_, similarity)| *similarity >= inputs.cfg.minimum_anchor_similarity)
        .collect();
    scored.sort_by(|left, right| {
        right.1.total_cmp(&left.1).then_with(|| {
            corpus.notes()[left.0]
                .id
                .as_str()
                .cmp(corpus.notes()[right.0].id.as_str())
        })
    });
    scored.truncate(inputs.cfg.anchor_suggestion_limit);
    scored
        .into_iter()
        .map(|(index, similarity)| {
            let anchor = &corpus.notes()[index];
            PlacementAnchor {
                note_id: anchor.id.to_string(),
                title: anchor.title.clone(),
                summary: anchor.summary.clone(),
                body_first_line: first_non_blank_line(&anchor.body).to_string(),
                chapter_path: inputs
                    .positions
                    .position_of(anchor.id.ulid())
                    .map(|position| position.chapter_path.clone())
                    .unwrap_or_default(),
                similarity,
            }
        })
        .collect()
}

/// The note and everything that follows it through stored `prior` edges. Raw (unbridged) edges
/// are a superset of the book view's bridged descendants (bridging only skips removed notes), and
/// exactly the edges `insert_note_after`'s cycle check walks.
pub(crate) fn note_and_descendant_ulids(
    note: &Note,
    successor_ulids_by_prior_ulid: &HashMap<String, Vec<String>>,
) -> HashSet<String> {
    let mut reached: HashSet<String> = HashSet::from([note.id.ulid().to_string()]);
    let mut pending: Vec<&str> = vec![note.id.ulid()];
    while let Some(current) = pending.pop() {
        for successor in successor_ulids_by_prior_ulid
            .get(current)
            .into_iter()
            .flatten()
        {
            if reached.insert(successor.clone()) {
                pending.push(successor);
            }
        }
    }
    reached
}

fn suggestible_category_vectors<'a>(
    inputs: &PlacementRankingInputs<'a>,
) -> Vec<(&'a Category, Embedding)> {
    let corpus = inputs.corpus;
    let embedded_notes: Vec<(&Note, &NoteVectors)> = corpus
        .notes()
        .iter()
        .zip(corpus.vectors())
        .filter(|(_, vectors)| vectors.has_semantic_signal())
        .collect();
    inputs
        .suggestible_categories
        .iter()
        .filter_map(|category| {
            category_vector(category, &embedded_notes).map(|vector| (category, vector))
        })
        .collect()
}

/// The closest category the note does not already carry.
fn best_category(
    cfg: &PlacementConfig,
    category_vectors: &[(&Category, Embedding)],
    note: &Note,
    note_vectors: &NoteVectors,
) -> Option<CategorySuggestion> {
    category_vectors
        .iter()
        .filter(|(category, _)| !note.categories.iter().any(|name| name == &category.name))
        .map(|(category, vector)| (*category, vector.dot(&note_vectors.centroid)))
        .filter(|(_, similarity)| *similarity >= cfg.minimum_category_similarity)
        .max_by(|left, right| {
            left.1
                .total_cmp(&right.1)
                .then_with(|| right.0.name.cmp(&left.0.name))
        })
        .map(|(category, similarity)| CategorySuggestion {
            name: category.name.clone(),
            heading: category.heading_text().to_string(),
            similarity,
        })
}

fn first_non_blank_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
}

/// The ulid of the note a stored `prior` follows, when it follows a note.
pub(crate) fn prior_note_ulid(note: &Note) -> Option<&str> {
    match &note.prior.as_ref()?.target {
        PriorRef::Note(id) => Some(NoteId::ulid(id)),
        PriorRef::Category(_) => None,
    }
}
