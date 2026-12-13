//! Node and cluster descriptions shared by every graph mode.

use std::collections::{BTreeMap, HashMap};

use super::{
    GraphAnalysisNode, GraphCluster, GraphMode, GraphTimelineNodeDate, GraphTimelineNodeRange,
};
use crate::model::Note;
use crate::search::first_line::first_plain_text_line;

/// The per-mode layout results for one note. Every graph mode (semantic, kanban, timeline)
/// produces the same node shape but derives placement differently, so the varying parts travel
/// together as named fields instead of a positional argument wall.
pub(super) struct GraphAnalysisNodeInputs<'a> {
    pub(super) note: &'a Note,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) cluster_id: Option<usize>,
    pub(super) outlier: bool,
    /// True when the note has no usable embedding (or, on the timeline, no resolvable date) and is
    /// therefore parked rather than positioned by signal.
    pub(super) no_semantic_signal: bool,
    pub(super) timeline_date: Option<GraphTimelineNodeDate>,
    pub(super) timeline_range: Option<GraphTimelineNodeRange>,
}

pub(super) fn graph_analysis_node(inputs: GraphAnalysisNodeInputs<'_>) -> GraphAnalysisNode {
    let GraphAnalysisNodeInputs {
        note,
        x,
        y,
        cluster_id,
        outlier,
        no_semantic_signal,
        timeline_date,
        timeline_range,
    } = inputs;
    GraphAnalysisNode {
        id: note.id.to_string(),
        object_type: note.object_type,
        title: if note.title.trim().is_empty() {
            "(untitled)".into()
        } else {
            note.title.clone()
        },
        summary: note.summary.clone(),
        body_first_line: first_plain_text_line(&note.body),
        categories: note.categories.clone(),
        status: note.metadata.status,
        classification: note.metadata.classification.kind,
        priority: note.metadata.classification.priority,
        starred: note.metadata.classification.starred,
        created: note.metadata.dates.created,
        updated: note.metadata.dates.updated,
        started: note
            .metadata
            .dates
            .started
            .as_ref()
            .and_then(|date| date.date),
        completed: note
            .metadata
            .dates
            .completed
            .as_ref()
            .and_then(|date| date.date),
        x,
        y,
        cluster_id,
        outlier,
        no_semantic_signal,
        timeline_date,
        timeline_range,
    }
}

/// One description per label: named after its two most common categories, or "<Kind> <n>" when
/// its members have none.
pub(super) fn cluster_descriptions(
    mode: GraphMode,
    notes: &[Note],
    labels: &[Option<usize>],
    category_display_names: &HashMap<String, String>,
) -> Vec<GraphCluster> {
    let mut members: BTreeMap<usize, Vec<&Note>> = BTreeMap::new();
    for (note, label) in notes.iter().zip(labels) {
        if let Some(label) = label {
            members.entry(*label).or_default().push(note);
        }
    }
    members
        .into_iter()
        .map(|(id, notes)| {
            let mut category_counts: HashMap<&str, usize> = HashMap::new();
            for note in &notes {
                for category in &note.categories {
                    *category_counts.entry(category).or_default() += 1;
                }
            }
            let mut ranked: Vec<(&str, usize)> = category_counts.into_iter().collect();
            ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
            let dominant: Vec<String> = ranked
                .into_iter()
                .take(2)
                .map(|(category, _)| {
                    category_display_names
                        .get(category)
                        .cloned()
                        .unwrap_or_else(|| category.to_string())
                })
                .collect();
            let fallback = match mode {
                GraphMode::Categories | GraphMode::Timeline | GraphMode::Kanban => "Category",
                GraphMode::Pillars => "Pillar",
                GraphMode::Communities => "Community",
                GraphMode::Density => "Dense region",
            };
            GraphCluster {
                id,
                label: if dominant.is_empty() {
                    format!("{fallback} {}", id + 1)
                } else {
                    dominant.join(" · ")
                },
                node_count: notes.len(),
            }
        })
        .collect()
}
