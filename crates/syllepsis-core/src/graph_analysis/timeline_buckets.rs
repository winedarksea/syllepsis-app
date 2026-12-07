//! Calendar-aware time buckets (UTC) for the timeline axis.

use super::TimelineGranularity;
use crate::config::GraphTimelineLayoutConfig;

pub(super) const MS_PER_HOUR: i64 = 3_600_000;
pub(super) const MS_PER_DAY: i64 = 86_400_000;

/// `Auto` picks the finest granularity whose span cutoff the date range is below.
pub(super) fn resolve_granularity(
    requested: TimelineGranularity,
    min_ms: i64,
    max_ms: i64,
    timeline_layout: &GraphTimelineLayoutConfig,
) -> TimelineGranularity {
    match requested {
        TimelineGranularity::Auto => {
            let span = max_ms - min_ms;
            let span_cutoff_ms = |days: u32| i64::from(days) * MS_PER_DAY;
            if span < span_cutoff_ms(timeline_layout.hour_granularity_below_span_days) {
                TimelineGranularity::Hour
            } else if span < span_cutoff_ms(timeline_layout.day_granularity_below_span_days) {
                TimelineGranularity::Day
            } else if span < span_cutoff_ms(timeline_layout.month_granularity_below_span_days) {
                TimelineGranularity::Month
            } else {
                TimelineGranularity::Year
            }
        }
        concrete => concrete,
    }
}

/// Floor a timestamp to the start of its bucket (UTC).
pub(super) fn floor_to_bucket(ms: i64, granularity: TimelineGranularity) -> i64 {
    use chrono::{Datelike, TimeZone};
    match granularity {
        TimelineGranularity::Hour => ms - ms.rem_euclid(MS_PER_HOUR),
        TimelineGranularity::Day => ms - ms.rem_euclid(MS_PER_DAY),
        TimelineGranularity::Month => {
            let dt = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default();
            chrono::Utc
                .with_ymd_and_hms(dt.year(), dt.month(), 1, 0, 0, 0)
                .unwrap()
                .timestamp_millis()
        }
        TimelineGranularity::Year => {
            let dt = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default();
            chrono::Utc
                .with_ymd_and_hms(dt.year(), 1, 1, 0, 0, 0)
                .unwrap()
                .timestamp_millis()
        }
        TimelineGranularity::Auto => ms,
    }
}

/// The start of the bucket immediately after `bucket_start`.
pub(super) fn next_bucket(bucket_start: i64, granularity: TimelineGranularity) -> i64 {
    use chrono::{Datelike, TimeZone};
    match granularity {
        TimelineGranularity::Hour => bucket_start + MS_PER_HOUR,
        TimelineGranularity::Day => bucket_start + MS_PER_DAY,
        TimelineGranularity::Month => {
            let dt = chrono::DateTime::from_timestamp_millis(bucket_start).unwrap_or_default();
            let (year, month) = if dt.month() == 12 {
                (dt.year() + 1, 1)
            } else {
                (dt.year(), dt.month() + 1)
            };
            chrono::Utc
                .with_ymd_and_hms(year, month, 1, 0, 0, 0)
                .unwrap()
                .timestamp_millis()
        }
        TimelineGranularity::Year => {
            let dt = chrono::DateTime::from_timestamp_millis(bucket_start).unwrap_or_default();
            chrono::Utc
                .with_ymd_and_hms(dt.year() + 1, 1, 1, 0, 0, 0)
                .unwrap()
                .timestamp_millis()
        }
        TimelineGranularity::Auto => bucket_start + MS_PER_DAY,
    }
}

pub(super) fn previous_bucket(bucket_start: i64, granularity: TimelineGranularity) -> i64 {
    use chrono::{Datelike, TimeZone};
    match granularity {
        TimelineGranularity::Hour => bucket_start - MS_PER_HOUR,
        TimelineGranularity::Day => bucket_start - MS_PER_DAY,
        TimelineGranularity::Month => {
            let dt = chrono::DateTime::from_timestamp_millis(bucket_start).unwrap_or_default();
            let (year, month) = if dt.month() == 1 {
                (dt.year() - 1, 12)
            } else {
                (dt.year(), dt.month() - 1)
            };
            chrono::Utc
                .with_ymd_and_hms(year, month, 1, 0, 0, 0)
                .unwrap()
                .timestamp_millis()
        }
        TimelineGranularity::Year => {
            let dt = chrono::DateTime::from_timestamp_millis(bucket_start).unwrap_or_default();
            chrono::Utc
                .with_ymd_and_hms(dt.year() - 1, 1, 1, 0, 0, 0)
                .unwrap()
                .timestamp_millis()
        }
        TimelineGranularity::Auto => bucket_start - MS_PER_DAY,
    }
}

pub(super) fn step_bucket_forward(
    mut bucket_start: i64,
    granularity: TimelineGranularity,
    steps: usize,
) -> i64 {
    for _ in 0..steps {
        bucket_start = next_bucket(bucket_start, granularity);
    }
    bucket_start
}

pub(super) fn step_bucket_back(
    mut bucket_start: i64,
    granularity: TimelineGranularity,
    steps: usize,
) -> i64 {
    for _ in 0..steps {
        bucket_start = previous_bucket(bucket_start, granularity);
    }
    bucket_start
}

/// The midpoint of the bucket starting at `bucket_start`, where its column and tick sit.
pub(super) fn bucket_center(bucket_start: i64, granularity: TimelineGranularity) -> i64 {
    bucket_start + (next_bucket(bucket_start, granularity) - bucket_start) / 2
}

pub(super) fn format_tick(bucket_start: i64, granularity: TimelineGranularity) -> String {
    let Some(dt) = chrono::DateTime::from_timestamp_millis(bucket_start) else {
        return String::new();
    };
    match granularity {
        TimelineGranularity::Hour => dt.format("%-d %b %H:%M").to_string(),
        TimelineGranularity::Day => dt.format("%-d %b").to_string(),
        TimelineGranularity::Month => dt.format("%b %Y").to_string(),
        TimelineGranularity::Year => dt.format("%Y").to_string(),
        TimelineGranularity::Auto => dt.format("%-d %b").to_string(),
    }
}
