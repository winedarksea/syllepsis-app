use super::*;
use crate::config::Config;
use crate::search::overlap_test_support::{body_of_paragraphs, embedded_corpus, test_note};
use crate::search::shingles::{ShingleIndex, ShingleSettings};
use crate::search::SemanticCorpus;

fn shingles_for(corpus: &SemanticCorpus, config: &Config) -> ShingleIndex {
    ShingleIndex::build(
        ShingleSettings::from_config(&config.overlap),
        corpus
            .notes()
            .iter()
            .map(|note| (note.id.ulid(), note.body.as_str())),
    )
}

fn sorted_pairs(scan: &OverlapScan) -> Vec<OverlapPair> {
    let mut pairs: Vec<OverlapPair> = scan.pairs().cloned().collect();
    pairs.sort_by(|left, right| (&left.a_ulid, &left.b_ulid).cmp(&(&right.a_ulid, &right.b_ulid)));
    pairs
}

/// Notes of `paragraphs_per_note` distinct paragraphs, plus a copy of three paragraphs of every
/// `copy_every`-th note.
fn synthetic_corpus(
    note_count: usize,
    paragraphs_per_note: usize,
    copy_every: usize,
    config: &Config,
) -> SemanticCorpus {
    let mut notes = Vec::new();
    for note_index in 0..note_count {
        let first = note_index * paragraphs_per_note;
        notes.push(test_note(
            &format!("note {note_index}"),
            &body_of_paragraphs(first..first + paragraphs_per_note),
        ));
        if note_index % copy_every == 0 {
            notes.push(test_note(
                &format!("copy {note_index}"),
                &body_of_paragraphs(first + 1..first + 4),
            ));
        }
    }
    embedded_corpus(notes, config)
}

#[test]
fn bucket_scan_and_direct_rescan_find_the_same_pairs() {
    let config = Config::default();
    let corpus = synthetic_corpus(40, 5, 4, &config);
    let shingles = shingles_for(&corpus, &config);
    let context = OverlapContext::new(&corpus, &shingles, &config.overlap);
    let full = OverlapScan::full(&context);
    assert_eq!(full.pairs().count(), 10, "one pair per planted copy");

    let every_ulid: BTreeSet<String> = corpus
        .notes()
        .iter()
        .map(|note| note.id.ulid().to_string())
        .collect();
    let mut rescanned = full.clone();
    rescanned.refresh_notes(&context, &every_ulid);
    assert_eq!(
        sorted_pairs(&rescanned),
        sorted_pairs(&full),
        "bucket route, all notes"
    );

    let few: BTreeSet<String> = every_ulid.iter().take(8).cloned().collect();
    let mut rescanned = full.clone();
    rescanned.refresh_notes(&context, &few);
    assert_eq!(
        sorted_pairs(&rescanned),
        sorted_pairs(&full),
        "direct route, a few notes"
    );
}

/// Rough timing of a full scan; run with
/// `cargo test -p syllepsis-core --release --lib overlap_scan_benchmark -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark: builds and scans a 5k-note synthetic corpus"]
fn overlap_scan_benchmark_on_five_thousand_notes() {
    let config = Config::default();
    let built = std::time::Instant::now();
    let corpus = synthetic_corpus(5_000, 5, 50, &config);
    let passage_count: usize = (0..corpus.notes().len())
        .map(|index| {
            corpus
                .passages_of(index)
                .map_or(0, |passages| passages.len())
        })
        .sum();
    let shingles = shingles_for(&corpus, &config);
    println!(
        "corpus: {} notes, {passage_count} passages, built in {:?}",
        corpus.notes().len(),
        built.elapsed()
    );
    let scanned = std::time::Instant::now();
    let context = OverlapContext::new(&corpus, &shingles, &config.overlap);
    let scan = OverlapScan::full(&context);
    println!(
        "full scan: {} pairs in {:?}",
        scan.pairs().count(),
        scanned.elapsed()
    );
    assert_eq!(scan.pairs().count(), 100);
    let changed: BTreeSet<String> = corpus
        .notes()
        .iter()
        .take(10)
        .map(|note| note.id.ulid().to_string())
        .collect();
    let mut refreshed = scan.clone();
    let rescanned = std::time::Instant::now();
    refreshed.refresh_notes(&context, &changed);
    println!("rescan of 10 notes: {:?}", rescanned.elapsed());
}
