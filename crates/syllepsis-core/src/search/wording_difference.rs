//! What differs between two notes that mostly say the same: the words, not how many.
//!
//! "92% similar" does not tell a writer whether one note says 10° and the other 20°. Here the two
//! texts are aligned word by word and every place where they part is reported, with changed numbers
//! told apart from changed wording. Lexical only, so it makes no claim that the notes contradict
//! each other: that is the writer's judgment.
//!
//! `own` may be a short note repeated inside a much longer `other`, so `other`'s text before and
//! after the aligned stretch is never a difference. Work is bounded by [`MAX_ALIGNED_OWN_WORDS`].

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::search::overlap::PassageRange;

/// Words of `own` that are aligned (about two pages); a longer note is compared by its start.
const MAX_ALIGNED_OWN_WORDS: usize = 600;
/// Words of `other` read past the length of `own`, so added text does not push the rest out.
const ALIGNMENT_SLACK_WORDS: usize = 80;
/// Consecutive shared words that place `own` inside a longer `other`.
const ANCHOR_WORDS: usize = 3;
/// Below this share of aligned words the texts are too far apart for a word difference to mean
/// anything (a near-duplicate by topic, say).
const MINIMUM_ALIGNED_WORD_SHARE: f32 = 0.4;
/// Words of the longer text scanned for the shorter one standing whole inside it. The scan
/// compares up to [`MAX_ALIGNED_OWN_WORDS`] words at each position, so the two bounds cap it at
/// about twelve million word comparisons; past either, the texts are compared by their aligned
/// start, as a long note already is.
const MAX_CONTAINMENT_SCAN_WORDS: usize = 20_000;
/// Differences reported; past this the two texts are simply different.
const MAX_REPORTED_DIFFERENCES: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub enum WordingRelation {
    /// The same words in the same order; only markup, case or punctuation may differ.
    SameText,
    /// All of one note's words stand together inside the other.
    ContainedText,
    /// At least one number differs between otherwise aligned words.
    DifferentValues,
    /// Anything else that overlaps.
    SimilarWording,
}

/// One place where two aligned texts part. Either side may be empty (words only the other has).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct WordingDifference {
    pub own_text: String,
    pub other_text: String,
    /// Byte ranges into the two bodies; empty ranges for an empty side.
    pub own_range: PassageRange,
    pub other_range: PassageRange,
    /// Both sides hold a number, and not the same ones.
    pub is_value: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct WordingComparison {
    pub relation: WordingRelation,
    /// In reading order; empty when nothing differs or the texts could not be aligned.
    pub differences: Vec<WordingDifference>,
}

impl WordingComparison {
    /// The difference worth naming on one line: the first changed number, else the first change
    /// that replaces words, else the first added or dropped ones.
    pub fn most_telling_difference(&self) -> Option<&WordingDifference> {
        let replaces = |difference: &&WordingDifference| {
            !difference.own_text.is_empty() && !difference.other_text.is_empty()
        };
        self.differences
            .iter()
            .find(|difference| difference.is_value)
            .or_else(|| self.differences.iter().find(replaces))
            .or_else(|| self.differences.first())
    }

    /// The same comparison seen from the other note.
    fn flipped(mut self) -> Self {
        for difference in &mut self.differences {
            std::mem::swap(&mut difference.own_text, &mut difference.other_text);
            std::mem::swap(&mut difference.own_range, &mut difference.other_range);
        }
        self
    }
}

/// Two texts a writer is holding side by side (a found passage and the draft), compared like two
/// notes, with what the alignment bound left out said rather than passed over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct TextWordingComparison {
    pub comparison: WordingComparison,
    /// Set when the shorter text has more words than are aligned: only its first this-many words
    /// were compared, so nothing after them is marked even where it differs.
    pub compared_first_words_only: Option<u32>,
}

/// [`compare_wording`] for two texts that are not stored notes (the caller holds both, so there
/// is no lock to check here). The bound on aligned words is reported, not silent.
pub fn compare_text_wording(own_text: &str, other_text: &str) -> TextWordingComparison {
    let shorter_text_words = words_of(own_text).len().min(words_of(other_text).len());
    TextWordingComparison {
        comparison: compare_wording(own_text, other_text),
        compared_first_words_only: (shorter_text_words > MAX_ALIGNED_OWN_WORDS)
            .then(|| u32::try_from(MAX_ALIGNED_OWN_WORDS).unwrap_or(u32::MAX)),
    }
}

struct Word {
    /// What is compared: lower case, without the punctuation and markup around it.
    key: String,
    start: usize,
    end: usize,
}

/// Compare two bodies. The shorter one is placed inside the longer, whichever way round they come.
pub fn compare_wording(own_body: &str, other_body: &str) -> WordingComparison {
    let own_words = words_of(own_body);
    let other_words = words_of(other_body);
    if own_words.len() <= other_words.len() {
        compare_words(own_body, &own_words, other_body, &other_words)
    } else {
        compare_words(other_body, &other_words, own_body, &own_words).flipped()
    }
}

fn compare_words(
    own_body: &str,
    own: &[Word],
    other_body: &str,
    other: &[Word],
) -> WordingComparison {
    if !own.is_empty() {
        let same = |own: &[Word], other: &[Word]| {
            own.iter()
                .zip(other)
                .all(|(left, right)| left.key == right.key)
        };
        if own.len() == other.len() && same(own, other) {
            return without_differences(WordingRelation::SameText);
        }
        let containment_is_bounded =
            own.len() <= MAX_ALIGNED_OWN_WORDS && other.len() <= MAX_CONTAINMENT_SCAN_WORDS;
        if containment_is_bounded && other.windows(own.len()).any(|stretch| same(own, stretch)) {
            return without_differences(WordingRelation::ContainedText);
        }
    }
    let own = &own[..own.len().min(MAX_ALIGNED_OWN_WORDS)];
    let Some(window) = stretch_holding(own, other) else {
        return without_differences(WordingRelation::SimilarWording);
    };
    let aligned = aligned_pairs(own, window);
    if (aligned.len() as f32) < own.len() as f32 * MINIMUM_ALIGNED_WORD_SHARE {
        return without_differences(WordingRelation::SimilarWording);
    }
    let differences = differences_between(own_body, own, other_body, window, &aligned);
    let relation = if differences.iter().any(|difference| difference.is_value) {
        WordingRelation::DifferentValues
    } else {
        WordingRelation::SimilarWording
    };
    WordingComparison {
        relation,
        differences,
    }
}

fn without_differences(relation: WordingRelation) -> WordingComparison {
    WordingComparison {
        relation,
        differences: Vec::new(),
    }
}

/// Signs and units that are part of a value: "-5", "10°" and "10%" are not "5" and "10".
fn is_value_sign(character: char) -> bool {
    "+-−±°%€$£".contains(character)
}

fn words_of(body: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, character) in body
        .char_indices()
        .chain(std::iter::once((body.len(), ' ')))
    {
        match (start, character.is_whitespace()) {
            (None, false) => start = Some(index),
            (Some(word_start), true) => {
                words.extend(trimmed_word(body, word_start, index));
                start = None;
            }
            _ => {}
        }
    }
    words
}

/// The word without surrounding punctuation and markup; `None` when that is all it is ("-", "##").
fn trimmed_word(body: &str, start: usize, end: usize) -> Option<Word> {
    let raw = &body[start..end];
    if !raw.contains(char::is_alphanumeric) {
        return None;
    }
    let surrounds = |character: char| !character.is_alphanumeric() && !is_value_sign(character);
    let without_start = raw.trim_start_matches(surrounds);
    let start = end - without_start.len();
    let trimmed = without_start.trim_end_matches(surrounds);
    Some(Word {
        key: trimmed.to_lowercase(),
        start,
        end: start + trimmed.len(),
    })
}

/// The part of `other` to align `own` with: all of it when it is hardly longer, else the stretch
/// around the first few words both share.
fn stretch_holding<'words>(own: &[Word], other: &'words [Word]) -> Option<&'words [Word]> {
    let window_length = own.len() + ALIGNMENT_SLACK_WORDS;
    if other.len() <= window_length {
        return Some(other);
    }
    let anchor_of =
        |words: &[Word]| -> Vec<String> { words.iter().map(|word| word.key.clone()).collect() };
    let mut first_position: HashMap<Vec<String>, usize> = HashMap::new();
    for (position, words) in other.windows(ANCHOR_WORDS).enumerate() {
        first_position.entry(anchor_of(words)).or_insert(position);
    }
    own.windows(ANCHOR_WORDS)
        .enumerate()
        .find_map(|(offset, words)| {
            let position = *first_position.get(&anchor_of(words))?;
            let start = position.saturating_sub(offset + ALIGNMENT_SLACK_WORDS / 2);
            let end = (start + window_length + ALIGNMENT_SLACK_WORDS / 2).min(other.len());
            Some(&other[start..end])
        })
}

/// Index pairs of the longest common subsequence of words, ascending on both sides.
fn aligned_pairs(own: &[Word], other: &[Word]) -> Vec<(usize, usize)> {
    let width = other.len() + 1;
    // lengths[row * width + column]: the longest common subsequence of the two remainders.
    let mut lengths = vec![0u16; (own.len() + 1) * width];
    for row in (0..own.len()).rev() {
        for column in (0..other.len()).rev() {
            lengths[row * width + column] = if own[row].key == other[column].key {
                lengths[(row + 1) * width + column + 1] + 1
            } else {
                lengths[(row + 1) * width + column].max(lengths[row * width + column + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut row, mut column) = (0, 0);
    while row < own.len() && column < other.len() {
        if own[row].key == other[column].key {
            pairs.push((row, column));
            row += 1;
            column += 1;
        } else if lengths[(row + 1) * width + column] >= lengths[row * width + column + 1] {
            row += 1;
        } else {
            column += 1;
        }
    }
    pairs
}

fn differences_between(
    own_body: &str,
    own: &[Word],
    other_body: &str,
    other: &[Word],
    aligned: &[(usize, usize)],
) -> Vec<WordingDifference> {
    let (Some(&(first_own, first_other)), Some(&(last_own, last_other))) =
        (aligned.first(), aligned.last())
    else {
        return Vec::new();
    };
    // Before and after the aligned stretch `other` may simply hold more text, so only as many of
    // its words as `own` has there stand against them.
    let before = (
        0..first_own,
        first_other.saturating_sub(first_own)..first_other,
    );
    let own_after = own.len() - last_own - 1;
    let after = (
        last_own + 1..own.len(),
        last_other + 1..(last_other + 1 + own_after).min(other.len()),
    );
    let between = aligned.windows(2).map(|pair| {
        let ((own_left, other_left), (own_right, other_right)) = (pair[0], pair[1]);
        (own_left + 1..own_right, other_left + 1..other_right)
    });
    std::iter::once(before)
        .chain(between)
        .chain(std::iter::once(after))
        .filter(|(own_words, other_words)| !own_words.is_empty() || !other_words.is_empty())
        .take(MAX_REPORTED_DIFFERENCES)
        .map(|(own_words, other_words)| {
            let own_range = byte_range(own, own_words);
            let other_range = byte_range(other, other_words);
            let own_text = single_line(own_body, own_range);
            let other_text = single_line(other_body, other_range);
            WordingDifference {
                is_value: holds_different_numbers(&own_text, &other_text),
                own_text,
                other_text,
                own_range,
                other_range,
            }
        })
        .collect()
}

fn byte_range(words: &[Word], indexes: std::ops::Range<usize>) -> PassageRange {
    let byte = |offset: usize| u32::try_from(offset).unwrap_or(u32::MAX);
    if indexes.is_empty() {
        // Where the missing words would stand: after the word before them.
        let at = byte(
            indexes
                .start
                .checked_sub(1)
                .map_or(0, |index| words[index].end),
        );
        return PassageRange {
            byte_start: at,
            byte_end: at,
        };
    }
    PassageRange {
        byte_start: byte(words[indexes.start].start),
        byte_end: byte(words[indexes.end - 1].end),
    }
}

fn single_line(body: &str, range: PassageRange) -> String {
    body[range.byte_start as usize..range.byte_end as usize]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn holds_different_numbers(own_text: &str, other_text: &str) -> bool {
    let numbers_of = |text: &str| -> Vec<String> {
        text.split_whitespace()
            .filter(|word| word.contains(|character: char| character.is_numeric()))
            .map(str::to_lowercase)
            .collect()
    };
    let own_numbers = numbers_of(own_text);
    let other_numbers = numbers_of(other_text);
    !own_numbers.is_empty() && !other_numbers.is_empty() && own_numbers != other_numbers
}

#[cfg(test)]
#[path = "wording_difference_tests.rs"]
mod tests;
