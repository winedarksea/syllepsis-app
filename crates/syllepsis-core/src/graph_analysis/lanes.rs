//! Vertical placement on the timeline: bucket columns and, for date ranges, collision lanes.

use super::timeline_buckets::MS_PER_HOUR;
use super::GraphTimelineNodeDate;
use crate::config::GraphTimelineLayoutConfig;
use crate::model::Note;

/// Stack a set of notes in a single vertical column at `x`, compressing the row step so even a
/// tall column stays within the canvas.
pub(super) fn place_stack(
    xs: &mut [f32],
    ys: &mut [f32],
    x: f32,
    members: Vec<usize>,
    timeline_layout: &GraphTimelineLayoutConfig,
) {
    let column_top_y = timeline_layout.column_top_y;
    let column_bottom_y = timeline_layout.column_bottom_y;
    let step = if members.len() <= 1 {
        0.0
    } else {
        ((column_bottom_y - column_top_y) / (members.len() as f32 - 1.0))
            .min(timeline_layout.maximum_column_row_step)
    };
    for (offset, index) in members.into_iter().enumerate() {
        xs[index] = x;
        ys[index] = column_top_y + offset as f32 * step;
    }
}

pub(super) struct TimelineCollisionLaneInputs<'a, F: Fn(i64) -> f32> {
    pub(super) xs: &'a mut [f32],
    pub(super) ys: &'a mut [f32],
    pub(super) resolved_ms: &'a [Option<i64>],
    pub(super) range_end_dates: &'a [Option<GraphTimelineNodeDate>],
    pub(super) notes: &'a [Note],
    pub(super) axis_start_ms: i64,
    pub(super) axis_end_ms: i64,
    pub(super) map_x: F,
    pub(super) timeline_layout: &'a GraphTimelineLayoutConfig,
}

/// Greedy interval packing: each dated note (a point, or a range when it has an end date) takes
/// the first lane free since its start plus a minimum gap, so overlapping ranges never share a
/// lane. Lanes are spread evenly over the column height.
pub(super) fn place_timeline_collision_lanes<F: Fn(i64) -> f32>(
    inputs: TimelineCollisionLaneInputs<'_, F>,
) {
    let TimelineCollisionLaneInputs {
        xs,
        ys,
        resolved_ms,
        range_end_dates,
        notes,
        axis_start_ms,
        axis_end_ms,
        map_x,
        timeline_layout,
    } = inputs;
    let column_top_y = timeline_layout.column_top_y;
    let column_bottom_y = timeline_layout.column_bottom_y;
    // `_config.yaml` is not validated on book open; a hand-edited zero must not divide by zero.
    let minimum_lane_gap_axis_divisor = timeline_layout.minimum_lane_gap_axis_divisor.max(1);

    let axis_span = (axis_end_ms - axis_start_ms).max(1);
    let minimum_lane_gap_ms = (axis_span / minimum_lane_gap_axis_divisor).max(MS_PER_HOUR);
    let mut intervals: Vec<(usize, i64, i64)> = resolved_ms
        .iter()
        .enumerate()
        .filter_map(|(index, start)| {
            let start = (*start)?;
            let end = range_end_dates[index]
                .as_ref()
                .map(|range| range.at_ms)
                .unwrap_or(start);
            Some((index, start.min(end), start.max(end)))
        })
        .collect();
    intervals.sort_by(|left, right| {
        left.1
            .cmp(&right.1)
            .then_with(|| left.2.cmp(&right.2))
            .then_with(|| {
                notes[left.0]
                    .id
                    .to_string()
                    .cmp(&notes[right.0].id.to_string())
            })
    });

    let mut lane_available_after: Vec<i64> = Vec::new();
    let mut lane_by_index = vec![0_usize; resolved_ms.len()];
    for (index, visual_start, visual_end) in intervals {
        let lane = lane_available_after
            .iter()
            .position(|available_after| *available_after <= visual_start)
            .unwrap_or_else(|| {
                lane_available_after.push(i64::MIN);
                lane_available_after.len() - 1
            });
        lane_available_after[lane] = visual_end + minimum_lane_gap_ms;
        lane_by_index[index] = lane;
        xs[index] = map_x(resolved_ms[index].unwrap());
    }

    let lane_count = lane_available_after.len().max(1);
    let lane_step = if lane_count <= 1 {
        0.0
    } else {
        (column_bottom_y - column_top_y) / (lane_count as f32 - 1.0)
    };
    for (index, start) in resolved_ms.iter().enumerate() {
        if start.is_some() {
            ys[index] = column_top_y + lane_by_index[index] as f32 * lane_step;
        }
    }
}
