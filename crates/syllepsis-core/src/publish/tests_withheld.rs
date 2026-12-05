use super::*;
use crate::model::{PriorEdge, PriorKind};

fn note(title: &str, prior: Option<PriorEdge>, cats: &[&str]) -> Note {
    let mut n = Note::new(ObjectType::Note, title, "syllepsis_001");
    n.prior = prior;
    n.categories = cats.iter().map(|c| c.to_string()).collect();
    n
}

fn category(name: &str, parent: Option<&str>, excluded: bool) -> Category {
    let mut c = Category::new(name);
    c.parent = parent.map(str::to_string);
    c.exclude_from_publish = excluded;
    c
}

#[test]
fn descendants_of_excluded_category_are_withheld() {
    let categories = vec![
        category("secret", None, true),
        category("sub", Some("secret"), false),
        category("subsub", Some("sub"), false),
        category("public", None, false),
    ];
    let set = compute_publish_withheld_set(&[], &categories);
    assert!(set.withholds_category("secret"));
    assert!(set.withholds_category("sub"));
    assert!(set.withholds_category("subsub"));
    assert!(!set.withholds_category("public"));
}

#[test]
fn category_parent_cycle_terminates() {
    let categories = vec![
        category("a", Some("b"), false),
        category("b", Some("a"), false),
    ];
    let set = compute_publish_withheld_set(&[], &categories);
    assert!(set.category_names.is_empty());
}

#[test]
fn notes_positioned_inside_withheld_section_are_withheld_even_untagged() {
    let categories = vec![
        category("secret", None, true),
        category("sub", Some("secret"), false),
    ];
    let opener = note("opener", Some(PriorEdge::starts_category("sub")), &[]);
    let follower = note(
        "follower",
        Some(PriorEdge::follows(
            opener.id.clone(),
            PriorKind::NewParagraph,
        )),
        &[],
    );
    let tagged_elsewhere = note("tagged", None, &["sub"]);
    let set = compute_publish_withheld_set(
        &[opener.clone(), follower.clone(), tagged_elsewhere.clone()],
        &categories,
    );
    assert!(set.withholds_note(&opener));
    assert!(set.withholds_note(&follower));
    assert!(set.withholds_note(&tagged_elsewhere));
}

#[test]
fn successor_of_individually_excluded_note_is_not_withheld() {
    let categories = vec![category("public", None, false)];
    let mut excluded = note("excluded", Some(PriorEdge::starts_category("public")), &[]);
    excluded.metadata.lifecycle.exclude_from_publish = true;
    let successor = note(
        "successor",
        Some(PriorEdge::follows(
            excluded.id.clone(),
            PriorKind::NewParagraph,
        )),
        &[],
    );
    let set = compute_publish_withheld_set(&[excluded.clone(), successor.clone()], &categories);
    assert!(set.withholds_note(&excluded));
    assert!(!set.withholds_note(&successor));
}

#[test]
fn prior_cycle_does_not_hang_or_withhold() {
    let mut a = note("a", None, &[]);
    let mut b = note("b", None, &[]);
    a.prior = Some(PriorEdge::follows(b.id.clone(), PriorKind::NewParagraph));
    b.prior = Some(PriorEdge::follows(a.id.clone(), PriorKind::NewParagraph));
    let set = compute_publish_withheld_set(&[a, b], &[category("x", None, true)]);
    assert!(set.note_ids.is_empty());
}
