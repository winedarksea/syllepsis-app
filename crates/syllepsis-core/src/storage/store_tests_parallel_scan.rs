//! Whole-book scans split per-file work across threads; these pin that the results still match a
//! serial pass in walk/snapshot order (duplicate "first seen" id, issue order, error handling), on
//! books large enough to spread over every worker. Also holds the ignored scan-timing benchmark.

use super::*;
use crate::search::overlap_test_support::{body_of_paragraphs, test_note};

/// Enough files that every worker gets many, so an ordering bug cannot hide in one worker.
const MIXED_BOOK_GOOD_NOTE_COUNT: usize = 240;
/// Every n-th good note gets a conflict copy with a different slug but the same ulid.
const MIXED_BOOK_DUPLICATE_EVERY: usize = 9;
/// Every n-th good note is followed by a file whose id cannot be parsed.
const MIXED_BOOK_BAD_ID_EVERY: usize = 7;
/// Every n-th good note is followed by a file with no frontmatter at all.
const MIXED_BOOK_NO_FRONTMATTER_EVERY: usize = 11;
/// Every n-th good note is followed by a file whose id parses but whose full parse fails.
const MIXED_BOOK_BAD_BODY_EVERY: usize = 13;
/// Subfolders the mixed book spreads its files over, so the walk recurses.
const MIXED_BOOK_FOLDER_COUNT: usize = 4;

fn write_serialized_note(path: &Path, note: &Note) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, frontmatter::serialize_note(note).unwrap()).unwrap();
}

/// A book mixing good notes, duplicated ids, bad ids, missing frontmatter and bad bodies.
fn mixed_book() -> (tempfile::TempDir, FsNoteStore) {
    let dir = tempfile::tempdir().unwrap();
    for note_index in 0..MIXED_BOOK_GOOD_NOTE_COUNT {
        let folder = dir
            .path()
            .join(format!("folder{}", note_index % MIXED_BOOK_FOLDER_COUNT));
        let note = test_note(&format!("note {note_index}"), &body_of_paragraphs(0..2));
        write_serialized_note(&folder.join(layout::note_filename(&note.id)), &note);
        if note_index % MIXED_BOOK_DUPLICATE_EVERY == 0 {
            let mut copy = note.clone();
            copy.id = NoteId::with_ulid("note", &format!("copy {note_index}"), note.id.ulid());
            write_serialized_note(&dir.path().join(format!("copy-{note_index}.md")), &copy);
        }
        if note_index % MIXED_BOOK_BAD_ID_EVERY == 0 {
            fs::write(
                folder.join(format!("bad-id-{note_index}.md")),
                "---\nid: not-a-real-id\n---\nbody",
            )
            .unwrap();
        }
        if note_index % MIXED_BOOK_NO_FRONTMATTER_EVERY == 0 {
            fs::write(folder.join(format!("plain-{note_index}.md")), "just text").unwrap();
        }
        if note_index % MIXED_BOOK_BAD_BODY_EVERY == 0 {
            let bad_body_id = test_note(&format!("bad body {note_index}"), "").id;
            fs::write(
                folder.join(format!("bad-body-{note_index}.md")),
                format!("---\nid: {bad_body_id}\ntype: definitely_not_a_real_type\n---\nbody"),
            )
            .unwrap();
        }
    }
    let store = FsNoteStore::open(dir.path()).unwrap();
    (dir, store)
}

#[test]
fn refresh_matches_a_serial_pass_in_walk_order() {
    let (_dir, store) = mixed_book();

    let NoteFileScan { files, .. } = store.scan_note_files().unwrap();
    let mut expected_issues = Vec::new();
    let mut expected_first_id_by_ulid: HashMap<String, NoteId> = HashMap::new();
    let mut expected_file_count_by_ulid: HashMap<String, usize> = HashMap::new();
    for path in &files {
        match read_frontmatter_id(path) {
            Ok(Some(id)) => {
                let ulid = id.ulid().to_string();
                *expected_file_count_by_ulid.entry(ulid.clone()).or_default() += 1;
                expected_first_id_by_ulid.entry(ulid).or_insert(id);
            }
            Ok(None) => expected_issues.push((store.relative_path(path), "missing frontmatter")),
            Err(_) => expected_issues.push((store.relative_path(path), "error")),
        }
    }

    let actual_issues = store.id_scan_issues.read().unwrap().clone();
    let actual_issue_shapes: Vec<(String, &str)> = actual_issues
        .iter()
        .map(|issue| {
            let kind = if issue.error == "missing frontmatter" {
                "missing frontmatter"
            } else {
                "error"
            };
            (issue.path.clone(), kind)
        })
        .collect();
    assert_eq!(actual_issue_shapes, expected_issues);

    let duplicates = store.duplicate_note_files.read().unwrap();
    let expected_duplicate_count = expected_file_count_by_ulid
        .values()
        .filter(|count| **count > 1)
        .count();
    assert_eq!(duplicates.len(), expected_duplicate_count);
    assert!(
        expected_duplicate_count > 1,
        "fixture must plant duplicates"
    );
    for (ulid, files) in duplicates.iter() {
        assert_eq!(
            files.id, expected_first_id_by_ulid[ulid],
            "first-seen id of {ulid}"
        );
    }
}

#[test]
fn read_all_notes_matches_a_serial_pass_in_snapshot_order() {
    let (_dir, store) = mixed_book();

    let snapshot: Vec<(String, PathBuf)> = store
        .index
        .read()
        .unwrap()
        .iter()
        .map(|(ulid, entry)| (ulid.clone(), entry.path.clone()))
        .collect();
    let mut expected_note_ids = Vec::new();
    let mut expected_parse_issues = Vec::new();
    for (ulid, path) in &snapshot {
        match frontmatter::parse_note(&fs::read_to_string(path).unwrap()) {
            Ok(note) => expected_note_ids.push(note.id),
            Err(error) => expected_parse_issues.push(NoteLoadIssue {
                path: store.relative_path(path),
                ulid: Some(ulid.clone()),
                error: error.to_string(),
            }),
        }
    }

    let notes = store.read_all_notes().unwrap();
    let actual_note_ids: Vec<NoteId> = notes.into_iter().map(|note| note.id).collect();
    assert_eq!(actual_note_ids, expected_note_ids);
    assert!(
        expected_parse_issues.len() > 1,
        "fixture must plant bad bodies"
    );
    assert_eq!(*store.parse_issues.read().unwrap(), expected_parse_issues);
}

#[test]
fn read_all_notes_io_error_leaves_index_and_parse_issues_untouched() {
    let (_dir, store) = mixed_book();
    store.read_all_notes().unwrap();
    let parse_issues_before = store.parse_issues.read().unwrap().clone();
    let index_size_before = store.index.read().unwrap().len();

    // One note deleted (would be pruned on success) and one replaced by a folder, which reads as
    // an I/O error other than NotFound and must fail the whole call as before.
    let mut indexed_paths: Vec<PathBuf> = store
        .index
        .read()
        .unwrap()
        .values()
        .map(|entry| entry.path.clone())
        .collect();
    indexed_paths.sort();
    fs::remove_file(&indexed_paths[0]).unwrap();
    fs::remove_file(&indexed_paths[1]).unwrap();
    fs::create_dir(&indexed_paths[1]).unwrap();

    assert!(store.read_all_notes().is_err());
    assert_eq!(store.index.read().unwrap().len(), index_size_before);
    assert_eq!(*store.parse_issues.read().unwrap(), parse_issues_before);
}

/// Notes in the timing benchmark: about the 1,573-note book measured on the Galaxy A03s.
const BENCHMARK_NOTE_COUNT: usize = 1_500;
/// 40-word paragraphs per benchmark note body (~320 words).
const BENCHMARK_PARAGRAPHS_PER_NOTE: usize = 8;
const BENCHMARK_CATEGORIES_PER_NOTE: usize = 3;
const BENCHMARK_REPETITIONS: usize = 5;

fn median_milliseconds(mut samples: Vec<f64>) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

/// Rough timing of the two whole-book scans; run with
/// `cargo test -p syllepsis-core --features loro --lib store_scan_benchmark -- --ignored --nocapture`.
#[test]
#[ignore = "benchmark: writes and rescans a 1.5k-note book"]
fn store_scan_benchmark_on_fifteen_hundred_notes() {
    let dir = tempfile::tempdir().unwrap();
    for note_index in 0..BENCHMARK_NOTE_COUNT {
        let first_paragraph = note_index * BENCHMARK_PARAGRAPHS_PER_NOTE;
        let mut note = test_note(
            &format!("benchmark note {note_index}"),
            &body_of_paragraphs(first_paragraph..first_paragraph + BENCHMARK_PARAGRAPHS_PER_NOTE),
        );
        note.summary = format!("Summary of benchmark note {note_index}.");
        note.categories = (0..BENCHMARK_CATEGORIES_PER_NOTE)
            .map(|category| format!("category-{}", (note_index + category) % 40))
            .collect();
        write_serialized_note(&dir.path().join(layout::note_filename(&note.id)), &note);
    }
    let store = FsNoteStore::open(dir.path()).unwrap();

    let mut refresh_samples = Vec::new();
    let mut read_all_samples = Vec::new();
    for _ in 0..BENCHMARK_REPETITIONS {
        let started = std::time::Instant::now();
        store.refresh().unwrap();
        refresh_samples.push(started.elapsed().as_secs_f64() * 1_000.0);
        let started = std::time::Instant::now();
        let notes = store.read_all_notes().unwrap();
        read_all_samples.push(started.elapsed().as_secs_f64() * 1_000.0);
        assert_eq!(notes.len(), BENCHMARK_NOTE_COUNT);
    }
    eprintln!(
        "{BENCHMARK_NOTE_COUNT} notes: refresh median {:.1} ms, read_all_notes median {:.1} ms",
        median_milliseconds(refresh_samples),
        median_milliseconds(read_all_samples)
    );
}
