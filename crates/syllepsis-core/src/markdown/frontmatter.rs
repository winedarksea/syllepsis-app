//! Reading and writing a note as one markdown file: YAML frontmatter (the [`Note`] fields)
//! delimited by `---`, followed by the body.
//!
//! The body is *not* part of the serde struct (it is `#[serde(skip)]` on [`Note`]); this
//! module is the single place that splits a file into frontmatter + body and stitches them
//! back together, so the rest of the crate works with a fully-formed [`Note`].

use serde::Serialize;

use crate::error::{CoreError, CoreResult};
use crate::model::Note;

/// Delimiter line that opens and closes YAML frontmatter.
const FENCE: &str = "---";

/// Serialize a note to its on-disk markdown representation (`---` frontmatter + body).
pub fn serialize_note(note: &Note) -> CoreResult<String> {
    serialize_frontmatter_document(note, &note.body)
}

/// Stitch any frontmatter struct and a markdown body into one file: the shared writer for notes,
/// categories and `_book.md`, so each keeps the body a user wrote below its frontmatter. An empty
/// body writes the frontmatter-only form (`---\n{yaml}---\n`).
pub fn serialize_frontmatter_document<T: Serialize>(
    frontmatter: &T,
    body: &str,
) -> CoreResult<String> {
    let yaml = serde_yaml::to_string(frontmatter)?;
    let mut out = String::with_capacity(yaml.len() + body.len() + 16);
    out.push_str(FENCE);
    out.push('\n');
    out.push_str(&yaml);
    if !yaml.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(FENCE);
    out.push('\n');
    if !body.is_empty() {
        // Always terminate, even when the body already ends in '\n': `split_frontmatter` drops
        // exactly one final line break, so this keeps a body's own trailing newlines lossless.
        out.push_str(body);
        out.push('\n');
    }
    Ok(out)
}

/// Parse a full markdown file into a [`Note`], attaching the body after the frontmatter.
pub fn parse_note(content: &str) -> CoreResult<Note> {
    let (frontmatter, body) = split_frontmatter(content).ok_or_else(|| {
        CoreError::parse("note file", "missing or unterminated `---` frontmatter")
    })?;
    let mut note: Note = serde_yaml::from_str(&frontmatter)?;
    // Single migration boundary: fan a legacy `private: true` flag out to the three capability
    // flags so every downstream feature (search, publish, views, sync) sees expanded state.
    note.metadata.lifecycle.normalize();
    note.body = body;
    Ok(note)
}

/// Split a file into `(frontmatter_yaml, body)`. Returns `None` if the file does not open
/// with a `---` fence or the fence is never closed. Line-based so it tolerates `\r\n`; the file's
/// final line break is a file terminator, not body text (see `serialize_note`).
///
/// The closing fence must start at column 0: serde_yaml writes multi-line strings as indented
/// block scalars, so an indented `---` (a summary or commentary `base_body` containing a
/// horizontal rule) is YAML content and must not end the frontmatter early.
pub fn split_frontmatter(content: &str) -> Option<(String, String)> {
    // Strip a UTF-8 BOM that some external editors prepend.
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = content.lines();
    if lines.next()?.trim() != FENCE {
        return None;
    }

    let mut frontmatter = String::new();
    let mut closed = false;
    let mut body_lines: Vec<&str> = Vec::new();
    for line in lines {
        if !closed && line.trim_end() == FENCE {
            closed = true;
            continue;
        }
        if closed {
            body_lines.push(line);
        } else {
            frontmatter.push_str(line);
            frontmatter.push('\n');
        }
    }
    if !closed {
        return None;
    }
    Some((frontmatter, body_lines.join("\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ObjectType, PriorEdge};

    #[test]
    fn round_trips_a_note_with_body() {
        let mut note = Note::new(ObjectType::Note, "Energy basics", "syllepsis_001");
        note.summary = "Insulation first.".into();
        note.body = "Reduce loads before sizing equipment.\n\nThen optimize.".into();
        note.categories = vec!["energy".into()];
        note.prior = Some(PriorEdge::starts_category("energy"));

        let serialized = serialize_note(&note).unwrap();
        assert!(serialized.starts_with("---\n"));
        let parsed = parse_note(&serialized).unwrap();

        assert_eq!(parsed.id, note.id);
        assert_eq!(parsed.title, note.title);
        assert_eq!(parsed.summary, note.summary);
        assert_eq!(parsed.body, note.body);
        assert_eq!(parsed.categories, note.categories);
        assert_eq!(parsed.prior, note.prior);
    }

    #[test]
    fn body_trailing_newlines_round_trip_exactly() {
        for body in ["", "line", "line\n", "line\n\n", "a\n\nb\n", "\n", "\n\n"] {
            let mut note = Note::new(ObjectType::Note, "t", "syllepsis_001");
            note.body = body.into();
            let serialized = serialize_note(&note).unwrap();
            assert!(
                serialized.ends_with('\n'),
                "{body:?}: file must end in a newline"
            );
            assert_eq!(parse_note(&serialized).unwrap().body, body, "{body:?}");
        }
    }

    #[test]
    fn externally_written_files_parse_as_before() {
        // Editors that end the file with or without a final newline give the same body.
        assert_eq!(
            split_frontmatter("---\nid: x\n---\nbody\n").unwrap().1,
            "body"
        );
        assert_eq!(
            split_frontmatter("---\nid: x\n---\nbody").unwrap().1,
            "body"
        );
        assert_eq!(split_frontmatter("---\nid: x\n---\n").unwrap().1, "");
        assert_eq!(split_frontmatter("---\nid: x\n---").unwrap().1, "");
    }

    #[test]
    fn rejects_file_without_frontmatter() {
        assert!(parse_note("just some text, no fence").is_err());
        assert!(split_frontmatter("no fence here").is_none());
    }

    #[test]
    fn tolerates_bom_and_crlf() {
        let mut note = Note::new(ObjectType::Note, "t", "syllepsis_001");
        note.body = "line".into();
        let serialized = serialize_note(&note).unwrap();
        let crlf = format!("\u{feff}{}", serialized.replace('\n', "\r\n"));
        let parsed = parse_note(&crlf).unwrap();
        assert_eq!(parsed.body, "line");
    }

    #[test]
    fn horizontal_rule_inside_multiline_frontmatter_values_round_trips() {
        let mut note = Note::new(ObjectType::Commentary, "Review", "syllepsis_001");
        note.summary = "Before the rule\n---\nafter the rule".into();
        note.body = "Body intro\n\n---\n\nBody after rule".into();
        note.commentary = Some(crate::model::CommentaryMetadata {
            base_body: Some("Parent intro\n---\nParent after rule\n".into()),
            ..crate::model::CommentaryMetadata::new(
                crate::id::NoteId::parse("note-parent-01hqzzzzzzzzzzzzzzzzzzzzzz").unwrap(),
                crate::model::CommentaryKind::Proposal,
                crate::model::CommentarySource::User,
            )
        });

        let serialized = serialize_note(&note).unwrap();
        let parsed = parse_note(&serialized).unwrap();

        assert_eq!(parsed.summary, note.summary);
        assert_eq!(parsed.body, note.body);
        assert_eq!(
            parsed.commentary.as_ref().unwrap().base_body,
            note.commentary.as_ref().unwrap().base_body
        );
    }

    #[test]
    fn closing_fence_with_trailing_whitespace_is_still_recognised() {
        // Only column 0 is required: an external editor's trailing spaces on the fence still parse.
        assert_eq!(
            split_frontmatter("---\nid: x\n---  \nbody").map(|(_, body)| body),
            Some("body".to_string())
        );
        // An indented `---` is YAML content (a block-scalar line), never the closing fence.
        assert_eq!(
            split_frontmatter("---\nsummary: |-\n  a\n  ---\n  b\n---\nbody"),
            Some((
                "summary: |-\n  a\n  ---\n  b\n".to_string(),
                "body".to_string()
            ))
        );
    }

    #[test]
    fn picture_asset_metadata_round_trips_in_frontmatter() {
        let mut note = Note::new(ObjectType::Picture, "Photo", "syllepsis_001");
        note.asset = Some(crate::model::AssetMetadata {
            uuid: "asset-1".into(),
            media_type: "image/png".into(),
            intrinsic_dimensions: (640, 480),
            original_filename: "photo.png".into(),
        });
        let parsed = parse_note(&serialize_note(&note).unwrap()).unwrap();
        assert_eq!(parsed.asset, note.asset);
    }

    #[test]
    fn pin_lock_encryption_meta_round_trips_in_frontmatter() {
        let mut note = Note::new(ObjectType::Note, "Diary", "syllepsis_001");
        crate::pinlock::encrypt_note(
            &mut note,
            &crate::pinlock::BookKey::new([3u8; 32], "abcd1234".to_string()),
        )
        .unwrap();
        let serialized = serialize_note(&note).unwrap();
        assert!(serialized.contains("encryption:"));
        assert!(serialized.contains("xchacha20poly1305"));

        let parsed = parse_note(&serialized).unwrap();
        assert_eq!(parsed.encryption, note.encryption);
        assert_eq!(parsed.summary, note.summary);
        assert_eq!(parsed.body, note.body);
        assert!(parsed.is_pin_locked());
    }
}
