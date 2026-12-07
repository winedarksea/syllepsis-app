use super::*;
use crate::model::{ObjectType, PriorEdge, PriorKind};

fn note(title: &str) -> Note {
    Note::new(ObjectType::Note, title, "syllepsis_001")
}

fn follows(prior: &Note) -> Option<PriorEdge> {
    Some(PriorEdge::follows(
        prior.id.clone(),
        PriorKind::NewParagraph,
    ))
}

fn category(name: &str, long_name: &str, parent: Option<&str>) -> Category {
    let mut category = Category::new(name);
    category.long_name = long_name.to_string();
    category.parent = parent.map(str::to_string);
    category
}

#[test]
fn positions_follow_the_bridged_book_order_with_chapter_paths() {
    let mut opener = note("opener");
    opener.prior = Some(PriorEdge::starts_category("kitchen"));
    let mut removed = note("removed");
    removed.prior = follows(&opener);
    let mut successor = note("successor");
    successor.prior = follows(&removed);
    let mut later = note("later");
    later.prior = Some(PriorEdge::starts_category("zz"));
    let unsorted = note("unsorted");

    let index = BookPositionIndex::build(
        vec![
            opener.clone(),
            successor.clone(),
            later.clone(),
            unsorted.clone(),
        ],
        std::slice::from_ref(&removed),
        vec![
            category("house", "The House", None),
            category("kitchen", "Kitchen", Some("house")),
            category("zz", "Last Chapter", None),
        ],
        |_| false,
    );

    let opener_position = index.position_of(opener.id.ulid()).unwrap();
    assert_eq!(opener_position.chapter_path, vec!["The House", "Kitchen"]);
    assert_eq!(opener_position.ordinal, 0);
    let successor_position = index.position_of(successor.id.ulid()).unwrap();
    assert_eq!(
        successor_position.chapter_path,
        vec!["The House", "Kitchen"],
        "the successor of a removed note keeps its chapter"
    );
    assert_eq!(successor_position.ordinal, 1);
    assert_eq!(index.position_of(later.id.ulid()).unwrap().ordinal, 2);
    assert!(index.position_of(unsorted.id.ulid()).is_none());
    assert!(index.position_of(removed.id.ulid()).is_none());
}

#[test]
fn hidden_categories_are_left_out_of_chapter_paths() {
    let mut opener = note("opener");
    opener.prior = Some(PriorEdge::starts_category("secret"));
    let index = BookPositionIndex::build(
        vec![opener.clone()],
        &[],
        vec![
            category("house", "The House", None),
            category("secret", "Secret Room", Some("house")),
        ],
        |name| name == "secret",
    );
    assert_eq!(
        index.position_of(opener.id.ulid()).unwrap().chapter_path,
        vec!["The House"]
    );
}

#[test]
fn a_long_chain_gets_positions_without_overflowing_the_stack() {
    let mut previous = note("first");
    previous.prior = Some(PriorEdge::starts_category("long"));
    let mut notes = vec![previous.clone()];
    for index in 0..10_000 {
        let mut next = note(&format!("n{index}"));
        next.prior = follows(&previous);
        notes.push(next.clone());
        previous = next;
    }
    let last_ulid = previous.id.ulid().to_string();
    let index = BookPositionIndex::build(notes, &[], vec![Category::new("long")], |_| false);
    assert_eq!(index.len(), 10_001);
    assert_eq!(index.position_of(&last_ulid).unwrap().ordinal, 10_000);
}
