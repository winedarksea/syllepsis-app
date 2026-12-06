//! The graph never shows notes a `hide_tagged_notes` category hides (or an unreadable category
//! withholds); the category-only `hidden` leaves them on the graph.

use super::*;
use crate::model::ObjectType;
use crate::storage::Book;

fn node_titles(book: &Book) -> Vec<String> {
    let mut titles: Vec<String> = SemanticGraphCorpus::build(book)
        .unwrap()
        .analyze(&GraphAnalysisRequest::default())
        .unwrap()
        .nodes
        .into_iter()
        .map(|node| node.title)
        .collect();
    titles.sort();
    titles
}

#[test]
fn graph_omits_notes_hidden_by_their_category() {
    let directory = tempfile::tempdir().unwrap();
    let book = Book::create(directory.path(), "Graph privacy").unwrap();
    for (title, category) in [
        ("Public", "garden"),
        ("Entry", "journal"),
        ("Draft", "drafts"),
    ] {
        let mut note = book.new_note(ObjectType::Note, title).unwrap();
        note.categories = vec![category.into()];
        book.save_note(&note).unwrap();
    }
    let mut journal = Category::new("journal");
    journal.hide_tagged_notes = true;
    book.store.write_category(&journal).unwrap();
    let mut drafts = Category::new("drafts");
    drafts.hidden = true;
    book.store.write_category(&drafts).unwrap();
    let fingerprint_before = current_corpus_fingerprint(&book).unwrap();

    assert_eq!(node_titles(&book), vec!["Draft", "Public"]);

    std::fs::write(
        crate::storage::layout::categories_dir(&book.root).join("drafts.md"),
        "---\nhidden: [not a bool\n---\n",
    )
    .unwrap();
    assert_eq!(node_titles(&book), vec!["Public"]);
    assert_ne!(
        current_corpus_fingerprint(&book).unwrap(),
        fingerprint_before
    );
}
