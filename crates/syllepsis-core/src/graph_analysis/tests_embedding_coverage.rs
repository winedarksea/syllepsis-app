//! The semantic layout survives notes that are never embedded (search-excluded) and a few
//! awaiting re-embedding; unembedded notes sit beside their category peers.

use super::*;
use crate::app::lifecycle::set_category_exclude_from_search;
use crate::id::NoteId;
use crate::model::ObjectType;
use crate::storage::Book;

fn saved_note(book: &Book, title: &str, body: &str, category: &str) -> Note {
    let mut note = book.new_note(ObjectType::Note, title).unwrap();
    note.body = body.into();
    note.categories = vec![category.into()];
    book.save_note(&note).unwrap();
    note
}

/// Twelve embedded notes, half garden and half electrical: one awaiting note leaves 11/12 (above
/// the default 0.9), two leave 10/12 (below).
fn embedded_book() -> (tempfile::TempDir, Book, Vec<Note>) {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path(), "Graph coverage").unwrap();
    let notes: Vec<Note> = (0..12)
        .map(|index| {
            let (body, category) = if index < 6 {
                ("garden soil compost flowers", "garden")
            } else {
                ("electrical breaker circuit wiring", "electrical")
            };
            saved_note(&book, &format!("Note {index}"), body, category)
        })
        .collect();
    crate::embeddings::repository::write_test_sidecars(&book, &notes);
    (directory, book, notes)
}

fn pillars(book: &Book) -> GraphAnalysisResult {
    SemanticGraphCorpus::build(book)
        .unwrap()
        .analyze(&GraphAnalysisRequest {
            mode: GraphMode::Pillars,
            ..Default::default()
        })
        .unwrap()
}

fn node<'a>(result: &'a GraphAnalysisResult, id: &NoteId) -> &'a GraphAnalysisNode {
    result
        .nodes
        .iter()
        .find(|node| node.id == id.as_str())
        .unwrap()
}

#[test]
fn search_excluded_notes_do_not_force_the_category_fallback() {
    let (_directory, book, _notes) = embedded_book();
    let mut own_flag = saved_note(&book, "Excluded", "never embedded", "garden");
    own_flag.metadata.lifecycle.exclude_from_search = true;
    book.save_note(&own_flag).unwrap();
    // More withheld notes than the 10% allowance: only the category-aware rule keeps them out of
    // the denominator.
    for index in 0..3 {
        saved_note(
            &book,
            &format!("Private {index}"),
            "never embedded",
            "private",
        );
    }
    set_category_exclude_from_search(&book, "private", true).unwrap();

    let result = pillars(&book);
    assert!(result.provider.semantic, "fell back to the category layout");
    assert!(node(&result, &own_flag.id).no_semantic_signal);
    assert_eq!(result.summary.embedded_note_count, 12);
}

#[test]
fn one_note_awaiting_re_embedding_keeps_the_semantic_layout_near_its_category() {
    let (_directory, book, notes) = embedded_book();
    let mut edited = notes[0].clone();
    edited.body = "rewritten since it was embedded".into();
    book.save_note(&edited).unwrap();

    let result = pillars(&book);
    assert!(result.provider.semantic, "fell back to the category layout");
    let edited_node = node(&result, &edited.id);
    assert!(edited_node.no_semantic_signal);
    let garden_peers: Vec<&GraphAnalysisNode> = result
        .nodes
        .iter()
        .filter(|node| node.id != edited.id.as_str() && node.categories == ["garden"])
        .collect();
    let centre_x = garden_peers.iter().map(|node| node.x).sum::<f32>() / garden_peers.len() as f32;
    let centre_y = garden_peers.iter().map(|node| node.y).sum::<f32>() / garden_peers.len() as f32;
    let distance = ((edited_node.x - centre_x).powi(2) + (edited_node.y - centre_y).powi(2)).sqrt();
    assert!(distance < 0.05, "placed {distance} from its category peers");
}

#[test]
fn too_few_embedded_notes_fall_back_to_the_category_layout() {
    let (_directory, book, notes) = embedded_book();
    for note in &notes[..2] {
        let mut edited = note.clone();
        edited.body = "rewritten since it was embedded".into();
        book.save_note(&edited).unwrap();
    }
    assert!(!pillars(&book).provider.semantic);
}
