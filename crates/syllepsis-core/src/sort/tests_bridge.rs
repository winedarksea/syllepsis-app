use super::*;
use crate::model::{ObjectType, PriorEdge};

fn note(title: &str) -> Note {
    Note::new(ObjectType::Note, title, "syllepsis_001")
}

fn follows(prior: &Note, kind: PriorKind) -> Option<PriorEdge> {
    Some(PriorEdge::follows(prior.id.clone(), kind))
}

#[test]
fn successor_of_removed_mid_chain_note_stays_in_its_chapter() {
    let mut a = note("a");
    a.prior = Some(PriorEdge::starts_category("aaa"));
    let mut removed = note("removed");
    removed.prior = follows(&a, PriorKind::NewParagraph);
    let mut c = note("c");
    c.prior = follows(&removed, PriorKind::BulletPoint);
    let mut later = note("later");
    later.prior = Some(PriorEdge::starts_category("zzz"));

    let mut kept = vec![a.clone(), c.clone(), later];
    bridge_priors_over_removed_notes(&mut kept, std::slice::from_ref(&removed));
    let bridged = kept.iter().find(|n| n.id == c.id).unwrap();
    let edge = bridged.prior.as_ref().unwrap();
    assert_eq!(edge.target, PriorRef::Note(a.id.clone()));
    assert_eq!(
        edge.kind,
        PriorKind::BulletPoint,
        "successor keeps its own join kind"
    );

    let tree = build(kept, vec![Category::new("aaa"), Category::new("zzz")]);
    assert!(
        tree.branches.is_empty(),
        "nothing should fall to the end of the book"
    );
    assert_eq!(tree.roots[0].notes[0].children[0].note.id, c.id);
}

#[test]
fn bridges_over_consecutive_removed_notes_up_to_a_category() {
    let mut r1 = note("r1");
    r1.prior = Some(PriorEdge::starts_category("aaa"));
    let mut r2 = note("r2");
    r2.prior = follows(&r1, PriorKind::NewParagraph);
    let mut c = note("c");
    c.prior = follows(&r2, PriorKind::NewParagraph);

    let mut kept = vec![c];
    bridge_priors_over_removed_notes(&mut kept, &[r1, r2]);
    assert_eq!(
        kept[0].prior.as_ref().unwrap().target,
        PriorRef::Category("aaa".into())
    );
}

#[test]
fn unsorted_or_cyclic_removed_chain_leaves_successor_unchanged() {
    let unsorted_removed = note("unsorted");
    let mut c = note("c");
    c.prior = follows(&unsorted_removed, PriorKind::NewParagraph);
    let mut x = note("x");
    let mut y = note("y");
    x.prior = follows(&y, PriorKind::NewParagraph);
    y.prior = follows(&x, PriorKind::NewParagraph);
    let mut d = note("d");
    d.prior = follows(&x, PriorKind::NewParagraph);

    let mut kept = vec![c.clone(), d.clone()];
    bridge_priors_over_removed_notes(&mut kept, &[unsorted_removed.clone(), x.clone(), y]);
    assert_eq!(kept[0].prior, c.prior);
    assert_eq!(kept[1].prior, d.prior);
}
