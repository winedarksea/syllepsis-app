//! Geometry and framing for the Timeline graph mode. Positions are in the normalized 0..1 canvas.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::{require_lower_bound_not_above_upper, sanitize_bound_pair, sanitize_within};
use crate::config::validation::{require_within, ConfigValidationError};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct GraphTimelineLayoutConfig {
    /// Left share of the canvas kept for the undated lane, reserved only when undated notes exist.
    pub undated_lane_reserved_width: f32,
    /// X of the undated lane's column (inside the reserved width).
    pub undated_lane_x: f32,
    /// Empty buckets added before the first and after the last dated note, so edge notes are not
    /// drawn against the canvas border.
    pub axis_padding_buckets_before: usize,
    pub axis_padding_buckets_after: usize,
    /// Axis ticks are thinned to at most about this many so labels never crowd.
    pub maximum_axis_ticks: usize,
    /// The initial camera frames the dates between these percentiles, so a few far outliers do
    /// not shrink the bulk of the timeline into a sliver.
    pub focus_start_percentile: f32,
    pub focus_end_percentile: f32,
    /// Buckets of padding around the framed percentile range.
    pub focus_padding_buckets_before: usize,
    pub focus_padding_buckets_after: usize,
    /// A framed range narrower than this canvas share shows the whole axis instead.
    pub minimum_focus_width: f32,
    /// Automatic granularity: hours below this date span, days below the next, months below the
    /// last, otherwise years.
    pub hour_granularity_below_span_days: u32,
    pub day_granularity_below_span_days: u32,
    pub month_granularity_below_span_days: u32,
    /// Vertical extent of bucket columns and range lanes.
    pub column_top_y: f32,
    pub column_bottom_y: f32,
    /// Row step cap in a bucket column, so a short column stays compact instead of spreading.
    pub maximum_column_row_step: f32,
    /// Range lanes keep at least axis span / this between consecutive ranges (never under an
    /// hour), so touching ranges do not share a lane and read as one bar.
    pub minimum_lane_gap_axis_divisor: i64,
    #[serde(flatten, default, skip_serializing_if = "BTreeMap::is_empty")]
    #[cfg_attr(feature = "ts-bindings", ts(skip))]
    pub extra: BTreeMap<String, serde_yaml::Value>,
}

impl Default for GraphTimelineLayoutConfig {
    fn default() -> Self {
        GraphTimelineLayoutConfig {
            undated_lane_reserved_width: 0.10,
            undated_lane_x: 0.025,
            axis_padding_buckets_before: 2,
            axis_padding_buckets_after: 3,
            maximum_axis_ticks: 24,
            focus_start_percentile: 0.01,
            focus_end_percentile: 0.99,
            focus_padding_buckets_before: 2,
            focus_padding_buckets_after: 3,
            minimum_focus_width: 0.05,
            hour_granularity_below_span_days: 2,
            day_granularity_below_span_days: 90,
            month_granularity_below_span_days: 5 * 365,
            column_top_y: 0.08,
            column_bottom_y: 0.95,
            maximum_column_row_step: 0.045,
            minimum_lane_gap_axis_divisor: 250,
            extra: BTreeMap::new(),
        }
    }
}

impl GraphTimelineLayoutConfig {
    pub const CANVAS_FRACTION_RANGE: RangeInclusive<f32> = 0.0..=1.0;
    /// Bucket steps loop once per bucket, so the bound keeps padding cheap.
    pub const PADDING_BUCKETS_RANGE: RangeInclusive<usize> = 0..=100;
    /// Zero would divide by zero when thinning ticks.
    pub const MAXIMUM_AXIS_TICKS_RANGE: RangeInclusive<usize> = 1..=1_000;
    /// One thousand years keeps day-to-millisecond arithmetic far from overflow.
    pub const GRANULARITY_SPAN_DAYS_RANGE: RangeInclusive<u32> = 1..=365_000;
    /// Zero would divide the axis span by zero.
    pub const LANE_GAP_AXIS_DIVISOR_RANGE: RangeInclusive<i64> = 1..=1_000_000;

    pub fn validate(&self) -> Result<(), ConfigValidationError> {
        for (setting, value) in [
            (
                "graph.timeline_layout.undated_lane_reserved_width",
                self.undated_lane_reserved_width,
            ),
            ("graph.timeline_layout.undated_lane_x", self.undated_lane_x),
            (
                "graph.timeline_layout.focus_end_percentile",
                self.focus_end_percentile,
            ),
            (
                "graph.timeline_layout.minimum_focus_width",
                self.minimum_focus_width,
            ),
            (
                "graph.timeline_layout.column_bottom_y",
                self.column_bottom_y,
            ),
            (
                "graph.timeline_layout.maximum_column_row_step",
                self.maximum_column_row_step,
            ),
        ] {
            require_within(setting, value, &Self::CANVAS_FRACTION_RANGE)?;
        }
        require_lower_bound_not_above_upper(
            "graph.timeline_layout.focus_start_percentile",
            self.focus_start_percentile,
            &Self::CANVAS_FRACTION_RANGE,
            self.focus_end_percentile,
        )?;
        require_lower_bound_not_above_upper(
            "graph.timeline_layout.column_top_y",
            self.column_top_y,
            &Self::CANVAS_FRACTION_RANGE,
            self.column_bottom_y,
        )?;
        for (setting, value) in [
            (
                "graph.timeline_layout.axis_padding_buckets_before",
                self.axis_padding_buckets_before,
            ),
            (
                "graph.timeline_layout.axis_padding_buckets_after",
                self.axis_padding_buckets_after,
            ),
            (
                "graph.timeline_layout.focus_padding_buckets_before",
                self.focus_padding_buckets_before,
            ),
            (
                "graph.timeline_layout.focus_padding_buckets_after",
                self.focus_padding_buckets_after,
            ),
        ] {
            require_within(setting, value, &Self::PADDING_BUCKETS_RANGE)?;
        }
        require_within(
            "graph.timeline_layout.maximum_axis_ticks",
            self.maximum_axis_ticks,
            &Self::MAXIMUM_AXIS_TICKS_RANGE,
        )?;
        require_within(
            "graph.timeline_layout.month_granularity_below_span_days",
            self.month_granularity_below_span_days,
            &Self::GRANULARITY_SPAN_DAYS_RANGE,
        )?;
        require_lower_bound_not_above_upper(
            "graph.timeline_layout.day_granularity_below_span_days",
            self.day_granularity_below_span_days,
            &Self::GRANULARITY_SPAN_DAYS_RANGE,
            self.month_granularity_below_span_days,
        )?;
        require_lower_bound_not_above_upper(
            "graph.timeline_layout.hour_granularity_below_span_days",
            self.hour_granularity_below_span_days,
            &Self::GRANULARITY_SPAN_DAYS_RANGE,
            self.day_granularity_below_span_days,
        )?;
        require_within(
            "graph.timeline_layout.minimum_lane_gap_axis_divisor",
            self.minimum_lane_gap_axis_divisor,
            &Self::LANE_GAP_AXIS_DIVISOR_RANGE,
        )
    }

    /// See `GraphConfig::sanitized`.
    pub(super) fn sanitize(&mut self) {
        let defaults = Self::default();
        for (value, default) in [
            (
                &mut self.undated_lane_reserved_width,
                defaults.undated_lane_reserved_width,
            ),
            (&mut self.undated_lane_x, defaults.undated_lane_x),
            (&mut self.minimum_focus_width, defaults.minimum_focus_width),
            (
                &mut self.maximum_column_row_step,
                defaults.maximum_column_row_step,
            ),
        ] {
            sanitize_within(value, &Self::CANVAS_FRACTION_RANGE, default);
        }
        sanitize_bound_pair(
            &mut self.focus_start_percentile,
            &mut self.focus_end_percentile,
            &Self::CANVAS_FRACTION_RANGE,
            (
                defaults.focus_start_percentile,
                defaults.focus_end_percentile,
            ),
        );
        sanitize_bound_pair(
            &mut self.column_top_y,
            &mut self.column_bottom_y,
            &Self::CANVAS_FRACTION_RANGE,
            (defaults.column_top_y, defaults.column_bottom_y),
        );
        for (value, default) in [
            (
                &mut self.axis_padding_buckets_before,
                defaults.axis_padding_buckets_before,
            ),
            (
                &mut self.axis_padding_buckets_after,
                defaults.axis_padding_buckets_after,
            ),
            (
                &mut self.focus_padding_buckets_before,
                defaults.focus_padding_buckets_before,
            ),
            (
                &mut self.focus_padding_buckets_after,
                defaults.focus_padding_buckets_after,
            ),
        ] {
            sanitize_within(value, &Self::PADDING_BUCKETS_RANGE, default);
        }
        sanitize_within(
            &mut self.maximum_axis_ticks,
            &Self::MAXIMUM_AXIS_TICKS_RANGE,
            defaults.maximum_axis_ticks,
        );
        sanitize_bound_pair(
            &mut self.day_granularity_below_span_days,
            &mut self.month_granularity_below_span_days,
            &Self::GRANULARITY_SPAN_DAYS_RANGE,
            (
                defaults.day_granularity_below_span_days,
                defaults.month_granularity_below_span_days,
            ),
        );
        sanitize_within(
            &mut self.hour_granularity_below_span_days,
            &Self::GRANULARITY_SPAN_DAYS_RANGE,
            defaults.hour_granularity_below_span_days,
        );
        self.hour_granularity_below_span_days = self
            .hour_granularity_below_span_days
            .min(self.day_granularity_below_span_days);
        sanitize_within(
            &mut self.minimum_lane_gap_axis_divisor,
            &Self::LANE_GAP_AXIS_DIVISOR_RANGE,
            defaults.minimum_lane_gap_axis_divisor,
        );
    }
}
