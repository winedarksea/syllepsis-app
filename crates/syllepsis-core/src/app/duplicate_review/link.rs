//! The review queue's Link action and the "already linked" filter. A link is an ordinary
//! `syllepsis://note/<id>` markdown link in the body, so it renders, publishes and follows merge
//! redirects like any link the user typed.

use super::{link_direction, read_reviewable_pair_for_action};
use crate::app::commands::update_note;
use crate::app::dto::NoteDto;
use crate::app::publish::publish_withheld_set;
use crate::error::CoreResult;
use crate::model::Note;
use crate::note_links::{note_link_markdown, NOTE_LINK_URL_PREFIX};
use crate::storage::Book;

const SEE_ALSO_PREFIX: &str = "See also: ";
const UNTITLED_LINK_TEXT: &str = "(untitled)";

/// Append `See also: [<to title>](syllepsis://note/<to id>)` to `from_id`'s body through
/// [`update_note`] (the editor's save path: CRDT reconcile against the stored body, privacy purge,
/// pack-modified marking). Both notes must pass the review queue's gate, so a PIN-locked or
/// otherwise withheld note is never linked into or from (it answers as not found). A note that
/// already links to the other is returned unchanged.
///
/// When `to_id` is withheld from publish and `from_id` is not, the link is written the other way
/// (into `to_id`, pointing at `from_id`): otherwise the publish would show the withheld note's
/// title and id inside a published page. The returned note is the one actually written.
pub fn link_duplicate_pair(book: &Book, from_id: &str, to_id: &str) -> CoreResult<NoteDto> {
    let (preferred_from, preferred_to) = read_reviewable_pair_for_action(book, from_id, to_id)?;
    let publish_withheld = publish_withheld_set(book, "link duplicates")?;
    let (from, to) = link_direction(&publish_withheld, &preferred_from, &preferred_to);
    if body_links_to(&from.body, to) {
        return Ok(NoteDto::from_note(from));
    }
    let mut edit = NoteDto::from_note(from);
    edit.body = body_with_see_also_link(&from.body, to);
    // The stored body is the baseline, so a save racing this one merges rather than being lost.
    edit.baseline_body = Some(from.body.clone());
    update_note(book, edit)
}

fn body_with_see_also_link(body: &str, to: &Note) -> String {
    let link_text = if to.title.trim().is_empty() {
        UNTITLED_LINK_TEXT
    } else {
        to.title.as_str()
    };
    let link_line = format!(
        "{SEE_ALSO_PREFIX}{}",
        note_link_markdown(link_text, to.id.as_str(), None)
    );
    let kept_body = body.trim_end();
    if kept_body.is_empty() {
        format!("{link_line}\n")
    } else {
        format!("{kept_body}\n\n{link_line}\n")
    }
}

/// Whether either note's body links to the other (keyed on the ulid, so a link with a stale slug
/// counts).
pub(super) fn notes_link_each_other(a_note: &Note, b_note: &Note) -> bool {
    body_links_to(&a_note.body, b_note) || body_links_to(&b_note.body, a_note)
}

fn body_links_to(body: &str, target: &Note) -> bool {
    let target_ulid = target.id.ulid();
    let mut rest = body;
    while let Some(start) = rest.find(NOTE_LINK_URL_PREFIX) {
        let after_scheme = &rest[start + NOTE_LINK_URL_PREFIX.len()..];
        let id_length = after_scheme
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(after_scheme.len());
        let linked_id = &after_scheme[..id_length];
        let linked_ulid = linked_id.rsplit('-').next().unwrap_or(linked_id);
        if linked_ulid.eq_ignore_ascii_case(target_ulid) {
            return true;
        }
        rest = &after_scheme[id_length..];
    }
    false
}
