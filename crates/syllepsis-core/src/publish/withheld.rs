//! The publish-withheld set: which notes and categories must stay off the public site and out
//! of a git publish (privacy-security.md "publish exclusion").
//!
//! Withholding is transitive along the *containment* structure of the book, not along every edge:
//! - a category is withheld if it, or any ancestor via `parent`, is `exclude_from_publish`
//!   (a subsection is part of its chapter);
//! - a note is withheld if it is `exclude_from_publish`, PIN-locked, tagged with a withheld
//!   category, or positioned inside a withheld category's section (its prior chain reaches a
//!   withheld category), since everything under an excluded chapter is that chapter's content.
//!
//! A note that merely *follows* an individually excluded note is **not** withheld: the excluded
//! note is a hole in the chain, and the renderer bridges its successors to the nearest kept
//! predecessor ([`crate::sort::tree::bridge_priors_over_removed_notes`]). Withholding successors
//! would silently drop unrelated public text; leaving them dangling would move them to the end.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::id::NoteId;
use crate::model::{Category, Note, ObjectType, PriorRef};

/// Notes and categories withheld from the publish. Commentary is never part of the book view and
/// is not listed here; callers that ship files decide separately what to do with it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishWithheldSet {
    pub note_ids: HashSet<NoteId>,
    /// Category names withheld, including descendants of excluded categories.
    pub category_names: BTreeSet<String>,
}

impl PublishWithheldSet {
    pub fn withholds_note(&self, note: &Note) -> bool {
        self.note_ids.contains(&note.id)
    }

    pub fn withholds_category(&self, name: &str) -> bool {
        self.category_names.contains(name)
    }
}

/// Compute the withheld set from every note (any lifecycle state) and every category of a book.
/// Pass all notes, not just active ones: a section's position is resolved through archived or
/// trashed notes too, so archiving a chapter's opener doesn't release the chapter's content.
pub fn compute_publish_withheld_set(notes: &[Note], categories: &[Category]) -> PublishWithheldSet {
    let category_names = withheld_category_names(categories);
    let section_of = section_category_by_ulid(notes);

    let note_ids = notes
        .iter()
        .filter(|note| note.object_type != ObjectType::Commentary)
        .filter(|note| {
            note.metadata.lifecycle.exclude_from_publish
                || note.is_pin_locked()
                || note.categories.iter().any(|c| category_names.contains(c))
                || section_of
                    .get(note.id.ulid())
                    .and_then(Option::as_ref)
                    .is_some_and(|section| category_names.contains(section))
        })
        .map(|note| note.id.clone())
        .collect();

    PublishWithheldSet {
        note_ids,
        category_names,
    }
}

/// Every category that is publish-excluded itself or has a publish-excluded ancestor.
fn withheld_category_names(categories: &[Category]) -> BTreeSet<String> {
    let by_name: HashMap<&str, &Category> =
        categories.iter().map(|c| (c.name.as_str(), c)).collect();
    categories
        .iter()
        .filter(|category| {
            let mut visited: HashSet<&str> = HashSet::new();
            let mut current = Some(*category);
            while let Some(cat) = current {
                if cat.exclude_from_publish {
                    return true;
                }
                if !visited.insert(cat.name.as_str()) {
                    return false; // parent cycle
                }
                current = cat.parent.as_deref().and_then(|p| by_name.get(p).copied());
            }
            false
        })
        .map(|c| c.name.clone())
        .collect()
}

/// For each note (by ulid), the category whose section it sits in: follow prior edges through
/// notes until a category target. `None` for unsorted notes, chains ending at a missing note, and
/// cycles. Memoized so a long chain costs O(n) overall rather than O(n²).
fn section_category_by_ulid(notes: &[Note]) -> HashMap<String, Option<String>> {
    let by_ulid: HashMap<&str, &Note> = notes.iter().map(|n| (n.id.ulid(), n)).collect();
    let mut resolved: HashMap<String, Option<String>> = HashMap::new();

    for note in notes {
        let mut path: Vec<&str> = Vec::new();
        let mut on_path: HashSet<&str> = HashSet::new();
        let mut current = Some(note);
        let section = loop {
            let Some(here) = current else {
                break None; // chain ends at a missing note
            };
            let ulid = here.id.ulid();
            if let Some(known) = resolved.get(ulid) {
                break known.clone();
            }
            if !on_path.insert(ulid) {
                break None; // cycle
            }
            path.push(ulid);
            match here.prior.as_ref().map(|edge| &edge.target) {
                None => break None,
                Some(PriorRef::Category(name)) => break Some(name.clone()),
                Some(PriorRef::Note(parent)) => current = by_ulid.get(parent.ulid()).copied(),
            }
        };
        for ulid in path {
            resolved.insert(ulid.to_string(), section.clone());
        }
    }
    resolved
}

#[cfg(test)]
#[path = "tests_withheld.rs"]
mod tests;
