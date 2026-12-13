//! The "Sources / My notes" search filter: it narrows on `metadata.origin.source` without
//! touching ranking, and each hit carries its source for the row's badge.

use super::*;
use crate::app::commands::{create_note, update_note};
use crate::id::NoteId;
use crate::model::{NoteOrigin, ObjectType, SourceOrigin, SOURCE_KIND_PDF};
use crate::search::NoteProvenanceFilter;
use crate::storage::Book;

const CHEN_SOURCE_ID: &str = "01jf3k6w0000000000000000cd";
const OTHER_SOURCE_ID: &str = "01jf3k6w0000000000000000ef";

fn book() -> (tempfile::TempDir, Book) {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Test").unwrap();
    (dir, book)
}

fn add_note(book: &Book, title: &str, body: &str, source_id: Option<&str>) {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = body.to_string();
    let saved_id = update_note(book, note).unwrap().id;
    if let Some(source_id) = source_id {
        let mut note = book
            .store
            .read_note(&NoteId::parse(&saved_id).unwrap())
            .unwrap();
        // The editor save path keeps the stored origin, so provenance is written directly, the
        // way the import commit does.
        note.metadata.origin = NoteOrigin {
            source: Some(SourceOrigin {
                source_id: source_id.into(),
                title: "Chen et al.".into(),
                kind: SOURCE_KIND_PDF.into(),
                page_start: Some(12),
                page_end: Some(13),
                ..Default::default()
            }),
            ..Default::default()
        };
        book.save_note(&note).unwrap();
    }
}

fn hit_titles(book: &Book, filter: &SearchFilter) -> Vec<String> {
    let mut titles: Vec<String> =
        search(book, &SearchCorpusCache::default(), "lanternword", filter)
            .unwrap()
            .hits
            .into_iter()
            .map(|hit| hit.title)
            .collect();
    titles.sort();
    titles
}

fn provenance_filter(provenance: NoteProvenanceFilter) -> SearchFilter {
    SearchFilter {
        provenance,
        ..Default::default()
    }
}

#[test]
fn search_provenance_filter_separates_sources_from_my_notes() {
    let (_dir, book) = book();
    add_note(&book, "Mine", "lanternword thoughts", None);
    add_note(
        &book,
        "Chen excerpt",
        "lanternword quoted",
        Some(CHEN_SOURCE_ID),
    );
    add_note(
        &book,
        "Other excerpt",
        "lanternword cited",
        Some(OTHER_SOURCE_ID),
    );

    assert_eq!(
        hit_titles(&book, &provenance_filter(NoteProvenanceFilter::Any)),
        ["Chen excerpt", "Mine", "Other excerpt"]
    );
    assert_eq!(
        hit_titles(&book, &provenance_filter(NoteProvenanceFilter::Sources)),
        ["Chen excerpt", "Other excerpt"]
    );
    assert_eq!(
        hit_titles(&book, &provenance_filter(NoteProvenanceFilter::OwnNotes)),
        ["Mine"]
    );
    let one_source = SearchFilter {
        source_id: Some(CHEN_SOURCE_ID.into()),
        ..Default::default()
    };
    assert_eq!(hit_titles(&book, &one_source), ["Chen excerpt"]);
}

#[test]
fn search_hit_carries_its_source_for_the_badge() {
    let (_dir, book) = book();
    add_note(&book, "Mine", "lanternword thoughts", None);
    add_note(
        &book,
        "Chen excerpt",
        "lanternword quoted",
        Some(CHEN_SOURCE_ID),
    );
    let results = search(
        &book,
        &SearchCorpusCache::default(),
        "lanternword",
        &SearchFilter::default(),
    )
    .unwrap();
    let source_of = |title: &str| {
        results
            .hits
            .iter()
            .find(|hit| hit.title == title)
            .unwrap()
            .source
            .clone()
    };
    assert!(source_of("Mine").is_none());
    let source = source_of("Chen excerpt").unwrap();
    assert_eq!(source.source_id, CHEN_SOURCE_ID);
    assert_eq!((source.page_start, source.page_end), (Some(12), Some(13)));
}
