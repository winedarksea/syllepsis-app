//! Keep note titles out of log lines.
//!
//! Note ids (and therefore note filenames, sidecar names, and sync paths) embed a slug of the
//! note's title: `note-<title-slug>-<ulid>`. Logs persist to disk and leave the device via
//! "Export logs", so any info+ log field carrying an id or path goes through
//! [`redact_note_slugs`], which keeps the type prefix and ulid (still enough to correlate log
//! lines with a note) and drops the slug.
//!
//! Hand-written ids may hold spaces, dots, and unicode in the slug (`NoteId::parse` only rejects
//! path-hostile ids), so the slug cannot be found by its alphabet. Instead the redaction anchors
//! on the ulid tail, which is unambiguous, and removes everything back to the id's type prefix.

use crate::id::{is_valid_ulid, ULID_LEN};
use crate::model::ObjectType;

/// What replaces a title slug, so a reader can see something was removed.
pub const REDACTED_SLUG_MARKER: &str = "*";

/// Characters a note id can never contain (`NoteId::parse` rejects path separators and colons),
/// so the text before an id's ulid never reaches past one of them.
const ID_BOUNDARY_CHARACTERS: &[char] = &['/', '\\', ':', '\n'];

/// Type prefixes a redacted id keeps. A segment without one is redacted whole, so an id with an
/// unknown prefix still never shows its slug.
const KNOWN_TYPE_PREFIXES: [ObjectType; 5] = [
    ObjectType::Note,
    ObjectType::Commentary,
    ObjectType::Table,
    ObjectType::Picture,
    ObjectType::Drawing,
];

/// Replace the title slug of every note id in `text` with [`REDACTED_SLUG_MARKER`].
///
/// For each `-<ulid>` tail, the slug is everything between the first known `<type>-` in the
/// preceding segment (back to the previous ulid or an [`ID_BOUNDARY_CHARACTERS`] character) and
/// the tail. When the segment has no known prefix, the whole segment is redacted. Erring
/// toward over-redaction is deliberate: losing a few message words beats leaking a title.
pub fn redact_note_slugs(text: &str) -> String {
    let mut redacted = String::with_capacity(text.len());
    let mut copied_up_to = 0;
    let mut previous_ulid_end = 0;
    for ulid_start in ulid_tail_starts(text) {
        let dash = ulid_start - 1;
        let segment_start = text[previous_ulid_end..dash]
            .rfind(ID_BOUNDARY_CHARACTERS)
            .map(|offset| previous_ulid_end + offset + 1)
            .unwrap_or(previous_ulid_end);
        // A prefix ending at `dash` is a slugless id (`note-<ulid>`): nothing to redact.
        let slug_start = first_type_prefix_end(text, segment_start, dash)
            .unwrap_or(segment_start)
            .min(dash);
        redacted.push_str(&text[copied_up_to..slug_start]);
        if slug_start < dash {
            redacted.push_str(REDACTED_SLUG_MARKER);
        }
        copied_up_to = dash;
        previous_ulid_end = ulid_start + ULID_LEN;
    }
    redacted.push_str(&text[copied_up_to..]);
    redacted
}

/// [`redact_note_slugs`] over any displayable value (ids, `Path::display()`, errors whose
/// messages embed ids or paths), for `field = %loggable(&value)` in tracing calls.
pub fn loggable(value: impl std::fmt::Display) -> String {
    redact_note_slugs(&value.to_string())
}

/// The file name of `path` with its slug redacted. For absolute paths inside a book: the
/// directories above it include the book folder, which is named after the notebook.
pub fn loggable_file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| redact_note_slugs(&name.to_string_lossy()))
        .unwrap_or_default()
}

fn is_ulid_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

/// Byte offsets of every ulid that follows a `-` and ends at a non-ulid character.
fn ulid_tail_starts(text: &str) -> Vec<usize> {
    let bytes = text.as_bytes();
    let mut starts = Vec::new();
    let mut index = 1;
    while index + ULID_LEN <= bytes.len() {
        let candidate = &bytes[index..index + ULID_LEN];
        let ends_at_boundary = bytes
            .get(index + ULID_LEN)
            .is_none_or(|next| !is_ulid_byte(*next));
        // Every candidate byte is ASCII, so these offsets are char boundaries.
        if bytes[index - 1] == b'-'
            && ends_at_boundary
            && candidate.iter().all(|byte| is_ulid_byte(*byte))
            && is_valid_ulid(&text[index..index + ULID_LEN])
        {
            starts.push(index);
            index += ULID_LEN + 1;
        } else {
            index += 1;
        }
    }
    starts
}

/// End (just past the `-`) of the first `<known type>-` in `text[segment_start..dash]` that
/// starts a word.
fn first_type_prefix_end(text: &str, segment_start: usize, dash: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    (segment_start..dash).find_map(|position| {
        let starts_word = position == segment_start || !bytes[position - 1].is_ascii_alphanumeric();
        if !starts_word {
            return None;
        }
        KNOWN_TYPE_PREFIXES.iter().find_map(|object_type| {
            let prefix = object_type.id_prefix().as_bytes();
            let prefix_end = position + prefix.len();
            (prefix_end <= dash
                && bytes[position..].starts_with(prefix)
                && bytes[prefix_end] == b'-')
                .then_some(prefix_end + 1)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One character short of a ulid, so the word is not a note id.
    const TOO_SHORT_ULID: &str = "01hzx3k6q9w8e7r5t4y2v1g0p";

    fn valid_ulid() -> String {
        crate::id::NoteId::generate("note", "x").ulid().to_string()
    }

    #[test]
    fn redact_note_slugs_drops_the_title_slug_from_paths() {
        let ulid = valid_ulid();
        let path = format!("notes/note-my-secret-diary-entry-{ulid}.md");
        let redacted = redact_note_slugs(&path);
        assert_eq!(redacted, format!("notes/note-*-{ulid}.md"));
        assert!(!redacted.contains("secret"));
    }

    #[test]
    fn redact_note_slugs_handles_several_ids_and_keeps_other_text() {
        let ulid = valid_ulid();
        let text = format!("merge note-alpha-{ulid} into table-beta-plan-{ulid}: Not Found");
        assert_eq!(
            redact_note_slugs(&text),
            format!("merge note-*-{ulid} into table-*-{ulid}: Not Found")
        );
    }

    #[test]
    fn redact_note_slugs_leaves_slugless_ids_and_non_ids_alone() {
        let ulid = valid_ulid();
        let slugless = format!("note-{ulid}");
        assert_eq!(redact_note_slugs(&slugless), slugless);
        assert_eq!(redact_note_slugs("_config.yaml"), "_config.yaml");
        // An invalid ulid tail is not an id.
        let not_an_id = format!("note-title-{TOO_SHORT_ULID}");
        assert_eq!(redact_note_slugs(&not_an_id), not_an_id);
    }

    #[test]
    fn redact_note_slugs_handles_a_token_that_starts_with_a_hyphenated_word() {
        let ulid = valid_ulid();
        let text = format!("ID-note-secret-diary-{ulid}");
        let redacted = redact_note_slugs(&text);
        assert_eq!(redacted, format!("ID-note-*-{ulid}"));
        assert!(!redacted.contains("secret"));
    }

    #[test]
    fn redact_note_slugs_redacts_hand_written_slugs_with_spaces_dots_and_unicode() {
        let ulid = valid_ulid();
        let text = format!("cannot read note-my note v1.2 café-{ulid}.md");
        let redacted = redact_note_slugs(&text);
        assert_eq!(redacted, format!("cannot read note-*-{ulid}.md"));
        assert!(!redacted.contains("v1.2") && !redacted.contains("café"));
    }

    #[test]
    fn redact_note_slugs_redacts_the_whole_segment_when_the_type_prefix_is_unknown() {
        let ulid = valid_ulid();
        let text = format!("notes/journal-private plans-{ulid}.md");
        assert_eq!(redact_note_slugs(&text), format!("notes/*-{ulid}.md"));
    }
}
