//! Shared setup for the place-in-book and remove-from-book tests.

use super::*;
use crate::model::PriorKind;
use crate::sort::RenderItem;
use std::path::PathBuf;
use std::time::SystemTime;

/// A note saved with `prior` (or unsorted with `None`); returns its id.
pub(super) fn note_at(book: &Book, title: &str, prior: Option<PriorEdge>) -> NoteId {
    let mut note = create_note(book, ObjectType::Note, title, None).unwrap();
    note.body = format!("{title} body");
    note.sorted = prior.is_some();
    note.prior = prior;
    NoteId::parse(&update_note_with_prior(book, note).unwrap().id).unwrap()
}

pub(super) fn follows(id: &NoteId) -> Option<PriorEdge> {
    Some(PriorEdge::follows(id.clone(), PriorKind::NewParagraph))
}

pub(super) fn opens(category: &str) -> Option<PriorEdge> {
    Some(PriorEdge::starts_category(category))
}

pub(super) fn chapter(book: &Book, name: &str) {
    create_category(book, Category::new(name)).unwrap();
}

/// The Book View's note titles in reading order.
pub(super) fn book_view_titles(book: &Book) -> Vec<String> {
    book_view(book)
        .unwrap()
        .into_iter()
        .filter_map(|item| match item {
            RenderItem::Note(note) => Some(note.title),
            RenderItem::Heading { .. } => None,
        })
        .collect()
}

/// The Book View neighbours of `title`: (before, after).
pub(super) fn book_view_neighbours(book: &Book, title: &str) -> (Option<String>, Option<String>) {
    let titles = book_view_titles(book);
    let index = titles
        .iter()
        .position(|candidate| candidate == title)
        .unwrap_or_else(|| panic!("{title} not in the book view: {titles:?}"));
    (
        index.checked_sub(1).map(|i| titles[i].clone()),
        titles.get(index + 1).cloned(),
    )
}

pub(super) fn stored_note(book: &Book, id: &NoteId) -> Note {
    book.store.read_note(id).unwrap()
}

/// Every note file's path, modification time and bytes, to prove a preview wrote nothing.
pub(super) fn note_files_state(book: &Book) -> Vec<(PathBuf, SystemTime, Vec<u8>)> {
    let mut state = Vec::new();
    let mut pending = vec![book.root.clone()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
                state.push((path.clone(), modified, std::fs::read(&path).unwrap()));
            }
        }
    }
    state.sort_by(|left, right| left.0.cmp(&right.0));
    state
}
