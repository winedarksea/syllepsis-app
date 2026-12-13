//! Checklist progress of a note body: how many of its `- [ ]` items are done.
//!
//! Items use the shared checkbox vocabulary ([`status_from_checkbox_marker`]), so `[/]`, `[?]`
//! and `[>]` count as open work alongside `[ ]`. Cancelled items (`[-]`) are dropped work, not
//! outstanding work, so they count toward neither side: a list whose only open item was cancelled
//! reads as finished. Items inside fenced code or inline code are examples, not tasks.

use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::dialect::mask_code_regions;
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

/// One checklist item outside code: its status and its text after the checkbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    pub status: NoteStatus,
    pub text: String,
}

/// Every checklist item in `body` outside fenced code and inline code, in document order.
pub fn checklist_items(body: &str) -> Vec<ChecklistItem> {
    let masked_body = mask_code_regions(body);
    // Masking keeps newlines, so masked and original lines pair up. A matched item prefix holds
    // no masked character (the mask is not whitespace), so its length is the same in both.
    masked_body
        .lines()
        .zip(body.lines())
        .filter_map(|(masked_line, original_line)| {
            let captures = CHECKLIST_ITEM_RE.captures(masked_line)?;
            let status = status_from_checkbox_marker(captures.get(1)?.as_str())?;
            let item_prefix_len = captures.get(0)?.end();
            Some(ChecklistItem {
                status,
                text: original_line
                    .get(item_prefix_len..)
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
            })
        })
        .collect()
}

/// Done / counted checklist items in `body`. See the module docs for what counts.
pub fn checklist_progress(body: &str) -> ChecklistProgress {
    let mut progress = ChecklistProgress::default();
    for item in checklist_items(body) {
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
}
