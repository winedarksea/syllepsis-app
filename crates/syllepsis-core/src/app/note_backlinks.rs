//! "Linked from": the notes whose bodies link to a note, each with the sentence that links.
//!
//! What counts as a backlink to note T:
//! - a `syllepsis://note/<id>` link or a legacy `@<id>` mention
//!   ([`crate::note_links::linked_note_ulids`]) naming T, or naming a note that was merged into T
//!   (the link now leads to T), under any slug;
//! - only from notes the default views show (category hiding included), so a hidden, archived or
//!   trashed note never surfaces here;
//! - never from a PIN-locked note (its body is ciphertext) or from T itself.

use std::collections::HashSet;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

use crate::app::merge_redirects::merge_redirect_aliases;
use crate::app::note_link_targets::note_link_label;
use crate::app::search::category_privacy_flags;
use crate::error::CoreResult;
use crate::id::NoteId;
use crate::markdown::dialect::{mask_clozes, strip_comments};
use crate::model::NoteVisibility;
use crate::note_links::outgoing::legacy_mentions_in_text;
use crate::note_links::{linked_note_ulids, note_reference_ulid, parse_note_link_url};
use crate::storage::{Book, NoteStore};

/// Characters of excerpt kept before the linking reference, so the reader sees what leads up to
/// it.
const BACKLINK_EXCERPT_CHARS_BEFORE_REFERENCE: usize = 60;
/// Total characters an excerpt may hold (ellipses not counted).
const BACKLINK_EXCERPT_MAX_CHARS: usize = 160;
const EXCERPT_ELLIPSIS: &str = "…";
/// What a `||cloze||` span shows as in an excerpt: the answer stays hidden, as it does in Read.
const EXCERPT_MASKED_CLOZE_TEXT: &str = "…";

/// One note that links to the asked-for note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct NoteBacklink {
    pub note_id: String,
    /// The linking note's title, or its untitled label ([`note_link_label`]).
    pub title: String,
    /// Plain text of the block holding the first link, cut around it; links show their text,
    /// mentions of the target show its title, clozes are masked and `%%comments%%` dropped.
    pub excerpt: String,
}

/// The notes linking to `note_id`, ordered by title (case-insensitive), then id.
pub fn note_backlinks(book: &Book, note_id: &str) -> CoreResult<Vec<NoteBacklink>> {
    let target_id = NoteId::parse(note_id)?;
    let target_ulid = target_id.ulid().to_ascii_lowercase();
    let all_notes = book.store.read_all_notes()?;
    let category_privacy = category_privacy_flags(book)?;

    // Links to a note merged into the target now lead to the target, so they count too.
    let mut ulids_leading_to_target: HashSet<String> = merge_redirect_aliases(book, &all_notes)?
        .into_iter()
        .filter(|(_, final_ulid)| final_ulid.eq_ignore_ascii_case(&target_ulid))
        .map(|(merged_ulid, _)| merged_ulid.to_ascii_lowercase())
        .collect();
    ulids_leading_to_target.insert(target_ulid.clone());
    let target_label = all_notes
        .iter()
        .find(|note| note.id.ulid().eq_ignore_ascii_case(&target_ulid))
        .map(note_link_label);

    let mut backlinks: Vec<NoteBacklink> = all_notes
        .iter()
        .filter(|note| !note.id.ulid().eq_ignore_ascii_case(&target_ulid))
        .filter(|note| !note.is_pin_locked())
        .filter(|note| category_privacy.note_matches_visibility(note, NoteVisibility::Active))
        .filter(|note| {
            linked_note_ulids(&note.body)
                .iter()
                .any(|linked_ulid| ulids_leading_to_target.contains(linked_ulid))
        })
        .map(|note| NoteBacklink {
            note_id: note.id.as_str().to_string(),
            title: note_link_label(note),
            excerpt: backlink_excerpt(
                &note.body,
                &ulids_leading_to_target,
                target_label.as_deref(),
            ),
        })
        .collect();
    backlinks.sort_by(|left, right| {
        left.title
            .to_lowercase()
            .cmp(&right.title.to_lowercase())
            .then_with(|| left.note_id.cmp(&right.note_id))
    });
    Ok(backlinks)
}

/// Plain text of one top-level block, with the char offset of the first reference to the target.
#[derive(Default)]
struct BlockText {
    plain_text: String,
    first_reference_char_offset: Option<usize>,
}

/// The excerpt for the first block of `body` that references the target. Empty when no prose
/// block does (e.g. the only reference is in a table cell the parser reports differently, or
/// inside a cloze, which the excerpt masks).
fn backlink_excerpt(
    body: &str,
    ulids_leading_to_target: &HashSet<String>,
    target_label: Option<&str>,
) -> String {
    let leads_to_target = |note_ref: &str| {
        note_reference_ulid(note_ref)
            .is_some_and(|linked_ulid| ulids_leading_to_target.contains(&linked_ulid))
    };
    // Read hides comments and cloze answers; an excerpt shown in another note must too.
    let visible_body = mask_clozes(&strip_comments(body), EXCERPT_MASKED_CLOZE_TEXT);
    let mut block = BlockText::default();
    let mut block_depth = 0usize;
    let mut code_block_depth = 0usize;
    // Mentions inside a link's text are not references (see `linked_note_ulids`): kept as text.
    let mut link_depth = 0usize;
    for event in Parser::new_ext(&visible_body, Options::all()) {
        match &event {
            Event::Start(Tag::CodeBlock(_)) => code_block_depth += 1,
            Event::End(TagEnd::CodeBlock) => code_block_depth = code_block_depth.saturating_sub(1),
            Event::Start(Tag::Link { dest_url, .. }) => {
                link_depth += 1;
                if parse_note_link_url(dest_url)
                    .is_some_and(|parsed| leads_to_target(parsed.note_ref))
                {
                    mark_reference(&mut block);
                }
            }
            Event::End(TagEnd::Link) => link_depth = link_depth.saturating_sub(1),
            Event::Text(text) if code_block_depth == 0 && link_depth == 0 => {
                push_text_with_mentions(&mut block, text, &leads_to_target, target_label)
            }
            Event::Text(text) if code_block_depth == 0 => block.plain_text.push_str(text),
            Event::Code(text) => block.plain_text.push_str(text),
            Event::SoftBreak | Event::HardBreak => block.plain_text.push(' '),
            _ => {}
        }
        match event {
            Event::Start(_) => block_depth += 1,
            Event::End(_) => {
                block_depth = block_depth.saturating_sub(1);
                if block_depth == 0 {
                    if let Some(reference_offset) = block.first_reference_char_offset {
                        return excerpt_around(&block.plain_text, reference_offset);
                    }
                    block = BlockText::default();
                }
            }
            _ => {}
        }
    }
    String::new()
}

fn mark_reference(block: &mut BlockText) {
    if block.first_reference_char_offset.is_none() {
        block.first_reference_char_offset = Some(block.plain_text.chars().count());
    }
}

/// Append prose text, swapping each mention of the target for its title.
fn push_text_with_mentions(
    block: &mut BlockText,
    text: &str,
    leads_to_target: &dyn Fn(&str) -> bool,
    target_label: Option<&str>,
) {
    let mut copied_up_to = 0;
    for mention in legacy_mentions_in_text(text) {
        if !leads_to_target(&mention.note_ref) {
            continue;
        }
        block
            .plain_text
            .push_str(&text[copied_up_to..mention.span.start]);
        mark_reference(block);
        match target_label {
            Some(label) => block.plain_text.push_str(label),
            None => block.plain_text.push_str(&text[mention.span.clone()]),
        }
        copied_up_to = mention.span.end;
    }
    block.plain_text.push_str(&text[copied_up_to..]);
}

/// At most [`BACKLINK_EXCERPT_MAX_CHARS`] of `plain_text`, starting a little before the reference,
/// whitespace collapsed, with an ellipsis on each side that was cut.
fn excerpt_around(plain_text: &str, reference_char_offset: usize) -> String {
    let characters: Vec<char> = plain_text.chars().collect();
    let window_start = reference_char_offset
        .saturating_sub(BACKLINK_EXCERPT_CHARS_BEFORE_REFERENCE)
        .min(characters.len().saturating_sub(BACKLINK_EXCERPT_MAX_CHARS));
    let window_end = (window_start + BACKLINK_EXCERPT_MAX_CHARS).min(characters.len());
    let window: String = characters[window_start..window_end].iter().collect();
    let collapsed = window.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut excerpt = String::new();
    if window_start > 0 {
        excerpt.push_str(EXCERPT_ELLIPSIS);
    }
    excerpt.push_str(&collapsed);
    if window_end < characters.len() {
        excerpt.push_str(EXCERPT_ELLIPSIS);
    }
    excerpt
}

#[cfg(test)]
#[path = "note_backlinks_tests.rs"]
mod tests;
