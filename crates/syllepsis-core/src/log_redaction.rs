//! Keep note titles out of log lines.
//!
//! Note ids (and therefore note filenames, sidecar names, and sync paths) embed a slug of the
//! note's title: `note-<title-slug>-<ulid>`. Logs persist to disk and leave the device via
//! "Export logs", so any info+ log field carrying an id or path goes through
//! [`redact_note_slugs`], which keeps the type prefix and ulid (still enough to correlate log
//! lines with a note) and drops the slug.

use crate::id::is_valid_ulid;

/// What replaces a title slug, so a reader can see something was removed.
pub const REDACTED_SLUG_MARKER: &str = "*";

/// Replace the title slug of every note-id-shaped word in `text` with
/// [`REDACTED_SLUG_MARKER`]; everything else is kept verbatim.
///
/// A word is a maximal run of `[a-z0-9-]` (the slug/ulid alphabet), so ids inside paths,
/// filenames with extensions, and error messages are all found.
pub fn redact_note_slugs(text: &str) -> String {
    let mut redacted = String::with_capacity(text.len());
    let mut word_start: Option<usize> = None;
    for (index, character) in text.char_indices() {
        let in_id_alphabet =
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-';
        match (in_id_alphabet, word_start) {
            (true, None) => word_start = Some(index),
            (false, Some(start)) => {
                push_word_with_slug_redacted(&mut redacted, &text[start..index]);
                word_start = None;
                redacted.push(character);
            }
            (false, None) => redacted.push(character),
            (true, Some(_)) => {}
        }
    }
    if let Some(start) = word_start {
        push_word_with_slug_redacted(&mut redacted, &text[start..]);
    }
    redacted
}

/// [`redact_note_slugs`] over any displayable value (ids, `Path::display()`, errors whose
/// messages embed ids or paths), for `field = %loggable(&value)` in tracing calls.
pub fn loggable(value: impl std::fmt::Display) -> String {
    redact_note_slugs(&value.to_string())
}

fn push_word_with_slug_redacted(output: &mut String, word: &str) {
    let parts = word.split_once('-').and_then(|(type_prefix, rest)| {
        rest.rsplit_once('-')
            .map(|(slug, ulid)| (type_prefix, slug, ulid))
    });
    match parts {
        Some((type_prefix, slug, ulid))
            if !type_prefix.is_empty() && !slug.is_empty() && is_valid_ulid(ulid) =>
        {
            output.push_str(type_prefix);
            output.push('-');
            output.push_str(REDACTED_SLUG_MARKER);
            output.push('-');
            output.push_str(ulid);
        }
        _ => output.push_str(word),
    }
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
}
