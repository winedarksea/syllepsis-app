//! When the graph trusts embeddings enough for a semantic layout, and where it puts the notes
//! that have no vector in that layout.
//!
//! The denominator counts only notes that could ever be embedded: they have text and may have
//! search artifacts (category flags included). Search-excluded or category-withheld notes stay on
//! the graph but are never embedded, so counting them made one excluded note force the category
//! fallback forever. The threshold is `graph.minimum_embedded_fraction`, so a few notes awaiting
//! re-embedding after an edit do not flip the whole layout; those notes are placed beside their
//! category peers and flagged `no_semantic_signal`.

use std::collections::HashSet;

use crate::embeddings::{note_has_embeddable_text, Embedding};
use crate::model::Note;
use crate::search::CategoryPrivacyFlags;

/// Distance from the category peers' centre at which an unembedded note is placed, in the
/// normalized layout space. Small enough to read as "belongs here", large enough not to overlap.
const UNEMBEDDED_NOTE_PEER_OFFSET: f32 = 0.035;
/// Successive unembedded notes near one centre spread around it by the golden angle, so they never
/// stack on one point however many there are.
const GOLDEN_ANGLE_RADIANS: f32 = 2.399_963;
/// Lane for unembedded notes with no embedded category peer (left edge, stacked downwards).
const NO_PEER_LANE_X: f32 = 0.06;
const NO_PEER_LANE_FIRST_Y: f32 = 0.14;
const NO_PEER_LANE_STEP_Y: f32 = 0.055;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct GraphEmbeddingCoverage {
    /// Notes with text that may have search artifacts: the ones the worker will embed.
    pub(super) embeddable_note_count: usize,
    /// Of those, the ones with a fresh centroid now.
    pub(super) embedded_note_count: usize,
}

impl GraphEmbeddingCoverage {
    /// `centroids[i]` is zero unless note `i` has a fresh vector.
    pub(super) fn measure(
        notes: &[Note],
        centroids: &[Embedding],
        category_privacy: &CategoryPrivacyFlags,
    ) -> Self {
        let mut coverage = GraphEmbeddingCoverage {
            embeddable_note_count: 0,
            embedded_note_count: 0,
        };
        for (note, centroid) in notes.iter().zip(centroids) {
            if !note_has_embeddable_text(note)
                || !category_privacy.note_may_have_search_artifacts(note)
            {
                continue;
            }
            coverage.embeddable_note_count += 1;
            if centroid.magnitude() > f32::EPSILON {
                coverage.embedded_note_count += 1;
            }
        }
        coverage
    }

    /// Enough embeddable notes are embedded for a semantic layout. A corpus with nothing to embed
    /// passes (there is nothing to wait for).
    pub(super) fn supports_semantic_layout(&self, minimum_embedded_fraction: f32) -> bool {
        if self.embeddable_note_count == 0 {
            return true;
        }
        let embedded_fraction = self.embedded_note_count as f32 / self.embeddable_note_count as f32;
        embedded_fraction >= minimum_embedded_fraction
    }
}

/// Place every note not in `embedded_indices` next to the embedded notes that share one of its
/// categories (their mean position, offset on a golden-angle spiral), or in the left lane when it
/// has no embedded category peer.
pub(super) fn place_unembedded_notes(
    positions: &mut [(f32, f32)],
    notes: &[Note],
    embedded_indices: &[usize],
) {
    let embedded: HashSet<usize> = embedded_indices.iter().copied().collect();
    let mut placed_near_peers = 0usize;
    let mut placed_in_lane = 0usize;
    for note_index in (0..notes.len()).filter(|index| !embedded.contains(index)) {
        let categories = &notes[note_index].categories;
        let peer_positions: Vec<(f32, f32)> = embedded_indices
            .iter()
            .filter(|peer| {
                notes[**peer]
                    .categories
                    .iter()
                    .any(|category| categories.contains(category))
            })
            .map(|peer| positions[*peer])
            .collect();
        if peer_positions.is_empty() {
            positions[note_index] = (
                NO_PEER_LANE_X,
                NO_PEER_LANE_FIRST_Y + placed_in_lane as f32 * NO_PEER_LANE_STEP_Y,
            );
            placed_in_lane += 1;
            continue;
        }
        let peer_count = peer_positions.len() as f32;
        let centre_x = peer_positions.iter().map(|(x, _)| x).sum::<f32>() / peer_count;
        let centre_y = peer_positions.iter().map(|(_, y)| y).sum::<f32>() / peer_count;
        let angle = placed_near_peers as f32 * GOLDEN_ANGLE_RADIANS;
        positions[note_index] = (
            (centre_x + angle.cos() * UNEMBEDDED_NOTE_PEER_OFFSET).clamp(0.0, 1.0),
            (centre_y + angle.sin() * UNEMBEDDED_NOTE_PEER_OFFSET).clamp(0.0, 1.0),
        );
        placed_near_peers += 1;
    }
}
