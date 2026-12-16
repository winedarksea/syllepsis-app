//! Building the graph corpus and the fingerprint that keys its cache (tauri `analyze_graph`).

use sha2::{Digest, Sha256};

use super::coverage::GraphEmbeddingCoverage;
use super::edges::link_edges;
use super::SemanticGraphCorpus;
use crate::config::GraphConfig;
use crate::embeddings::{configured_model_fingerprint, load_embedding_corpus, Embedding};
use crate::error::CoreResult;
use crate::model::{Category, Note, NoteVisibility};
use crate::search::CategoryPrivacyFlags;
use crate::storage::{Book, NoteStore};

/// Model id of the lexical hashing embedder (`embeddings/hashing.rs`). Its vectors carry no
/// meaning, so results built on them are reported as non-semantic.
pub(super) const LEXICAL_HASHING_PROVIDER_ID: &str = "hashing-bow";

impl SemanticGraphCorpus {
    pub fn build(book: &Book) -> CoreResult<Self> {
        let category_privacy = CategoryPrivacyFlags::for_book(book)?;
        let notes = graph_corpus_notes(book, &category_privacy)?;
        let provider_id = configured_model_fingerprint(&book.config.embedding)?.model_id;
        let fingerprint = corpus_fingerprint(book, &notes, &embedding_source_cache_key(book))?;
        let loaded = load_embedding_corpus(book, &notes)?;
        // Without a fresh centroid (as in search) a note has no semantic signal until it is
        // re-embedded, rather than being placed by text it no longer has. A body-only edit keeps
        // its summary centroid.
        let centroids: Vec<Embedding> = loaded
            .vectors
            .into_iter()
            .map(|vectors| {
                if vectors.has_semantic_signal() {
                    vectors.centroid
                } else {
                    Embedding::zeros(vectors.centroid.len())
                }
            })
            .collect();
        let embedding_coverage =
            GraphEmbeddingCoverage::measure(&notes, &centroids, &category_privacy);
        let embedded_note_indices = centroids
            .iter()
            .enumerate()
            .filter_map(|(index, vector)| (vector.magnitude() > f32::EPSILON).then_some(index))
            .collect();
        let category_display_names = book
            .store
            .categories()?
            .into_iter()
            .map(|category| {
                let display = if category.long_name.trim().is_empty() {
                    category.name.clone()
                } else {
                    category.long_name
                };
                (category.name, display)
            })
            .collect();
        Ok(Self {
            fingerprint,
            link_edges: link_edges(&notes),
            notes,
            centroids,
            embedded_note_indices,
            category_display_names,
            provider_id,
            embedding_coverage,
            graph_config: book.config.graph.sanitized(),
        })
    }
}

pub fn current_corpus_fingerprint(book: &Book) -> CoreResult<String> {
    let notes = graph_corpus_notes(book, &CategoryPrivacyFlags::for_book(book)?)?;
    corpus_fingerprint(book, &notes, &embedding_source_cache_key(book))
}

/// The graph's nodes: default-visible notes (category hiding included, so a `hide_tagged_notes`
/// category's titles never reach the graph view), minus PIN-locked ones, sorted by id. Shared by
/// the corpus build and its fingerprint so the cache key covers exactly the corpus.
fn graph_corpus_notes(
    book: &Book,
    category_privacy: &CategoryPrivacyFlags,
) -> CoreResult<Vec<Note>> {
    let mut notes: Vec<Note> = book
        .store
        .read_all_notes()?
        .into_iter()
        .filter(|note| {
            category_privacy.note_matches_visibility(note, NoteVisibility::Active)
                && !note.is_pin_locked()
        })
        .collect();
    notes.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    Ok(notes)
}

pub fn corpus_fingerprint(book: &Book, notes: &[Note], provider_id: &str) -> CoreResult<String> {
    let categories: Vec<Category> = book.store.categories()?;
    let serialized = serde_json::to_vec(&(
        &book.metadata.book_id,
        &book.config.embedding,
        // The whole graph config (coverage threshold and every layout knob) is baked into the
        // built corpus and its cached layouts, so any change must rebuild them.
        graph_config_without_unknown_keys(&book.config.graph),
        provider_id,
        categories,
        notes
            .iter()
            .map(|note| {
                (
                    note.id.to_string(),
                    &note.title,
                    &note.summary,
                    &note.body,
                    &note.categories,
                    &note.prior,
                    &note.metadata,
                )
            })
            .collect::<Vec<_>>(),
    ))?;
    Ok(format!("{:x}", Sha256::digest(serialized)))
}

/// Unknown keys (from a newer build or a hand edit) cannot affect this build's layout, and a YAML
/// value with non-string mapping keys would fail JSON serialization and break the fingerprint.
fn graph_config_without_unknown_keys(graph_config: &GraphConfig) -> GraphConfig {
    let mut known_keys_only = graph_config.clone();
    known_keys_only.extra.clear();
    known_keys_only.semantic_layout.extra.clear();
    known_keys_only.timeline_layout.extra.clear();
    known_keys_only.unembedded_note_placement.extra.clear();
    known_keys_only
}

fn embedding_source_cache_key(book: &Book) -> String {
    let mut hasher = Sha256::new();
    hasher.update(book.config.embedding.model_id.as_bytes());
    let directory = crate::storage::layout::embeddings_dir(&book.root);
    if let Ok(entries) = std::fs::read_dir(directory) {
        let mut paths = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .collect::<Vec<_>>();
        paths.sort();
        for path in paths {
            if let Ok(bytes) = std::fs::read(path) {
                hasher.update((bytes.len() as u64).to_le_bytes());
                hasher.update(bytes);
            }
        }
    }
    format!("{:x}", hasher.finalize())
}
