//! Timeline mode: notes along a horizontal time axis, with an undated lane at the far left.

use std::collections::BTreeMap;

use super::algorithms::deterministic_kmeans;
use super::edges::prior_edges;
use super::lanes::{place_stack, place_timeline_collision_lanes, TimelineCollisionLaneInputs};
use super::nodes::{cluster_descriptions, graph_analysis_node, GraphAnalysisNodeInputs};
use super::timeline_buckets::{
    bucket_center, floor_to_bucket, format_tick, next_bucket, resolve_granularity,
    step_bucket_back, step_bucket_forward,
};
use super::{
    GraphAnalysisRequest, GraphAnalysisResult, GraphAnalysisSummary, GraphCluster, GraphMode,
    GraphProviderMetadata, GraphTimelineMeta, GraphTimelineNodeDate, GraphTimelineNodeRange,
    GraphTimelineTick, SemanticGraphCorpus, TimelineColorBy, TimelineDateField,
    TimelineGranularity,
};
use crate::model::Note;

/// The normalized canvas's right edge: the time axis always runs to it.
const TIME_AXIS_END_X: f32 = 1.0;

impl SemanticGraphCorpus {
    /// Lay notes along a horizontal time axis. Needs only dates + categories (no embeddings),
    /// so it is dispatched before the embedding pipeline in `analyze`.
    pub(super) fn timeline_analysis(&self, request: &GraphAnalysisRequest) -> GraphAnalysisResult {
        let timeline_layout = &self.graph_config.timeline_layout;
        let note_count = self.notes.len();
        let resolved_dates: Vec<Option<GraphTimelineNodeDate>> = self
            .notes
            .iter()
            .map(|note| resolve_timeline_date(note, request))
            .collect();
        let resolved_ms: Vec<Option<i64>> = resolved_dates
            .iter()
            .map(|resolved| resolved.as_ref().map(|date| date.at_ms))
            .collect();
        let range_end_dates: Vec<Option<GraphTimelineNodeDate>> =
            match request.timeline_range_end_date {
                Some(end_field) => self
                    .notes
                    .iter()
                    .map(|note| resolve_timeline_range_end_date(note, end_field))
                    .collect(),
                None => vec![None; note_count],
            };
        let undated_count = resolved_ms.iter().filter(|ms| ms.is_none()).count();
        let dated: Vec<i64> = resolved_ms
            .iter()
            .enumerate()
            .filter_map(|(index, ms)| {
                let start_ms = (*ms)?;
                Some(
                    std::iter::once(start_ms)
                        .chain(range_end_dates[index].as_ref().map(|end| end.at_ms)),
                )
            })
            .flatten()
            .collect();

        let (labels, clusters) = self.timeline_cluster_labels(request);

        let mut xs = vec![0.0_f32; note_count];
        let mut ys = vec![0.0_f32; note_count];
        let mut range_end_xs = vec![None; note_count];

        // Reserve a left lane for undated notes only when some exist.
        let time_x_start: f32 = if undated_count > 0 {
            timeline_layout.undated_lane_reserved_width
        } else {
            0.0
        };
        let undated_lane_x = timeline_layout.undated_lane_x;

        let timeline_meta = if dated.is_empty() {
            // Degenerate corpus: nothing has a resolvable date. Stack everyone in the lane.
            place_stack(
                &mut xs,
                &mut ys,
                undated_lane_x,
                (0..note_count).collect(),
                timeline_layout,
            );
            GraphTimelineMeta {
                start_ms: 0,
                end_ms: 0,
                focus_start_x: 0.0,
                focus_end_x: 1.0,
                granularity: TimelineGranularity::Day,
                ticks: Vec::new(),
                undated_count,
                bucket_count: 1,
            }
        } else {
            let min_ms = *dated.iter().min().unwrap();
            let max_ms = *dated.iter().max().unwrap();
            let granularity = resolve_granularity(
                request.timeline_granularity,
                min_ms,
                max_ms,
                timeline_layout,
            );
            let first_dated_bucket = floor_to_bucket(min_ms, granularity);
            let max_bucket = floor_to_bucket(max_ms, granularity);
            let start_ms = step_bucket_back(
                first_dated_bucket,
                granularity,
                timeline_layout.axis_padding_buckets_before,
            );
            let end_ms = step_bucket_forward(
                max_bucket,
                granularity,
                timeline_layout.axis_padding_buckets_after,
            );
            let span = (end_ms - start_ms).max(1) as f32;
            let map_x = |ms: i64| -> f32 {
                (time_x_start + (ms - start_ms) as f32 / span * (TIME_AXIS_END_X - time_x_start))
                    .clamp(0.0, 1.0)
            };

            for (index, end_date) in range_end_dates.iter().enumerate() {
                if resolved_ms[index].is_some() {
                    range_end_xs[index] = end_date.as_ref().map(|end| map_x(end.at_ms));
                }
            }

            if request.timeline_range_end_date.is_some() {
                place_timeline_collision_lanes(TimelineCollisionLaneInputs {
                    xs: &mut xs,
                    ys: &mut ys,
                    resolved_ms: &resolved_ms,
                    range_end_dates: &range_end_dates,
                    notes: &self.notes,
                    axis_start_ms: start_ms,
                    axis_end_ms: end_ms,
                    map_x,
                    timeline_layout,
                });
            } else {
                // Group dated notes by bucket so same-bucket notes share an x and stack vertically.
                let mut buckets: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
                for (index, ms) in resolved_ms.iter().enumerate() {
                    if let Some(ms) = ms {
                        buckets
                            .entry(floor_to_bucket(*ms, granularity))
                            .or_default()
                            .push(index);
                    }
                }
                for (bucket_start, mut members) in buckets {
                    members.sort_by(|a, b| {
                        resolved_ms[*a].cmp(&resolved_ms[*b]).then_with(|| {
                            self.notes[*a]
                                .id
                                .to_string()
                                .cmp(&self.notes[*b].id.to_string())
                        })
                    });
                    place_stack(
                        &mut xs,
                        &mut ys,
                        map_x(bucket_center(bucket_start, granularity)),
                        members,
                        timeline_layout,
                    );
                }
            }

            // Undated lane stacked at the far left.
            let undated: Vec<usize> = resolved_ms
                .iter()
                .enumerate()
                .filter_map(|(index, ms)| ms.is_none().then_some(index))
                .collect();
            if !undated.is_empty() {
                place_stack(&mut xs, &mut ys, undated_lane_x, undated, timeline_layout);
            }

            // Axis ticks at bucket centers, thinned so labels never crowd.
            let mut boundaries = Vec::new();
            let mut cursor = start_ms;
            let last_axis_bucket = step_bucket_back(end_ms, granularity, 1);
            while cursor <= last_axis_bucket {
                boundaries.push(cursor);
                cursor = next_bucket(cursor, granularity);
            }
            // `_config.yaml` is not validated on book open; a hand-edited zero must not panic.
            let stride = (boundaries.len() / timeline_layout.maximum_axis_ticks.max(1)).max(1);
            let ticks = boundaries
                .iter()
                .enumerate()
                .filter(|(index, _)| index % stride == 0)
                .map(|(_, bucket_start)| GraphTimelineTick {
                    at_ms: *bucket_start,
                    label: format_tick(*bucket_start, granularity),
                    x: map_x(bucket_center(*bucket_start, granularity)),
                })
                .collect();

            // Initial camera frames the configured percentiles, expanded by real bucket steps.
            let mut sorted = dated.clone();
            sorted.sort_unstable();
            let percentile = |q: f32| -> i64 {
                let idx = ((sorted.len() - 1) as f32 * q).round() as usize;
                sorted[idx.min(sorted.len() - 1)]
            };
            let focus_start_bucket = step_bucket_back(
                floor_to_bucket(
                    percentile(timeline_layout.focus_start_percentile),
                    granularity,
                ),
                granularity,
                timeline_layout.focus_padding_buckets_before,
            );
            let focus_end_boundary = step_bucket_forward(
                floor_to_bucket(
                    percentile(timeline_layout.focus_end_percentile),
                    granularity,
                ),
                granularity,
                timeline_layout.focus_padding_buckets_after,
            );
            let mut focus_start_x = map_x(focus_start_bucket);
            let mut focus_end_x = map_x(focus_end_boundary);
            if focus_end_x - focus_start_x < timeline_layout.minimum_focus_width {
                focus_start_x = 0.0;
                focus_end_x = 1.0;
            }
            if undated_count > 0 {
                focus_start_x = 0.0; // keep the undated lane in view
            }

            GraphTimelineMeta {
                start_ms,
                end_ms,
                focus_start_x,
                focus_end_x,
                granularity,
                ticks,
                undated_count,
                bucket_count: boundaries.len() as u32,
            }
        };

        let nodes = self
            .notes
            .iter()
            .enumerate()
            .map(|(index, note)| {
                let timeline_range = match (
                    &resolved_dates[index],
                    &range_end_dates[index],
                    range_end_xs[index],
                ) {
                    (Some(start), Some(end_date), Some(end_x)) => Some(GraphTimelineNodeRange {
                        end_date: end_date.clone(),
                        end_x,
                        end_before_start: end_date.at_ms < start.at_ms,
                    }),
                    _ => None,
                };
                graph_analysis_node(GraphAnalysisNodeInputs {
                    note,
                    x: xs[index],
                    y: ys[index],
                    cluster_id: labels[index],
                    outlier: false,
                    // Reuse the "no signal" flag/styling to mark notes parked in the undated lane.
                    no_semantic_signal: resolved_ms[index].is_none(),
                    timeline_date: resolved_dates[index].clone(),
                    timeline_range,
                })
            })
            .collect();

        GraphAnalysisResult {
            mode: GraphMode::Timeline,
            nodes,
            clusters: clusters.clone(),
            semantic_edges: Vec::new(),
            prior_edges: prior_edges(&self.notes),
            provider: GraphProviderMetadata {
                id: self.provider_id.clone(),
                semantic: self.provider_is_semantic(),
            },
            summary: GraphAnalysisSummary {
                note_count,
                embedded_note_count: self.embedded_note_indices.len(),
                cluster_count: clusters.len(),
                outlier_count: 0,
                no_signal_count: undated_count,
                semantic_edge_candidate_count: 0,
            },
            timeline: Some(timeline_meta),
        }
    }

    /// Cluster- id + descriptions for timeline coloring. `Category` indexes the first category;
    /// `Cluster` reuses k-means over the existing embeddings (falling back to categories when no
    /// embeddings exist).
    fn timeline_cluster_labels(
        &self,
        request: &GraphAnalysisRequest,
    ) -> (Vec<Option<usize>>, Vec<GraphCluster>) {
        let category_labels = || {
            let mut category_ids: BTreeMap<String, usize> = BTreeMap::new();
            let labels: Vec<Option<usize>> = self
                .notes
                .iter()
                .map(|note| {
                    let key = note
                        .categories
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "uncategorized".into());
                    let next = category_ids.len();
                    Some(*category_ids.entry(key).or_insert(next))
                })
                .collect();
            labels
        };

        let labels = match request.timeline_color_by {
            TimelineColorBy::Category => category_labels(),
            TimelineColorBy::Cluster if !self.embedded_note_indices.is_empty() => {
                let embedded_vectors = self.embedded_vectors();
                let k = self
                    .graph_config
                    .semantic_layout
                    .clamp_kmeans_clusters(request.kmeans_k)
                    .min(embedded_vectors.len().max(1));
                let embedded_labels = deterministic_kmeans(&embedded_vectors, k);
                let mut labels = vec![None; self.notes.len()];
                for (embedded_index, note_index) in self.embedded_note_indices.iter().enumerate() {
                    labels[*note_index] = Some(embedded_labels[embedded_index]);
                }
                labels
            }
            TimelineColorBy::Cluster => category_labels(),
        };
        let clusters = cluster_descriptions(
            GraphMode::Timeline,
            &self.notes,
            &labels,
            &self.category_display_names,
        );
        (labels, clusters)
    }
}

/// Resolve a note's timestamp for the chosen date field. `created`/`updated` are always present;
/// `scheduled`/`completed` resolve from the absolute `FlexDate.date` only (relative dates are a
/// follow-up — they need anchor-note lookup — and count as undated for now).
fn resolve_note_ms(note: &Note, field: TimelineDateField) -> Option<i64> {
    let dates = &note.metadata.dates;
    match field {
        TimelineDateField::Created => Some(dates.created.timestamp_millis()),
        TimelineDateField::Updated => Some(dates.updated.timestamp_millis()),
        TimelineDateField::Scheduled => flex_date_ms(dates.scheduled.as_ref()),
        TimelineDateField::Started => flex_date_ms(dates.started.as_ref()),
        TimelineDateField::Due => flex_date_ms(dates.due.as_ref()),
        TimelineDateField::Completed => flex_date_ms(dates.completed.as_ref()),
    }
}

fn resolve_timeline_date(
    note: &Note,
    request: &GraphAnalysisRequest,
) -> Option<GraphTimelineNodeDate> {
    if let Some(at_ms) = resolve_note_ms(note, request.timeline_primary_date) {
        return Some(GraphTimelineNodeDate {
            at_ms,
            source_field: request.timeline_primary_date,
            used_fallback: false,
            date_only: is_date_only_field(request.timeline_primary_date),
        });
    }
    let source_field = request.timeline_fallback_date?;
    let at_ms = resolve_note_ms(note, source_field)?;
    Some(GraphTimelineNodeDate {
        at_ms,
        source_field,
        used_fallback: true,
        date_only: is_date_only_field(source_field),
    })
}

fn resolve_timeline_range_end_date(
    note: &Note,
    source_field: TimelineDateField,
) -> Option<GraphTimelineNodeDate> {
    let at_ms = resolve_note_ms(note, source_field)?;
    Some(GraphTimelineNodeDate {
        at_ms,
        source_field,
        used_fallback: false,
        date_only: is_date_only_field(source_field),
    })
}

fn is_date_only_field(field: TimelineDateField) -> bool {
    matches!(
        field,
        TimelineDateField::Scheduled
            | TimelineDateField::Started
            | TimelineDateField::Due
            | TimelineDateField::Completed
    )
}

fn flex_date_ms(flex: Option<&crate::model::FlexDate>) -> Option<i64> {
    use chrono::TimeZone;
    let date = flex?.date?;
    let naive = date.and_hms_opt(0, 0, 0)?;
    Some(chrono::Utc.from_utc_datetime(&naive).timestamp_millis())
}
