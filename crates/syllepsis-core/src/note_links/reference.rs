//! The one rule for which note a written reference names, shared by backlinks, the Read / Book
//! View display pass and link clicks (`resolve_note_link`), so all three agree on every link.
//!
//! A reference is a link's `<id>` or a legacy mention's token. It names the note whose ulid is the
//! reference's last `-` segment, lowercased: a full id (`note-slug-<ulid>`, any slug, any ulid
//! case) or a bare `<ulid>`. Storage and merge redirects key on the ulid alone, so nothing else in
//! the reference matters.

use crate::id::{is_valid_ulid, NoteId};

use super::url::ulid_tail;

/// Type prefix of the lookup id built from a reference. Lookups key on the ulid, so the prefix
/// only has to make the id parse; callers that show or open the note use the stored note's id.
const REFERENCE_LOOKUP_TYPE_PREFIX: &str = "note";

/// The lowercase ulid `note_ref` names, or `None` when it names no note (`@alice`, a typo).
pub fn note_reference_ulid(note_ref: &str) -> Option<String> {
    let lowercase_ulid = ulid_tail(note_ref).to_ascii_lowercase();
    is_valid_ulid(&lowercase_ulid).then_some(lowercase_ulid)
}

/// An id that finds the note `note_ref` names in the store and the merge redirects.
pub fn note_reference_lookup_id(note_ref: &str) -> Option<NoteId> {
    note_reference_ulid(note_ref)
        .map(|ulid| NoteId::with_ulid(REFERENCE_LOOKUP_TYPE_PREFIX, "", &ulid))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOWERCASE_ULID: &str = "01jh5k3q2x9y8w7v6t5s4r3q2p";

    #[test]
    fn full_ids_bare_ulids_and_uppercase_ulids_name_the_same_note() {
        for note_ref in [
            "note-trial-14-01jh5k3q2x9y8w7v6t5s4r3q2p",
            "note-old-slug-01JH5K3Q2X9Y8W7V6T5S4R3Q2P",
            "01jh5k3q2x9y8w7v6t5s4r3q2p",
            "01JH5K3Q2X9Y8W7V6T5S4R3Q2P",
        ] {
            assert_eq!(
                note_reference_ulid(note_ref).as_deref(),
                Some(LOWERCASE_ULID),
                "{note_ref}"
            );
            let lookup_id = note_reference_lookup_id(note_ref).unwrap();
            assert_eq!(lookup_id.ulid(), LOWERCASE_ULID);
        }
    }

    #[test]
    fn tokens_without_a_ulid_name_no_note() {
        for note_ref in [
            "alice",
            "note-alice",
            "",
            "note-x-01jh5k3q2x9y8w7v6t5s4r3q2",
        ] {
            assert_eq!(note_reference_ulid(note_ref), None, "{note_ref}");
        }
    }
}
