//! Links between notes: the one place that builds and parses them.
//!
//! A link is stored in the note body as ordinary markdown, `[Title](syllepsis://note/<id>)`, with
//! an optional `#<heading-slug>` naming a heading inside the target. Older notes mention notes as
//! `@<id>` instead; those legacy mentions still count as links ([`outgoing`]) and render as
//! titled links ([`display`]).
//!
//! Links always resolve on the id's **ulid tail**, lowercased ([`reference`]), never the cosmetic
//! slug, so a link written before the target was renamed still finds it.
//!
//! The frontend mirrors [`url`] and [`heading_slug`] in `frontend/src/lib/noteLinks.ts`; both
//! sides are tested against `frontend/src/lib/noteLinkTestVectors.json`, so a rule change here
//! must change the mirror and the vectors with it.

pub mod display;
pub mod heading_slug;
pub mod outgoing;
pub mod reference;
pub mod url;

pub use display::{link_note_references_for_display, NoteLinkDisplayTarget};
pub use heading_slug::{heading_slug, HeadingSlugAllocator};
pub use outgoing::linked_note_ulids;
pub use reference::{note_reference_lookup_id, note_reference_ulid};
pub use url::{
    bare_note_link_urls_in_text, build_note_link_url, escape_note_link_text, note_link_markdown,
    parse_note_link_url, ulid_tail, ParsedNoteLink, NOTE_LINK_URL_PREFIX,
};

#[cfg(test)]
mod shared_vector_tests;
