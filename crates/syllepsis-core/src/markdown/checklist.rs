//! Checklist progress of a note body: how many of its `- [ ]` items are done.
//!
//! Items use the shared checkbox vocabulary ([`status_from_checkbox_marker`]), so `[/]`, `[?]`
//! and `[>]` count as open work alongside `[ ]`. Cancelled items (`[-]`) are dropped work, not
//! outstanding work, so they count toward neither side: a list whose only open item was cancelled
//! reads as finished. Items inside code (fenced, indented or inline) are examples, not tasks, and
//! items inside a `%%comment%%` are not part of the visible note.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::dialect::{
    blank_comments, mask_clozes, mask_code_regions_and_indented_code, MASKED_CLOZE_PREVIEW_TEXT,
};
use crate::model::metadata::status_from_checkbox_marker;
use crate::model::NoteStatus;

/// A list item opening with a one-character checkbox: `- [x] `, `* [ ] `, `+ [/] `, `1. [?] `.
/// Leading `>` markers allow items quoted in a blockquote. The marker capture is any single
/// character so an unknown marker is recognised as "not a task" rather than misparsed.
static CHECKLIST_ITEM_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\s>]*(?:[-*+]|\d+[.)])\s+\[(.)\](?:\s|$)").expect("checklist item regex")
});

/// Done and counted items of a body's checklist. `total` excludes cancelled items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ChecklistProgress {
    pub done: u32,
    pub total: u32,
}

impl ChecklistProgress {
    /// Whether the body has any counted checklist item.
    pub fn has_items(&self) -> bool {
        self.total > 0
    }
}

/// Longest `next_open_item` sent to a list row, which shows one line of it.
pub const NEXT_OPEN_ITEM_MAX_CHARS: usize = 120;

/// What a list row says about a note's checklist, from its whole body (a row's own body is a cut
/// preview, which cannot establish progress).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct ChecklistSummary {
    pub done: u32,
    /// Counted items; cancelled ones are left out (see [`ChecklistProgress`]).
    pub total: u32,
    /// Text of the first open item that has any, without `%%comments%%` and with
    /// `||cloze||` answers masked, cut to [`NEXT_OPEN_ITEM_MAX_CHARS`] characters.
    #[cfg_attr(feature = "ts-bindings", ts(optional = nullable))]
    pub next_open_item: Option<String>,
}

impl ChecklistSummary {
    pub fn progress(&self) -> ChecklistProgress {
        ChecklistProgress {
            done: self.done,
            total: self.total,
        }
    }
}

/// One checklist item outside code: its status and its text after the checkbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    pub status: NoteStatus,
    /// As written, `%%comments%%` on the item's own line included.
    pub text: String,
}

impl ChecklistItem {
    /// Still to do: neither finished nor dropped.
    pub fn is_open(&self) -> bool {
        !matches!(self.status, NoteStatus::Done | NoteStatus::Cancelled)
    }
}

/// A checklist item and where its one-character checkbox marker sits in the body, so one item can
/// be ticked without re-rendering the text around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocatedChecklistItem {
    pub item: ChecklistItem,
    pub marker_range: Range<usize>,
    /// The item's text for a preview: without comments, cloze answers masked. Masked here, on the
    /// whole text, because a cut can lose the closing `||` and leave the answer readable.
    visible_text: String,
}

/// Every checklist item in `body` outside code and comments, in document order.
pub fn checklist_items(body: &str) -> Vec<ChecklistItem> {
    located_checklist_items(body)
        .into_iter()
        .map(|located| located.item)
        .collect()
}

/// [`checklist_items`] with each item's marker position.
pub fn located_checklist_items(body: &str) -> Vec<LocatedChecklistItem> {
    // Masking parses the whole body as markdown, and list scans ask this of every note while few
    // have a checklist. It only ever hides items, so a body with no item line has none masked.
    if !body.lines().any(|line| CHECKLIST_ITEM_RE.is_match(line)) {
        return Vec::new();
    }
    // Comments go first, as in rendering, so a fence inside one opens no code block.
    let visible_body = blank_comments(body);
    let masked_body = mask_code_regions_and_indented_code(&visible_body);
    let mut items = Vec::new();
    let mut line_start = 0;
    // Both steps keep newlines, so the lines pair up. A blanked comment keeps its length, and a
    // matched item prefix holds no masked character (the mask is not whitespace), so positions in
    // the prefix are the same in all three.
    let visible_lines = visible_body.split_inclusive('\n');
    for ((masked_line, visible_line), original_line) in masked_body
        .lines()
        .zip(visible_lines)
        .zip(body.split_inclusive('\n'))
    {
        if let Some(located) =
            located_item_in_line(masked_line, visible_line, original_line, line_start)
        {
            items.push(located);
        }
        line_start += original_line.len();
    }
    items
}

fn located_item_in_line(
    masked_line: &str,
    visible_line: &str,
    original_line: &str,
    line_start: usize,
) -> Option<LocatedChecklistItem> {
    let captures = CHECKLIST_ITEM_RE.captures(masked_line)?;
    let marker = captures.get(1)?;
    let status = status_from_checkbox_marker(marker.as_str())?;
    let text_start = captures.get(0)?.end();
    let text = original_line
        .get(text_start..)
        .unwrap_or_default()
        .trim()
        .to_string();
    let visible_words: Vec<&str> = visible_line
        .get(text_start..)
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    Some(LocatedChecklistItem {
        item: ChecklistItem { status, text },
        marker_range: line_start + marker.start()..line_start + marker.end(),
        visible_text: mask_clozes(&visible_words.join(" "), MASKED_CLOZE_PREVIEW_TEXT),
    })
}

/// `body`'s checklist for a list row, or `None` when it has no counted item.
pub fn checklist_summary(body: &str) -> Option<ChecklistSummary> {
    let items = located_checklist_items(body);
    let progress = progress_of(items.iter().map(|located| &located.item));
    progress.has_items().then(|| ChecklistSummary {
        done: progress.done,
        total: progress.total,
        next_open_item: items
            .iter()
            .find(|located| located.item.is_open() && !located.visible_text.is_empty())
            .map(|located| {
                located
                    .visible_text
                    .chars()
                    .take(NEXT_OPEN_ITEM_MAX_CHARS)
                    .collect()
            }),
    })
}

/// Done / counted checklist items in `body`. See the module docs for what counts.
pub fn checklist_progress(body: &str) -> ChecklistProgress {
    progress_of(&checklist_items(body))
}

fn progress_of<'item>(items: impl IntoIterator<Item = &'item ChecklistItem>) -> ChecklistProgress {
    let mut progress = ChecklistProgress::default();
    for item in items {
        match item.status {
            NoteStatus::Cancelled => {}
            NoteStatus::Done => {
                progress.done += 1;
                progress.total += 1;
            }
            _ => progress.total += 1,
        }
    }
    progress
}

#[cfg(test)]
mod tests {
    use super::*;

    fn progress(done: u32, total: u32) -> ChecklistProgress {
        ChecklistProgress { done, total }
    }

    #[test]
    fn checklist_progress_counts_done_and_open_items_and_skips_cancelled() {
        let body = "Plan\n- [x] buy wood\n- [ ] cut\n* [/] sand\n1. [?] stain colour\n\
                    - [>] varnish\n- [-] paint\n";
        assert_eq!(checklist_progress(body), progress(1, 5));
    }

    #[test]
    fn checklist_progress_ignores_fenced_code_and_inline_code() {
        let body = "- [x] real\n```md\n- [ ] example in a fence\n- [x] another\n```\n\
                    `- [ ] inline example`\n~~~\n- [ ] tilde fence\n~~~\n- [ ] run `cargo test`\n";
        assert_eq!(checklist_progress(body), progress(1, 2));
    }

    /// Same bodies and expectations as `checklistProgress.test.ts` ("comments").
    #[test]
    fn items_inside_comments_are_not_counted_and_comment_text_is_never_the_next_item() {
        let multi_line = "%%\n- [ ] private\n- [x] old\n%%\n- [x] done\n- [ ] report\n";
        assert_eq!(checklist_progress(multi_line), progress(1, 2));
        let next_item = |body: &str| checklist_summary(body).unwrap().next_open_item;
        assert_eq!(next_item(multi_line).as_deref(), Some("report"));
        let inline = "- [ ] %%only a comment%%\n- [ ] call %%é, about pay%% lab\n";
        assert_eq!(checklist_progress(inline), progress(0, 2));
        assert_eq!(next_item(inline).as_deref(), Some("call lab"));
        let comment_starting_in_an_item = "- [ ] call %%ask\n- [ ] about pay%%\n- [ ] write\n";
        assert_eq!(
            checklist_progress(comment_starting_in_an_item),
            progress(0, 2)
        );
        assert_eq!(
            next_item(comment_starting_in_an_item).as_deref(),
            Some("call")
        );
        let fence_in_a_comment = "%%\n```\n%%\n- [ ] real\n";
        assert_eq!(checklist_progress(fence_in_a_comment), progress(0, 1));
        assert_eq!(
            checklist_progress("- [ ] 50%% off\n- [ ] open\n"),
            progress(0, 2)
        );
    }

    /// Same bodies and expectations as `checklistProgress.test.ts` ("next open item").
    #[test]
    fn the_next_item_is_masked_before_it_is_cut() {
        let answer = "secret ".repeat(40);
        let body = format!("- [ ] Recall ||c1::{answer}|hint|| and %%{answer}%% go on\n");
        assert_eq!(
            checklist_summary(&body).unwrap().next_open_item.as_deref(),
            Some("Recall … and go on")
        );
        // Ticks and follow-ups still get the text as written.
        assert!(checklist_items(&body)[0].text.contains(&answer));
    }

    /// Same bodies and expectations as `checklistProgress.test.ts` ("indented code").
    #[test]
    fn checklist_progress_ignores_indented_code_but_not_nested_items() {
        let code_after_a_paragraph =
            "Example:\n\n    - [ ] sample\n    - [x] other\n\n- [ ] real\n";
        assert_eq!(checklist_progress(code_after_a_paragraph), progress(0, 1));
        let code_in_an_item = "- [ ] parent\n\n      - [ ] sample\n\n    - [x] nested\n";
        assert_eq!(checklist_progress(code_in_an_item), progress(1, 2));
        let deep_nesting = "- [ ] a\n    - [ ] b\n        - [x] c\n\n        - [ ] d\n";
        assert_eq!(checklist_progress(deep_nesting), progress(1, 4));
        let tab_nesting = "1. [ ] a\n\t- [ ] b\n\n\t\t- [x] c\n";
        assert_eq!(checklist_progress(tab_nesting), progress(1, 3));
        let paragraph_continuation = "Text\n    - [ ] continues the paragraph\n";
        assert_eq!(checklist_progress(paragraph_continuation), progress(0, 1));
    }

    #[test]
    fn checklist_progress_reads_nested_quoted_and_uppercase_items() {
        let body = "- [ ] parent\n  - [X] child\n> - [x] quoted\n";
        assert_eq!(checklist_progress(body), progress(2, 3));
    }

    #[test]
    fn checklist_progress_ignores_non_items() {
        let body = "[x] not a list item\n- [!] unknown marker\n- [] empty\n-[x] no space\n\
                    - [ x] wide\nplain [ ] text\n";
        assert_eq!(checklist_progress(body), progress(0, 0));
        assert!(!checklist_progress(body).has_items());
    }

    #[test]
    fn checklist_items_keep_item_text_from_the_original_body() {
        let items = checklist_items("- [ ] run `cargo test` now\n- [x]\n");
        assert_eq!(
            items,
            vec![
                ChecklistItem {
                    status: NoteStatus::Open,
                    text: "run `cargo test` now".to_string()
                },
                ChecklistItem {
                    status: NoteStatus::Done,
                    text: String::new()
                },
            ]
        );
    }
    #[test]
    fn located_items_point_at_their_own_marker_past_crlf_wide_text_and_code() {
        let body = "Préambule `é`\r\n- [ ] call\r\n```\r\n- [ ] sample\r\n```\r\n> 1. [x] call";
        let markers: Vec<&str> = located_checklist_items(body)
            .into_iter()
            .map(|located| &body[located.marker_range])
            .collect();
        assert_eq!(markers, vec![" ", "x"]);
        assert_eq!(located_checklist_items(body)[0].item.text, "call");
    }

    /// Same bodies and expectations as `checklistProgress.test.ts` ("next open item").
    #[test]
    fn checklist_summary_names_the_first_open_item_that_has_text() {
        let body = "Plan\n- [x] measure\n- [-] dropped\n- [ ] \n- [/] run `sweep`\n- [ ] report\n";
        assert_eq!(
            checklist_summary(body),
            Some(ChecklistSummary {
                done: 1,
                total: 4,
                next_open_item: Some("run `sweep`".to_string()),
            })
        );
        assert_eq!(
            checklist_summary("- [x] all done\n")
                .unwrap()
                .next_open_item,
            None
        );
        assert_eq!(checklist_summary("- [-] only dropped work\n"), None);
        assert_eq!(checklist_summary("```\n- [ ] in code\n```\n"), None);
        assert_eq!(checklist_summary("No list, [x] only brackets.\n"), None);
    }

    #[test]
    fn checklist_summary_cuts_a_long_next_item_on_a_character() {
        let summary = checklist_summary(&format!("- [ ] {}\n", "é".repeat(500))).unwrap();
        assert_eq!(
            summary.next_open_item.unwrap().chars().count(),
            NEXT_OPEN_ITEM_MAX_CHARS
        );
    }
}
