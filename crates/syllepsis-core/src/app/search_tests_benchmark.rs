//! Search timing benchmark over a phone-sized fixture book. Ignored by default; run it with
//! `cargo test -p syllepsis-core search_timing_benchmark -- --ignored --nocapture`.

use std::time::{Duration, Instant};

use super::search_test_fixture::{fixture_query_embedding, search_fixture_book};
use super::search_with_query_embedding;
use crate::app::search_cache::{CacheScope, SearchCorpusCache};
use crate::model::NoteVisibility;
use crate::search::search_stage_timings::fractional_millis;
use crate::search::SearchFilter;
use crate::storage::{Book, NoteStore};

const BENCHMARK_NOTE_COUNT: usize = 1_500;
const WARM_REPEAT_RUNS: usize = 5;
const BENCHMARK_QUERY: &str = "compost garden soil";

fn timed_search(book: &Book, cache: &SearchCorpusCache, filter: &SearchFilter) -> Duration {
    let query_embedding = fixture_query_embedding(book, BENCHMARK_QUERY);
    let started = Instant::now();
    search_with_query_embedding(book, cache, BENCHMARK_QUERY, filter, Some(&query_embedding))
        .unwrap();
    started.elapsed()
}

fn report(label: &str, elapsed: Duration) {
    println!(
        "search benchmark | {label:<32} | {:>9.2} ms",
        fractional_millis(elapsed)
    );
}

#[test]
#[ignore = "timing benchmark; run explicitly with --ignored --nocapture"]
fn search_timing_benchmark() {
    let fixture = search_fixture_book(BENCHMARK_NOTE_COUNT);
    let book = &fixture.book;
    let cache = SearchCorpusCache::default();
    let active = SearchFilter::default();

    report("cold search", timed_search(book, &cache, &active));

    let mut warm_runs: Vec<Duration> = (0..WARM_REPEAT_RUNS)
        .map(|_| timed_search(book, &cache, &active))
        .collect();
    warm_runs.sort();
    report("warm repeat (median)", warm_runs[WARM_REPEAT_RUNS / 2]);

    let edited_id = &fixture.note_ids[BENCHMARK_NOTE_COUNT / 2];
    let mut edited = book.store.read_note(edited_id).unwrap();
    edited.body.push_str(" freshly edited paragraph");
    book.save_note(&edited).unwrap();
    report(
        "after editing one note",
        timed_search(book, &cache, &active),
    );

    cache.invalidate(CacheScope::note(
        &fixture.note_ids[BENCHMARK_NOTE_COUNT / 3],
    ));
    report(
        "after one sidecar invalidation",
        timed_search(book, &cache, &active),
    );

    let garden_only = SearchFilter {
        categories: vec!["garden".into()],
        ..Default::default()
    };
    report("filter change", timed_search(book, &cache, &garden_only));

    let archived = SearchFilter {
        visibility: NoteVisibility::Archived,
        ..Default::default()
    };
    report("archive search", timed_search(book, &cache, &archived));
    report("active after archive", timed_search(book, &cache, &active));

    let restarted_cache = SearchCorpusCache::default();
    report(
        "after restart (new cache)",
        timed_search(book, &restarted_cache, &active),
    );
}
