//! Golden ranking test: fixed queries and filters over the deterministic fixture book must return
//! exactly the stored hits, scores, ranking signals and facets. It guards performance work on the
//! search path, which must never change results. Regenerate the snapshot only for an intended
//! ranking change: `SYLLEPSIS_UPDATE_SEARCH_GOLDEN=1 cargo test -p syllepsis-core golden`.

use serde::Serialize;

use super::search_test_fixture::{fixture_query_embedding, search_fixture_book};
use super::search_with_query_embedding;
use crate::app::search_cache::SearchCorpusCache;
use crate::model::NoteVisibility;
use crate::search::{FacetCount, SearchFilter, SearchRankingSignals};
use crate::storage::Book;

const GOLDEN_FIXTURE_NOTE_COUNT: usize = 72;
const GOLDEN_SNAPSHOT_PATH: &str = "tests/fixtures/search_golden.json";
const UPDATE_GOLDEN_ENV: &str = "SYLLEPSIS_UPDATE_SEARCH_GOLDEN";

#[derive(Serialize)]
struct GoldenHit {
    note_id: String,
    score: f32,
    ranking_signals: SearchRankingSignals,
}

#[derive(Serialize)]
pub(super) struct GoldenCaseResult {
    case: String,
    hits: Vec<GoldenHit>,
    facets: Vec<FacetCount>,
}

pub(super) struct GoldenCase {
    pub(super) name: &'static str,
    query: &'static str,
    filter: SearchFilter,
    embed_query: bool,
}

pub(super) fn golden_cases() -> Vec<GoldenCase> {
    let case = |name, query, filter, embed_query| GoldenCase {
        name,
        query,
        filter,
        embed_query,
    };
    let visibility = |visibility| SearchFilter {
        visibility,
        ..Default::default()
    };
    vec![
        case("two words", "compost garden", SearchFilter::default(), true),
        case(
            "phrase",
            "breaker panel wiring",
            SearchFilter::default(),
            true,
        ),
        case("single word", "kitchen", SearchFilter::default(), true),
        case("lexical only", "kitchen", SearchFilter::default(), false),
        case("stopword only", "the", SearchFilter::default(), true),
        case(
            "no lexical match",
            "zzzunknownword",
            SearchFilter::default(),
            true,
        ),
        case("repeated word", "soil soil", SearchFilter::default(), true),
        case(
            "category filter",
            "window frame insulation",
            SearchFilter {
                categories: vec!["windows".into(), "garden".into()],
                ..Default::default()
            },
            true,
        ),
        case(
            "starred only",
            "repair budget",
            SearchFilter {
                starred_only: true,
                ..Default::default()
            },
            true,
        ),
        case(
            "body length",
            "pipe valve drain",
            SearchFilter {
                min_body_len: Some(200),
                max_body_len: Some(500),
                ..Default::default()
            },
            true,
        ),
        case(
            "archive",
            "garden",
            visibility(NoteVisibility::Archived),
            true,
        ),
        case("trash", "the", visibility(NoteVisibility::Trash), true),
        case(
            "active after archive",
            "garden",
            SearchFilter::default(),
            true,
        ),
    ]
}

pub(super) fn run_case(
    book: &Book,
    cache: &SearchCorpusCache,
    case: &GoldenCase,
) -> GoldenCaseResult {
    let query_embedding = case
        .embed_query
        .then(|| fixture_query_embedding(book, case.query));
    let results = search_with_query_embedding(
        book,
        cache,
        case.query,
        &case.filter,
        query_embedding.as_ref(),
    )
    .unwrap();
    GoldenCaseResult {
        case: case.name.to_string(),
        hits: results
            .hits
            .into_iter()
            .map(|hit| GoldenHit {
                note_id: hit.note_id,
                score: hit.score,
                ranking_signals: hit.ranking_signals,
            })
            .collect(),
        facets: results.facets,
    }
}

pub(super) fn snapshot_json(results: &[GoldenCaseResult]) -> String {
    serde_json::to_string_pretty(results).unwrap() + "\n"
}

#[test]
fn search_results_match_the_golden_snapshot() {
    let fixture = search_fixture_book(GOLDEN_FIXTURE_NOTE_COUNT);
    let shared_cache = SearchCorpusCache::default();
    let cases = golden_cases();
    // One cache across every case (visibility switches included), as the app runs searches.
    let with_shared_cache: Vec<GoldenCaseResult> = cases
        .iter()
        .map(|case| run_case(&fixture.book, &shared_cache, case))
        .collect();
    let actual = snapshot_json(&with_shared_cache);

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN_SNAPSHOT_PATH);
    if std::env::var_os(UPDATE_GOLDEN_ENV).is_some() {
        std::fs::write(&path, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "read {}: {error} (set {UPDATE_GOLDEN_ENV}=1 to create it)",
            path.display()
        )
    });
    assert!(
        actual == expected,
        "search results changed from {GOLDEN_SNAPSHOT_PATH}; diff the file after rerunning with \
         {UPDATE_GOLDEN_ENV}=1 if the change is intended"
    );

    // A fresh cache and a fresh `_derived` index per case must agree with the shared run.
    for (case, shared) in cases.iter().zip(&with_shared_cache) {
        std::fs::remove_dir_all(crate::storage::layout::derived_dir(&fixture.book.root)).unwrap();
        let fresh = run_case(&fixture.book, &SearchCorpusCache::default(), case);
        assert_eq!(
            snapshot_json(std::slice::from_ref(&fresh)),
            snapshot_json(std::slice::from_ref(shared)),
            "case {:?}: fresh cache and index disagree with the shared cache",
            case.name
        );
    }
}
