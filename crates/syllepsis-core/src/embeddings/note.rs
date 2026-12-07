//! Turning a [`Note`] (and a set of notes) into the vectors search and diagnostics consume.
//!
//! A note loaded from its synced sidecar carries up to three vectors: the **summary** vector
//! (title + summary), the **full-note** vector (title + body, head and tail of a long body) and,
//! for a Picture or Drawing, the **image** vector. Each has its own source hash, so after an edit
//! one may still describe the current content while another does not. Only fresh vectors are kept:
//! - *parts* are the fresh vectors, so a query matches the note's closest current content (a
//!   text query finds a picture through its image part: both live in one embedding space).
//! - the *centroid* is the note's one representative point, used for note-to-note similarity
//!   (the related carousel, duplicate/blind-spot diagnostics, the graph, placement) and for
//!   averaging into a category vector. Its text side is the fresh full-note vector, else the
//!   fresh summary vector, so a body-only edit keeps the note findable through its summary until
//!   it is re-embedded. A fresh image vector is averaged in with equal weight (user decision:
//!   a picture's caption and its pixels describe the note equally); an image-only note's
//!   centroid is its image vector.
//!
//! A v2 sidecar also stores per-paragraph *passage* vectors ([`PassageVectors`], int8). They are
//! kept only while the stored passage set was cut from the note's current body, and are not
//! parts: they serve passage-level overlap detection, not query ranking.
//!
//! [`NoteEmbeddingStatus`] says which of these held, so callers tell "no text to embed" apart
//! from "awaiting (re-)embedding" instead of reading a zero vector as an empty note.
//! [`embed_note`] is the in-memory path (tests, provider-built engines): header plus body chunks,
//! averaged into the centroid. It stays text-only: it has no book to resolve a note's image in,
//! and the engines built this way index text.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::config::EmbeddingConfig;
use crate::embeddings::chunk::chunk_text;
use crate::embeddings::freshness::TextEmbeddingPolicy;
use crate::embeddings::image_source::NoteImageExpectation;
use crate::embeddings::passage_vectors::PassageVectors;
use crate::embeddings::provider::EmbeddingProvider;
use crate::embeddings::sidecar::NoteEmbeddingSidecar;
use crate::embeddings::vector::Embedding;
use crate::id::NoteId;
use crate::model::{Category, Note};

/// Which vector a note's centroid was taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CentroidSource {
    FullNote,
    /// The full-note vector is stale (body edited since embedding); the summary still matches.
    Summary,
    /// In-memory embedding: the mean of header and body-chunk vectors.
    PartsMean,
    /// No fresh text vector; the image vector alone.
    Image,
    /// The normalized mean of the text-side vector (full note, else summary) and the image vector.
    TextAndImage,
}

/// Why a note with text has no usable vector yet. The embedding worker clears all three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum AwaitingEmbeddingReason {
    /// No sidecar on disk.
    Missing,
    /// A sidecar exists but is unreadable or from another model/input policy.
    Incompatible,
    /// Every stored vector describes text the note no longer has.
    Stale,
}

/// What a note's [`NoteVectors`] can be used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteEmbeddingStatus {
    /// A fresh centroid exists. `passages_fresh`: a stored passage set exists and was segmented
    /// from the current body (it may be empty for a note of one paragraph).
    Embedded {
        centroid_source: CentroidSource,
        passages_fresh: bool,
    },
    Awaiting(AwaitingEmbeddingReason),
    /// Title, summary and body are all blank: there is nothing to embed.
    NoText,
}

/// Whether the note has any text an embedding could describe. Mirrors the sidecar rule
/// (`full_note_is_fresh` expects no vector exactly when this is false).
pub fn note_has_embeddable_text(note: &Note) -> bool {
    !note.title.trim().is_empty() || !note.summary.trim().is_empty() || !note.body.trim().is_empty()
}

/// Whether the note has text or an image an embedding could describe (an image not yet synced
/// counts: it will be embedded once it arrives).
pub fn note_has_embeddable_content(note: &Note, image: &NoteImageExpectation) -> bool {
    note_has_embeddable_text(note) || !matches!(image, NoteImageExpectation::NotApplicable)
}

/// The multi-resolution embedding of one note.
#[derive(Debug, Clone)]
pub struct NoteVectors {
    pub note_id: NoteId,
    /// One representative unit vector; zero unless `status` is `Embedded`.
    pub centroid: Embedding,
    /// The fresh vectors, for matching a query against the closest current text.
    pub parts: Vec<Embedding>,
    /// Fresh summary vector, if any.
    pub summary: Option<Embedding>,
    /// Fresh full-note vector, if any.
    pub full_note: Option<Embedding>,
    /// Fresh image vector of a Picture/Drawing note, if any (not for unembeddable images).
    pub image: Option<Embedding>,
    /// Passage vectors, `Some` exactly when `status` has `passages_fresh`. Shared, so cloning
    /// the note's vectors never copies the int8 arena.
    pub passages: Option<Arc<PassageVectors>>,
    pub status: NoteEmbeddingStatus,
}

impl NoteVectors {
    /// The strongest match between `query` and any part of this note (0 if it has none).
    pub fn best_similarity(&self, query: &Embedding) -> f32 {
        self.parts
            .iter()
            .map(|p| p.cosine_similarity(query))
            .fold(0.0_f32, f32::max)
    }

    /// A fresh centroid exists, so the note may rank, relate, and place by meaning.
    pub fn has_semantic_signal(&self) -> bool {
        matches!(self.status, NoteEmbeddingStatus::Embedded { .. })
    }

    /// No usable vector: `status` must be `Awaiting` or `NoText`.
    pub fn without_signal(note: &Note, dimensions: usize, status: NoteEmbeddingStatus) -> Self {
        debug_assert!(!matches!(status, NoteEmbeddingStatus::Embedded { .. }));
        NoteVectors {
            note_id: note.id.clone(),
            centroid: Embedding::zeros(dimensions),
            parts: Vec::new(),
            summary: None,
            full_note: None,
            image: None,
            passages: None,
            status,
        }
    }

    /// Vectors from a sidecar already checked compatible with the configured model. Freshness is
    /// judged per vector against the note's current content, the book's `text_policy`, and the
    /// image the note is expected to carry.
    pub fn from_sidecar(
        note: &Note,
        sidecar: &NoteEmbeddingSidecar,
        text_policy: &TextEmbeddingPolicy,
        image_expectation: &NoteImageExpectation,
    ) -> NoteVectors {
        if !note_has_embeddable_content(note, image_expectation) {
            return Self::without_signal(
                note,
                sidecar.model.dimensions,
                NoteEmbeddingStatus::NoText,
            );
        }
        let full_note_is_fresh = sidecar.full_note_is_fresh(note, text_policy);
        let summary = sidecar
            .summary
            .as_ref()
            .filter(|_| sidecar.summary_is_fresh(note))
            .map(|stored| stored.vector.clone());
        let full_note = sidecar
            .full_note
            .as_ref()
            .filter(|_| full_note_is_fresh)
            .map(|stored| stored.vector.clone());
        let image = sidecar
            .image
            .as_ref()
            .filter(|_| sidecar.image_is_fresh(image_expectation))
            .and_then(|stored| stored.embedding().cloned());
        // A stale text side with a fresh image keeps the image as the centroid, as a stale full
        // note falls back to the summary: the note stays findable by what is still current until
        // the worker re-embeds its text.
        let text_side = match (&full_note, &summary) {
            (Some(full), _) => Some((full, CentroidSource::FullNote)),
            (None, Some(summary)) => Some((summary, CentroidSource::Summary)),
            (None, None) => None,
        };
        let (centroid, centroid_source) = match (text_side, &image) {
            (Some((text, source)), None) => (text.clone(), source),
            (None, Some(image)) => (image.clone(), CentroidSource::Image),
            (Some((text, _)), Some(image)) => match Embedding::average([text, image]) {
                Some(mean) => (mean, CentroidSource::TextAndImage),
                // Both are validated against the fingerprint's width, so this means a corrupt
                // sidecar: treat it like one, as `embed_note` treats mismatched parts.
                None => {
                    return Self::without_signal(
                        note,
                        sidecar.model.dimensions,
                        NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Incompatible),
                    )
                }
            },
            (None, None) => {
                // An untitled picture whose image was judged unembeddable has nothing left to
                // embed: re-running the worker would store the same verdict.
                let image_verdict_is_final = sidecar
                    .image
                    .as_ref()
                    .is_some_and(|stored| stored.embedding().is_none())
                    && sidecar.image_is_fresh(image_expectation);
                let status = if !note_has_embeddable_text(note) && image_verdict_is_final {
                    NoteEmbeddingStatus::NoText
                } else {
                    NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Stale)
                };
                return Self::without_signal(note, sidecar.model.dimensions, status);
            }
        };
        let parts = [summary.clone(), full_note.clone(), image.clone()]
            .into_iter()
            .flatten()
            .collect();
        let passages = sidecar
            .passage_set
            .as_ref()
            .filter(|_| sidecar.passage_set_is_fresh(note, &text_policy.passages))
            .map(|set| {
                let mut arena =
                    PassageVectors::with_capacity(sidecar.model.dimensions, set.passages.len());
                for stored in &set.passages {
                    arena.push(stored.byte_start, stored.byte_end, stored.vector.view());
                }
                Arc::new(arena)
            });
        NoteVectors {
            note_id: note.id.clone(),
            centroid,
            parts,
            summary,
            full_note,
            image,
            status: NoteEmbeddingStatus::Embedded {
                centroid_source,
                passages_fresh: passages.is_some(),
            },
            passages,
        }
    }
}

/// Embed one note into its [`NoteVectors`]. The header (title + summary) is always the first
/// part so even a body-less quick-capture has a vector.
pub fn embed_note(
    provider: &dyn EmbeddingProvider,
    note: &Note,
    cfg: &EmbeddingConfig,
) -> NoteVectors {
    let mut parts = Vec::new();

    let header = format!("{} {}", note.title, note.summary);
    if !header.trim().is_empty() {
        parts.push(provider.embed(&header));
    }
    for chunk in chunk_text(&note.body, cfg) {
        parts.push(provider.embed(&chunk.text));
    }

    if parts.is_empty() {
        return NoteVectors::without_signal(
            note,
            provider.dimensions(),
            NoteEmbeddingStatus::NoText,
        );
    }
    // Parts of differing widths cannot be averaged. The note has text, so it must never read as
    // empty: it awaits a consistent embedding instead.
    let Some(centroid) = Embedding::average(parts.iter()) else {
        return NoteVectors::without_signal(
            note,
            provider.dimensions(),
            NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Incompatible),
        );
    };

    NoteVectors {
        note_id: note.id.clone(),
        centroid,
        parts,
        summary: None,
        full_note: None,
        image: None,
        // The in-memory path chunks the body into `parts` instead of storing passages.
        passages: None,
        status: NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::PartsMean,
            passages_fresh: false,
        },
    }
}

/// Embed every note once. The natural building block for the search engine and the category
/// averager, which both need every note's centroid.
pub fn embed_notes(
    provider: &dyn EmbeddingProvider,
    notes: &[Note],
    cfg: &EmbeddingConfig,
) -> Vec<NoteVectors> {
    notes.iter().map(|n| embed_note(provider, n, cfg)).collect()
}

/// The vector for a category: the normalized mean of its member notes' centroids
/// (object-types.md — a category's vector is the average of its notes). Returns `None` if the
/// category has no embeddable members, so callers can skip empty facets rather than store a
/// meaningless zero vector.
pub fn category_vector(
    category: &Category,
    note_vectors: &[(&Note, &NoteVectors)],
) -> Option<Embedding> {
    let members: Vec<&Embedding> = note_vectors
        .iter()
        .filter(|(note, _)| note.categories.iter().any(|c| c == &category.name))
        .map(|(_, vectors)| &vectors.centroid)
        .filter(|e| e.magnitude() > f32::EPSILON)
        .collect();
    Embedding::average(members)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embeddings::hashing::HashingEmbedder;
    use crate::model::ObjectType;

    fn cfg() -> EmbeddingConfig {
        EmbeddingConfig {
            chunk_token_limit: 4,
            chunk_overlap_tokens: 1,
            dimensions: 256,
            ..Default::default()
        }
    }

    fn note(title: &str, body: &str, cats: &[&str]) -> Note {
        let mut n = Note::new(ObjectType::Note, title, "syllepsis_001");
        n.body = body.to_string();
        n.categories = cats.iter().map(|c| c.to_string()).collect();
        n
    }

    #[test]
    fn long_body_produces_multiple_parts() {
        let provider = HashingEmbedder::new(256);
        let n = note("title", "one two three four five six seven eight", &[]);
        let v = embed_note(&provider, &n, &cfg());
        // header + at least two body chunks (8 words, window 4 stride 3).
        assert!(v.parts.len() >= 3, "got {} parts", v.parts.len());
        assert!((v.centroid.magnitude() - 1.0).abs() < 1e-5);
    }

    #[test]
    fn empty_note_has_zero_centroid_and_no_parts() {
        let provider = HashingEmbedder::new(256);
        let mut n = note("", "", &[]);
        n.title.clear();
        let v = embed_note(&provider, &n, &cfg());
        assert!(v.parts.is_empty());
        assert!(v.centroid.magnitude() < 1e-6);
    }

    #[test]
    fn best_similarity_finds_the_right_passage() {
        let provider = HashingEmbedder::new(512);
        let n = note(
            "house",
            "kitchen electrical panel breaker. garden roses soil compost watering.",
            &[],
        );
        let v = embed_note(&provider, &n, &cfg());
        let q = provider.embed("compost watering garden");
        // The closest body chunk should beat the average centroid for a passage query.
        assert!(v.best_similarity(&q) >= v.centroid.cosine_similarity(&q));
    }

    #[test]
    fn category_vector_averages_only_members() {
        let provider = HashingEmbedder::new(512);
        let in_a = note("a1", "kitchen wiring panel", &["electrical"]);
        let in_a2 = note("a2", "breaker outlet circuit", &["electrical"]);
        let outside = note("b", "roses garden soil", &["garden"]);
        let notes = vec![in_a.clone(), in_a2.clone(), outside.clone()];
        let vectors = embed_notes(&provider, &notes, &cfg());
        let pairs: Vec<(&Note, &NoteVectors)> = notes.iter().zip(&vectors).collect();

        let cat = Category::new("electrical");
        let cv = category_vector(&cat, &pairs).expect("members exist");
        // Closer to an electrical note than to the garden note.
        let elec = &vectors[0].centroid;
        let garden = &vectors[2].centroid;
        assert!(cv.cosine_similarity(elec) > cv.cosine_similarity(garden));

        // A category with no members yields None.
        assert!(category_vector(&Category::new("plumbing"), &pairs).is_none());
    }

    /// Emits a vector whose width follows the text length, so a note's parts cannot be averaged.
    struct WidthFollowsTextProvider;

    impl EmbeddingProvider for WidthFollowsTextProvider {
        fn dimensions(&self) -> usize {
            4
        }
        fn embed(&self, text: &str) -> Embedding {
            Embedding::new(vec![1.0; text.len().clamp(1, 8)])
        }
    }

    impl crate::embeddings::ProviderInfo for WidthFollowsTextProvider {
        fn name(&self) -> &str {
            "width-follows-text"
        }
    }

    #[test]
    fn mismatched_part_widths_await_embedding_instead_of_reading_as_empty() {
        let mut note = Note::new(ObjectType::Note, "Hi", "syllepsis_001");
        note.body = "a much longer body paragraph".into();
        let vectors = embed_note(
            &WidthFollowsTextProvider,
            &note,
            &EmbeddingConfig::default(),
        );
        assert_eq!(
            vectors.status,
            NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Incompatible)
        );
    }
}

#[cfg(test)]
#[path = "note_tests_sidecar.rs"]
mod sidecar_tests;
