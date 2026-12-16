//! Semantic (similarity), prior (book order) and link edges between graph nodes.

use std::collections::{HashMap, HashSet};

use super::{GraphLinkEdge, GraphPriorEdge, GraphSemanticEdge};
use crate::embeddings::Embedding;
use crate::model::Note;
use crate::note_links::linked_note_ulids;

/// Each embedded note's `maximum_edges_per_note` most similar peers (positive cosine only), one
/// edge per pair at its strongest similarity, sorted strongest first with id tie-breaks.
pub(super) fn semantic_edges(
    notes: &[Note],
    centroids: &[Embedding],
    embedded_note_indices: &[usize],
    maximum_edges_per_note: usize,
) -> Vec<GraphSemanticEdge> {
    let mut strongest_by_pair: HashMap<(usize, usize), f32> = HashMap::new();
    for source in embedded_note_indices {
        let mut ranked: Vec<(usize, f32)> = embedded_note_indices
            .iter()
            .copied()
            .filter(|target| target != source)
            .map(|target| {
                (
                    target,
                    centroids[*source].cosine_similarity(&centroids[target]),
                )
            })
            .filter(|(_, similarity)| *similarity > 0.0)
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(maximum_edges_per_note);
        for (target, similarity) in ranked {
            let pair = if *source < target {
                (*source, target)
            } else {
                (target, *source)
            };
            strongest_by_pair
                .entry(pair)
                .and_modify(|existing| *existing = existing.max(similarity))
                .or_insert(similarity);
        }
    }
    let mut edges: Vec<GraphSemanticEdge> = strongest_by_pair
        .into_iter()
        .map(|((source, target), similarity)| GraphSemanticEdge {
            source: notes[source].id.to_string(),
            target: notes[target].id.to_string(),
            similarity,
        })
        .collect();
    edges.sort_by(|left, right| {
        right
            .similarity
            .total_cmp(&left.similarity)
            .then_with(|| left.source.cmp(&right.source))
            .then_with(|| left.target.cmp(&right.target))
    });
    edges
}

/// One edge per note whose prior is another note in the corpus (category priors have no node).
pub(super) fn prior_edges(notes: &[Note]) -> Vec<GraphPriorEdge> {
    let present: HashSet<String> = notes.iter().map(|note| note.id.to_string()).collect();
    notes
        .iter()
        .filter_map(|note| {
            let target = note.prior.as_ref()?.target.note_id()?;
            let target = target.to_string();
            present.contains(&target).then(|| GraphPriorEdge {
                source: note.id.to_string(),
                target,
            })
        })
        .collect()
}

/// One edge per pair of corpus notes where either links to the other. A link to a note outside the
/// corpus (hidden, locked, deleted) has no edge, so the graph never hints that it exists. Parses
/// every body, so the corpus keeps the result.
pub(super) fn link_edges(notes: &[Note]) -> Vec<GraphLinkEdge> {
    let index_by_ulid: HashMap<String, usize> = notes
        .iter()
        .enumerate()
        .map(|(index, note)| (note.id.ulid().to_ascii_lowercase(), index))
        .collect();
    let mut joined_pairs: HashSet<(usize, usize)> = HashSet::new();
    let mut edges = Vec::new();
    for (source, note) in notes.iter().enumerate() {
        for ulid in linked_note_ulids(&note.body) {
            let Some(&target) = index_by_ulid.get(&ulid) else {
                continue;
            };
            if source != target && joined_pairs.insert((source.min(target), source.max(target))) {
                edges.push(GraphLinkEdge {
                    source: note.id.to_string(),
                    target: notes[target].id.to_string(),
                });
            }
        }
    }
    edges
}

trait PriorTargetNoteId {
    fn note_id(&self) -> Option<&crate::id::NoteId>;
}

impl PriorTargetNoteId for crate::model::PriorRef {
    fn note_id(&self) -> Option<&crate::id::NoteId> {
        match self {
            crate::model::PriorRef::Note(note_id) => Some(note_id),
            crate::model::PriorRef::Category(_) => None,
        }
    }
}
