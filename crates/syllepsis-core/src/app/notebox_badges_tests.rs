use chrono::TimeZone;

use super::*;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 6, 1, 12, 0, 0).unwrap()
}

fn cfg() -> NoteboxBadgesConfig {
    NoteboxBadgesConfig {
        dusty_after_days: 730,
        evergreen_min_opens: 8,
        evergreen_window_days: 30,
        ..NoteboxBadgesConfig::default()
    }
}

fn linked_categorized_fresh_note() -> NoteBadgeFacts {
    NoteBadgeFacts {
        inbound_link_count: 1,
        has_categories: true,
        updated: now(),
    }
}

#[test]
fn orphan_needs_both_no_inbound_links_and_no_categories() {
    let unopened = NoteOpenFacts::default();
    let mut facts = linked_categorized_fresh_note();
    assert!(badges_for_note(&facts, &unopened, &cfg(), now()).is_empty());
    facts.inbound_link_count = 0;
    assert!(badges_for_note(&facts, &unopened, &cfg(), now()).is_empty());
    facts.has_categories = false;
    assert_eq!(
        badges_for_note(&facts, &unopened, &cfg(), now()),
        vec![NoteboxBadge::Orphan]
    );
    facts.inbound_link_count = 1;
    assert!(badges_for_note(&facts, &unopened, &cfg(), now()).is_empty());
}

#[test]
fn dusty_starts_just_past_the_threshold_from_the_later_of_edit_and_open() {
    let threshold = Duration::days(730);
    let mut facts = linked_categorized_fresh_note();
    let unopened = NoteOpenFacts::default();
    facts.updated = now() - threshold;
    assert!(badges_for_note(&facts, &unopened, &cfg(), now()).is_empty());
    facts.updated = now() - threshold - Duration::seconds(1);
    assert_eq!(
        badges_for_note(&facts, &unopened, &cfg(), now()),
        vec![NoteboxBadge::Dusty]
    );
    // A recent open on this device keeps an old edit from being dusty, and vice versa.
    let opened_recently = NoteOpenFacts {
        opens_within_evergreen_window: 1,
        last_opened: Some(now() - threshold),
    };
    assert!(badges_for_note(&facts, &opened_recently, &cfg(), now()).is_empty());
    let opened_long_ago = NoteOpenFacts {
        opens_within_evergreen_window: 0,
        last_opened: Some(now() - threshold * 2),
    };
    facts.updated = now();
    assert!(badges_for_note(&facts, &opened_long_ago, &cfg(), now()).is_empty());
}

#[test]
fn evergreen_starts_at_the_minimum_opens() {
    let facts = linked_categorized_fresh_note();
    let below = NoteOpenFacts {
        opens_within_evergreen_window: 7,
        last_opened: Some(now()),
    };
    assert!(badges_for_note(&facts, &below, &cfg(), now()).is_empty());
    let at = NoteOpenFacts {
        opens_within_evergreen_window: 8,
        last_opened: Some(now()),
    };
    assert_eq!(
        badges_for_note(&facts, &at, &cfg(), now()),
        vec![NoteboxBadge::Evergreen]
    );
}

#[test]
fn open_facts_count_opens_at_the_window_edge_but_not_past_it() {
    let note_ulid = "01jh5k3q2x9y8w7v6t5s4r3q2p";
    let mut history = NoteOpenHistory::default();
    history.record_open(note_ulid, now() - Duration::days(31));
    history.record_open(note_ulid, now() - Duration::days(30));
    history.record_open(note_ulid, now());
    let facts = NoteOpenFacts::from_history(&history, note_ulid, &cfg(), now());
    assert_eq!(facts.opens_within_evergreen_window, 2);
    assert_eq!(facts.last_opened, Some(now()));
}
