//! Cutting a note body into passages for per-paragraph embeddings (decision 4).
//!
//! A note's full-note vector blurs a repeated paragraph inside a long chapter into the whole;
//! passage vectors keep each paragraph's meaning sharp enough to detect containment. Passages
//! follow the author's own structure (blank-line paragraphs), sized by [`PassageConfig`]:
//! split when too long, merged when too short or too many. `%%comments%%` are private margin
//! notes, so they are dropped from the embedded text, but every passage keeps its byte range in
//! the *original* body so a match can point at the exact text the author sees.

use std::ops::Range;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::config::{
    PassageConfig, MAX_PASSAGE_WORDS_WITHIN_CONTEXT, MAX_STORED_PASSAGES_PER_NOTE,
};
use crate::embeddings::chunk::chunk_word_ranges;
use crate::markdown::dialect::comment_byte_ranges;

/// One passage: its range in the original body and the comment-free text that is embedded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassageSpan {
    pub byte_start: usize,
    pub byte_end: usize,
    pub text: String,
}

/// The passages of `body`, in order and disjoint, none over
/// [`MAX_PASSAGE_WORDS_WITHIN_CONTEXT`] words. Empty when fewer than two passages result (a single
/// passage would duplicate the full-note vector), and for a body so long (roughly a million
/// words) that even ceiling-sized passages exceed [`MAX_STORED_PASSAGES_PER_NOTE`]: such a note is
/// compared by centroid and lexically only.
pub fn segment_passages(body: &str, cfg: &PassageConfig) -> Vec<PassageSpan> {
    let visible = CommentFreeBody::new(body);
    // Clamped as well as validated: a hand-edited `_config.yaml` is not validated on open.
    let max_words = cfg
        .max_passage_words
        .clamp(1, MAX_PASSAGE_WORDS_WITHIN_CONTEXT);
    let mut units = split_long_units(&visible.text, paragraph_units(&visible.text), max_words);
    units = merge_short_units(units, cfg.min_passage_words);
    units = merge_until_at_most(units, cfg.max_passages_per_note.max(1));
    if units.len() < 2 || units.len() > MAX_STORED_PASSAGES_PER_NOTE {
        return Vec::new();
    }
    units
        .into_iter()
        .map(|unit| PassageSpan {
            byte_start: visible.original_offset(unit.range.start),
            byte_end: visible.original_end_offset(unit.range.end),
            text: visible.text[unit.range].to_string(),
        })
        .collect()
}

/// A run of comment-free text with its word count. Ranges index [`CommentFreeBody::text`].
#[derive(Debug, Clone)]
struct Unit {
    range: Range<usize>,
    words: usize,
}

/// `body` with comment spans removed, plus where each kept segment started in `body`.
struct CommentFreeBody {
    text: String,
    /// `(start in text, start in body)` per kept segment, ascending in both.
    segment_starts: Vec<(usize, usize)>,
}

impl CommentFreeBody {
    fn new(body: &str) -> CommentFreeBody {
        let mut text = String::with_capacity(body.len());
        let mut segment_starts = Vec::new();
        let mut kept_from = 0;
        let comment_ranges = comment_byte_ranges(body);
        for comment in comment_ranges
            .iter()
            .cloned()
            .chain(std::iter::once(body.len()..body.len()))
        {
            if comment.start > kept_from {
                segment_starts.push((text.len(), kept_from));
                text.push_str(&body[kept_from..comment.start]);
            }
            kept_from = comment.end;
        }
        CommentFreeBody {
            text,
            segment_starts,
        }
    }

    /// Body offset of the byte at `offset` in the comment-free text.
    fn original_offset(&self, offset: usize) -> usize {
        let segment = self
            .segment_starts
            .partition_point(|(text_start, _)| *text_start <= offset)
            .saturating_sub(1);
        let (text_start, body_start) = self.segment_starts[segment];
        body_start + (offset - text_start)
    }

    /// Body offset just past a range ending (exclusively) at `end`. Mapped through the range's
    /// last byte, so a comment directly after the passage is not swallowed into it.
    fn original_end_offset(&self, end: usize) -> usize {
        self.original_offset(end - 1) + 1
    }
}

/// Blank-line-separated paragraphs, trimmed of surrounding whitespace.
fn paragraph_units(text: &str) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut paragraph_start: Option<usize> = None;
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let line_is_blank = line.trim().is_empty();
        match (line_is_blank, paragraph_start) {
            (false, None) => paragraph_start = Some(line_start),
            (true, Some(start)) => {
                units.extend(trimmed_unit(text, start..line_start));
                paragraph_start = None;
            }
            _ => {}
        }
        line_start += line.len();
    }
    if let Some(start) = paragraph_start {
        units.extend(trimmed_unit(text, start..text.len()));
    }
    units
}

fn trimmed_unit(text: &str, range: Range<usize>) -> Option<Unit> {
    let slice = &text[range.clone()];
    let leading = slice.len() - slice.trim_start().len();
    let trailing = slice.len() - slice.trim_end().len();
    let trimmed = range.start + leading..range.end - trailing;
    let words = text[trimmed.clone()].split_whitespace().count();
    (words > 0).then_some(Unit {
        range: trimmed,
        words,
    })
}

/// Split each unit over `max_passage_words` into near-equal disjoint pieces. Equal sizing keeps a
/// paragraph just over the limit from leaving a tiny tail that would only be merged back.
fn split_long_units(text: &str, units: Vec<Unit>, max_words: usize) -> Vec<Unit> {
    let mut out = Vec::with_capacity(units.len());
    for unit in units {
        if unit.words <= max_words {
            out.push(unit);
            continue;
        }
        let words = word_byte_ranges(&text[unit.range.clone()], unit.range.start);
        let piece_count = words.len().div_ceil(max_words);
        let piece_words = words.len().div_ceil(piece_count);
        for piece in chunk_word_ranges(words.len(), piece_words, 0) {
            out.push(Unit {
                range: words[piece.start].start..words[piece.end - 1].end,
                words: piece.len(),
            });
        }
    }
    out
}

/// Byte ranges (offset by `base`) of the whitespace-separated words in `slice`.
fn word_byte_ranges(slice: &str, base: usize) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut word_start: Option<usize> = None;
    for (index, ch) in slice.char_indices() {
        match (ch.is_whitespace(), word_start) {
            (false, None) => word_start = Some(index),
            (true, Some(start)) => {
                ranges.push(base + start..base + index);
                word_start = None;
            }
            _ => {}
        }
    }
    if let Some(start) = word_start {
        ranges.push(base + start..base + slice.len());
    }
    ranges
}

/// Merge each unit under `min_words` into the following one; a short final unit joins the one
/// before it. A merge that would pass the context word ceiling is skipped.
fn merge_short_units(units: Vec<Unit>, min_words: usize) -> Vec<Unit> {
    let fits =
        |left: &Unit, right: &Unit| left.words + right.words <= MAX_PASSAGE_WORDS_WITHIN_CONTEXT;
    let mut merged: Vec<Unit> = Vec::with_capacity(units.len());
    for unit in units {
        match merged.last_mut() {
            Some(last) if last.words < min_words && fits(last, &unit) => join_into(last, &unit),
            _ => merged.push(unit),
        }
    }
    let short_tail = merged.len() >= 2
        && merged.last().is_some_and(|last| last.words < min_words)
        && fits(&merged[merged.len() - 2], &merged[merged.len() - 1]);
    if short_tail {
        let last = merged.pop().expect("checked non-empty");
        join_into(merged.last_mut().expect("checked two units"), &last);
    }
    merged
}

/// Merge the adjacent pair with the fewest combined words (leftmost on a tie) until at most
/// `limit` units remain, so evenly sized passages survive and the cap only coarsens the smallest
/// regions. No merge passes the context word ceiling, so a very long note may keep more than
/// `limit`. O(n log n): candidate pairs sit in a min-heap over a linked list of units, and a
/// heap entry made obsolete by an earlier merge is recognized (its sum no longer matches,
/// since word counts only grow) and skipped.
fn merge_until_at_most(units: Vec<Unit>, limit: usize) -> Vec<Unit> {
    let unit_count = units.len();
    if unit_count <= limit {
        return units;
    }
    let mut slots: Vec<Option<Unit>> = units.into_iter().map(Some).collect();
    let mut next: Vec<Option<usize>> = (0..unit_count)
        .map(|index| (index + 1 < unit_count).then_some(index + 1))
        .collect();
    let mut previous: Vec<Option<usize>> =
        (0..unit_count).map(|index| index.checked_sub(1)).collect();
    let words =
        |slots: &[Option<Unit>], index: usize| slots[index].as_ref().map_or(0, |unit| unit.words);
    let mut candidate_pairs = BinaryHeap::new();
    let offer = |heap: &mut BinaryHeap<Reverse<(usize, usize, usize)>>, combined, left, right| {
        if combined <= MAX_PASSAGE_WORDS_WITHIN_CONTEXT {
            heap.push(Reverse((combined, left, right)));
        }
    };
    for left in 0..unit_count - 1 {
        let combined = words(&slots, left) + words(&slots, left + 1);
        offer(&mut candidate_pairs, combined, left, left + 1);
    }
    let mut remaining = unit_count;
    while remaining > limit {
        let Some(Reverse((combined, left, right))) = candidate_pairs.pop() else {
            break;
        };
        let still_adjacent = slots[left].is_some() && next[left] == Some(right);
        if !still_adjacent || words(&slots, left) + words(&slots, right) != combined {
            continue;
        }
        let absorbed = slots[right].take().expect("adjacent unit exists");
        join_into(slots[left].as_mut().expect("checked present"), &absorbed);
        next[left] = next[right];
        if let Some(after) = next[right] {
            previous[after] = Some(left);
        }
        remaining -= 1;
        if let Some(before) = previous[left] {
            let combined = words(&slots, before) + words(&slots, left);
            offer(&mut candidate_pairs, combined, before, left);
        }
        if let Some(after) = next[left] {
            let combined = words(&slots, left) + words(&slots, after);
            offer(&mut candidate_pairs, combined, left, after);
        }
    }
    slots.into_iter().flatten().collect()
}

fn join_into(target: &mut Unit, following: &Unit) {
    target.range.end = following.range.end;
    target.words += following.words;
}

#[cfg(test)]
#[path = "passages_tests.rs"]
mod tests;
