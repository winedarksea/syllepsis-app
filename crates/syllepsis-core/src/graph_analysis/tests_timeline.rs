//! Timeline mode: chronological placement, undated lane, range lanes, buckets and focus framing.

use super::tests::test_book;
use super::*;
use crate::model::ObjectType;
use crate::storage::Book;

fn add_note_created(book: &Book, title: &str, created: chrono::DateTime<chrono::Utc>) -> String {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.categories = vec!["log".into()];
    note.metadata.dates.created = created;
    note.metadata.dates.updated = created;
    book.save_note(&note).unwrap();
    note.id.to_string()
}

#[test]
fn timeline_positions_notes_in_chronological_order() {
    use chrono::TimeZone;
    let (_directory, book) = test_book();
    add_note_created(
        &book,
        "Jan",
        chrono::Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap(),
    );
    add_note_created(
        &book,
        "Jun",
        chrono::Utc.with_ymd_and_hms(2024, 6, 1, 0, 0, 0).unwrap(),
    );
    add_note_created(
        &book,
        "Dec",
        chrono::Utc.with_ymd_and_hms(2024, 12, 1, 0, 0, 0).unwrap(),
    );

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Timeline,
            ..Default::default()
        })
        .unwrap();

    assert_eq!(result.nodes.len(), 3);
    assert!(result.semantic_edges.is_empty());
    let meta = result.timeline.expect("timeline meta present");
    assert_eq!(meta.undated_count, 0);
    assert!(!meta.ticks.is_empty());
    assert!(meta.focus_start_x.is_finite() && meta.focus_end_x.is_finite());
    assert!(result
        .nodes
        .iter()
        .all(|node| (0.0..=1.0).contains(&node.x) && node.x.is_finite() && node.y.is_finite()));
    let x_of = |title: &str| result.nodes.iter().find(|n| n.title == title).unwrap().x;
    assert!(x_of("Jan") < x_of("Jun"));
    assert!(x_of("Jun") < x_of("Dec"));
    assert!(result.nodes.iter().all(|node| {
        let date = node.timeline_date.as_ref().unwrap();
        date.source_field == TimelineDateField::Created && !date.used_fallback && !date.date_only
    }));
    let january_date = result
        .nodes
        .iter()
        .find(|node| node.title == "Jan")
        .unwrap()
        .timeline_date
        .as_ref()
        .unwrap();
    assert_eq!(
        january_date.at_ms,
        chrono::Utc
            .with_ymd_and_hms(2024, 1, 1, 0, 0, 0)
            .unwrap()
            .timestamp_millis()
    );
}

#[test]
fn timeline_falls_back_and_parks_undated_notes() {
    use chrono::{NaiveDate, TimeZone};
    let (_directory, book) = test_book();

    let mut done = book.new_note(ObjectType::Note, "Done").unwrap();
    done.metadata.dates.completed = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 5, 10).unwrap()),
        ..Default::default()
    });
    book.save_note(&done).unwrap();

    let mut open = book.new_note(ObjectType::Note, "Open").unwrap();
    open.metadata.dates.created = chrono::Utc.with_ymd_and_hms(2024, 5, 1, 0, 0, 0).unwrap();
    book.save_note(&open).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();

    // With a Created fallback both notes are placed.
    let with_fallback = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Timeline,
            timeline_primary_date: TimelineDateField::Completed,
            timeline_fallback_date: Some(TimelineDateField::Created),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(with_fallback.timeline.unwrap().undated_count, 0);
    let fallback_node = with_fallback
        .nodes
        .iter()
        .find(|node| node.title == "Open")
        .unwrap();
    let fallback_date = fallback_node.timeline_date.as_ref().unwrap();
    assert_eq!(fallback_date.source_field, TimelineDateField::Created);
    assert!(fallback_date.used_fallback);
    assert!(!fallback_date.date_only);
    let completed_node = with_fallback
        .nodes
        .iter()
        .find(|node| node.title == "Done")
        .unwrap();
    let completed_date = completed_node.timeline_date.as_ref().unwrap();
    assert_eq!(completed_date.source_field, TimelineDateField::Completed);
    assert!(!completed_date.used_fallback);
    assert!(completed_date.date_only);

    // Without a fallback the note lacking a completed date is undated.
    let no_fallback = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Timeline,
            timeline_primary_date: TimelineDateField::Completed,
            timeline_fallback_date: None,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(no_fallback.timeline.unwrap().undated_count, 1);
    let open_node = no_fallback
        .nodes
        .iter()
        .find(|n| n.title == "Open")
        .unwrap();
    assert!(open_node.no_semantic_signal);
    assert!(open_node.timeline_date.is_none());
}

#[test]
fn timeline_range_mode_uses_due_dates_and_collision_lanes() {
    use chrono::NaiveDate;
    let (_directory, book) = test_book();

    let mut planned = book.new_note(ObjectType::Note, "Planned").unwrap();
    planned.metadata.dates.scheduled = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 5, 1).unwrap()),
        ..Default::default()
    });
    planned.metadata.dates.due = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 6, 1).unwrap()),
        ..Default::default()
    });
    book.save_note(&planned).unwrap();

    let mut overlap = book.new_note(ObjectType::Note, "Overlap").unwrap();
    overlap.metadata.dates.scheduled = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 5, 15).unwrap()),
        ..Default::default()
    });
    overlap.metadata.dates.due = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 6, 15).unwrap()),
        ..Default::default()
    });
    book.save_note(&overlap).unwrap();

    let mut missing_end = book.new_note(ObjectType::Note, "Missing end").unwrap();
    missing_end.metadata.dates.scheduled = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 5, 10).unwrap()),
        ..Default::default()
    });
    book.save_note(&missing_end).unwrap();

    let mut reversed = book.new_note(ObjectType::Note, "Reversed").unwrap();
    reversed.metadata.dates.scheduled = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 7, 1).unwrap()),
        ..Default::default()
    });
    reversed.metadata.dates.due = Some(crate::model::FlexDate {
        date: Some(NaiveDate::from_ymd_opt(2024, 6, 20).unwrap()),
        ..Default::default()
    });
    book.save_note(&reversed).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Timeline,
            timeline_primary_date: TimelineDateField::Scheduled,
            timeline_fallback_date: None,
            timeline_range_end_date: Some(TimelineDateField::Due),
            timeline_granularity: TimelineGranularity::Day,
            ..Default::default()
        })
        .unwrap();

    assert_eq!(result.timeline.as_ref().unwrap().undated_count, 0);
    let planned_node = result
        .nodes
        .iter()
        .find(|node| node.title == "Planned")
        .unwrap();
    let planned_range = planned_node.timeline_range.as_ref().unwrap();
    assert_eq!(planned_range.end_date.source_field, TimelineDateField::Due);
    assert!(planned_range.end_date.date_only);
    assert!(planned_range.end_x > planned_node.x);

    let overlap_node = result
        .nodes
        .iter()
        .find(|node| node.title == "Overlap")
        .unwrap();
    assert_ne!(
        (planned_node.y * 1_000.0).round() as i32,
        (overlap_node.y * 1_000.0).round() as i32,
        "overlapping ranges should use different collision lanes"
    );

    let missing_end_node = result
        .nodes
        .iter()
        .find(|node| node.title == "Missing end")
        .unwrap();
    assert!(missing_end_node.timeline_date.is_some());
    assert!(missing_end_node.timeline_range.is_none());

    let reversed_node = result
        .nodes
        .iter()
        .find(|node| node.title == "Reversed")
        .unwrap();
    let reversed_range = reversed_node.timeline_range.as_ref().unwrap();
    assert!(reversed_range.end_before_start);
    assert!(reversed_range.end_x < reversed_node.x);
}

#[test]
fn timeline_granularity_autoselects_from_span() {
    assert_eq!(
        resolve_granularity(
            TimelineGranularity::Auto,
            0,
            MS_PER_HOUR,
            &GraphConfig::default().timeline_layout
        ),
        TimelineGranularity::Hour
    );
    assert_eq!(
        resolve_granularity(
            TimelineGranularity::Auto,
            0,
            10 * MS_PER_DAY,
            &GraphConfig::default().timeline_layout
        ),
        TimelineGranularity::Day
    );
    assert_eq!(
        resolve_granularity(
            TimelineGranularity::Auto,
            0,
            200 * MS_PER_DAY,
            &GraphConfig::default().timeline_layout
        ),
        TimelineGranularity::Month
    );
    assert_eq!(
        resolve_granularity(
            TimelineGranularity::Auto,
            0,
            4000 * MS_PER_DAY,
            &GraphConfig::default().timeline_layout
        ),
        TimelineGranularity::Year
    );
}

#[test]
fn timeline_buckets_are_calendar_aware() {
    use chrono::TimeZone;
    let ms = |y, m, d| {
        chrono::Utc
            .with_ymd_and_hms(y, m, d, 0, 0, 0)
            .unwrap()
            .timestamp_millis()
    };
    let mid_march = chrono::Utc
        .with_ymd_and_hms(2024, 3, 15, 12, 30, 0)
        .unwrap()
        .timestamp_millis();
    assert_eq!(
        floor_to_bucket(mid_march, TimelineGranularity::Month),
        ms(2024, 3, 1)
    );
    assert_eq!(
        next_bucket(ms(2024, 3, 1), TimelineGranularity::Month),
        ms(2024, 4, 1)
    );
    assert_eq!(
        next_bucket(ms(2024, 12, 1), TimelineGranularity::Month),
        ms(2025, 1, 1)
    );
    assert_eq!(
        floor_to_bucket(ms(2024, 12, 5), TimelineGranularity::Year),
        ms(2024, 1, 1)
    );
    assert_eq!(
        next_bucket(ms(2024, 1, 1), TimelineGranularity::Year),
        ms(2025, 1, 1)
    );
    assert_eq!(
        previous_bucket(ms(2024, 3, 1), TimelineGranularity::Month),
        ms(2024, 2, 1)
    );
    assert_eq!(
        previous_bucket(ms(2024, 1, 1), TimelineGranularity::Month),
        ms(2023, 12, 1)
    );
    assert_eq!(
        previous_bucket(ms(2024, 1, 1), TimelineGranularity::Year),
        ms(2023, 1, 1)
    );
}

#[test]
fn timeline_day_focus_includes_bucket_padding() {
    use chrono::TimeZone;
    let (_directory, book) = test_book();
    add_note_created(
        &book,
        "Start",
        chrono::Utc.with_ymd_and_hms(2024, 5, 1, 0, 0, 0).unwrap(),
    );
    add_note_created(
        &book,
        "Middle",
        chrono::Utc.with_ymd_and_hms(2024, 5, 3, 0, 0, 0).unwrap(),
    );
    add_note_created(
        &book,
        "End",
        chrono::Utc.with_ymd_and_hms(2024, 5, 5, 0, 0, 0).unwrap(),
    );

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Timeline,
            timeline_granularity: TimelineGranularity::Day,
            ..Default::default()
        })
        .unwrap();
    let meta = result.timeline.as_ref().unwrap();

    assert_eq!(meta.granularity, TimelineGranularity::Day);
    assert_eq!(
        meta.start_ms,
        chrono::Utc
            .with_ymd_and_hms(2024, 4, 29, 0, 0, 0)
            .unwrap()
            .timestamp_millis()
    );
    assert_eq!(
        meta.end_ms,
        chrono::Utc
            .with_ymd_and_hms(2024, 5, 8, 0, 0, 0)
            .unwrap()
            .timestamp_millis()
    );
    assert!(result.nodes.iter().all(|node| {
        node.timeline_date.is_some() && node.x >= meta.focus_start_x && node.x <= meta.focus_end_x
    }));
}

#[test]
fn timeline_month_focus_includes_bucket_padding_and_undated_lane() {
    use chrono::{NaiveDate, TimeZone};
    let (_directory, book) = test_book();
    for (title, month) in [("January", 1), ("March", 3), ("May", 5)] {
        let mut note = book.new_note(ObjectType::Note, title).unwrap();
        note.metadata.dates.completed = Some(crate::model::FlexDate {
            date: Some(NaiveDate::from_ymd_opt(2024, month, 1).unwrap()),
            ..Default::default()
        });
        book.save_note(&note).unwrap();
    }
    let mut undated = book.new_note(ObjectType::Note, "Undated").unwrap();
    undated.metadata.dates.completed = None;
    book.save_note(&undated).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Timeline,
            timeline_primary_date: TimelineDateField::Completed,
            timeline_fallback_date: None,
            timeline_granularity: TimelineGranularity::Month,
            ..Default::default()
        })
        .unwrap();
    let meta = result.timeline.as_ref().unwrap();

    assert_eq!(meta.granularity, TimelineGranularity::Month);
    assert_eq!(meta.undated_count, 1);
    assert_eq!(meta.focus_start_x, 0.0);
    assert_eq!(
        meta.start_ms,
        chrono::Utc
            .with_ymd_and_hms(2023, 11, 1, 0, 0, 0)
            .unwrap()
            .timestamp_millis()
    );
    assert_eq!(
        meta.end_ms,
        chrono::Utc
            .with_ymd_and_hms(2024, 8, 1, 0, 0, 0)
            .unwrap()
            .timestamp_millis()
    );
    assert!(result
        .nodes
        .iter()
        .filter(|node| node.timeline_date.is_some())
        .all(|node| {
            node.timeline_date.is_some()
                && node.x >= meta.focus_start_x
                && node.x <= meta.focus_end_x
        }));
}

#[test]
fn timeline_with_no_dated_notes_parks_everyone() {
    let (_directory, book) = test_book();
    let mut note = book.new_note(ObjectType::Note, "Floating").unwrap();
    note.body = "no resolvable date".into();
    book.save_note(&note).unwrap();

    let corpus = SemanticGraphCorpus::build(&book).unwrap();
    let result = corpus
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Timeline,
            timeline_primary_date: TimelineDateField::Scheduled,
            timeline_fallback_date: None,
            ..Default::default()
        })
        .unwrap();
    let meta = result.timeline.unwrap();
    assert_eq!(meta.undated_count, 1);
    assert!(meta.ticks.is_empty());
    assert!(result
        .nodes
        .iter()
        .all(|node| node.x.is_finite() && node.y.is_finite()));
}
