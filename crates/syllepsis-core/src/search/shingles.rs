//! [`ShingleIndex`]: the lexical half of overlap detection. Each note body becomes a set of
//! hashed word n-grams ("shingles"); the share of one note's shingles found in another is its
//! lexical containment there. Catches verbatim copies that an embedding of a long note blurs.
//!
//! Only shingles whose hash is divisible by the sample modulus are kept. The choice depends on the
//! shingle alone, so a copied run of text keeps the same sample in both notes and the sampled
//! containment estimates the full one at a fraction of the memory.
//!
//! Notes are keyed by ulid, not corpus index: the cached corpus is re-sorted when notes come and
//! go, while this index is updated in place one note at a time.

use std::collections::{HashMap, HashSet};

use crate::config::OverlapConfig;
use crate::markdown::dialect::strip_comments;

/// How a note body is turned into shingles; taken from [`OverlapConfig`] once so an index never
/// mixes two settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShingleSettings {
    pub words_per_shingle: usize,
    pub sample_modulus: u64,
    pub max_document_frequency: usize,
}

impl ShingleSettings {
    pub fn from_config(cfg: &OverlapConfig) -> ShingleSettings {
        ShingleSettings {
            words_per_shingle: cfg.shingle_words.max(1),
            sample_modulus: cfg.shingle_sample_modulus.max(1),
            max_document_frequency: cfg.shingle_max_document_frequency.max(1),
        }
    }
}

#[derive(Clone)]
pub struct ShingleIndex {
    settings: ShingleSettings,
    /// note ulid -> its sampled shingles, sorted and deduplicated.
    shingles_by_note: HashMap<String, Vec<u64>>,
    /// shingle -> ulids of the notes containing it.
    postings: HashMap<u64, HashSet<String>>,
}

impl ShingleIndex {
    pub fn new(settings: ShingleSettings) -> ShingleIndex {
        ShingleIndex {
            settings,
            shingles_by_note: HashMap::new(),
            postings: HashMap::new(),
        }
    }

    /// Index many notes at once, as `(ulid, body)`.
    pub fn build<'a>(
        settings: ShingleSettings,
        notes: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> ShingleIndex {
        let mut index = ShingleIndex::new(settings);
        for (note_ulid, body) in notes {
            index.upsert_note(note_ulid, body);
        }
        index
    }

    pub fn settings(&self) -> ShingleSettings {
        self.settings
    }

    /// Replace the note's shingles with those of `body`. Returns the shingles whose document
    /// frequency crossed `max_document_frequency` (either way), which changes every holder's
    /// containment scores, not only this note's.
    pub fn upsert_note(&mut self, note_ulid: &str, body: &str) -> Vec<u64> {
        let mut crossed = self.remove_note(note_ulid);
        let shingles = sampled_shingles(body, self.settings);
        let cap = self.settings.max_document_frequency;
        for shingle in &shingles {
            let holders = self.postings.entry(*shingle).or_default();
            holders.insert(note_ulid.to_string());
            if holders.len() == cap + 1 {
                crossed.push(*shingle);
            }
        }
        self.shingles_by_note
            .insert(note_ulid.to_string(), shingles);
        crossed.sort_unstable();
        crossed.dedup();
        crossed
    }

    /// Drop the note's shingles; returns those whose document frequency fell back to the cap.
    pub fn remove_note(&mut self, note_ulid: &str) -> Vec<u64> {
        let mut crossed = Vec::new();
        let Some(shingles) = self.shingles_by_note.remove(note_ulid) else {
            return crossed;
        };
        let cap = self.settings.max_document_frequency;
        for shingle in shingles {
            if let Some(holders) = self.postings.get_mut(&shingle) {
                holders.remove(note_ulid);
                if holders.len() == cap {
                    crossed.push(shingle);
                }
                if holders.is_empty() {
                    self.postings.remove(&shingle);
                }
            }
        }
        crossed
    }

    /// Ulids of the notes holding `shingle`.
    pub fn holders_of(&self, shingle: u64) -> impl Iterator<Item = &str> {
        self.postings
            .get(&shingle)
            .into_iter()
            .flat_map(|holders| holders.iter().map(String::as_str))
    }

    pub fn contains_note(&self, note_ulid: &str) -> bool {
        self.shingles_by_note.contains_key(note_ulid)
    }

    /// The note's shingles that are not boilerplate (found in at most `max_document_frequency`
    /// notes). Both sides of a containment fraction use only these.
    pub fn informative_shingles(&self, note_ulid: &str) -> Vec<u64> {
        self.shingles_by_note
            .get(note_ulid)
            .map(|shingles| {
                shingles
                    .iter()
                    .copied()
                    .filter(|shingle| self.is_informative(*shingle))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// For every other note sharing an informative shingle with `note_ulid`: how many it shares.
    pub fn co_posting_counts(&self, note_ulid: &str) -> HashMap<&str, usize> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let Some(shingles) = self.shingles_by_note.get(note_ulid) else {
            return counts;
        };
        for shingle in shingles {
            let Some(holders) = self.postings.get(shingle) else {
                continue;
            };
            if holders.len() > self.settings.max_document_frequency {
                continue;
            }
            for holder in holders {
                if holder != note_ulid {
                    *counts.entry(holder.as_str()).or_default() += 1;
                }
            }
        }
        counts
    }

    /// Share of `contained_ulid`'s informative shingles also in `container_ulid`, or 0 when the
    /// contained note has fewer than `minimum_sampled_shingles` (too short to judge lexically).
    pub fn containment(
        &self,
        contained_ulid: &str,
        container_ulid: &str,
        minimum_sampled_shingles: usize,
    ) -> f32 {
        let contained = self.informative_shingles(contained_ulid);
        if contained.is_empty() || contained.len() < minimum_sampled_shingles {
            return 0.0;
        }
        let Some(container) = self.shingles_by_note.get(container_ulid) else {
            return 0.0;
        };
        let shared = contained
            .iter()
            .filter(|shingle| container.binary_search(shingle).is_ok())
            .count();
        shared as f32 / contained.len() as f32
    }

    /// For text that is not in the index (a text-import item): each indexed note holding at
    /// least `minimum_shared_shingles` of the text's informative shingles, with the share of them
    /// it holds. Empty when the text has fewer than `minimum_sampled_shingles` informative
    /// shingles, the same "too short to judge" rule as [`containment`](Self::containment).
    /// A shingle absent from the index is informative (it is in no note, so not boilerplate).
    pub fn containment_of_outside_text(
        &self,
        text: &str,
        minimum_sampled_shingles: usize,
        minimum_shared_shingles: usize,
    ) -> Vec<(&str, f32)> {
        let informative: Vec<u64> = sampled_shingles(text, self.settings)
            .into_iter()
            .filter(|shingle| {
                self.postings
                    .get(shingle)
                    .is_none_or(|holders| holders.len() <= self.settings.max_document_frequency)
            })
            .collect();
        if informative.is_empty() || informative.len() < minimum_sampled_shingles {
            return Vec::new();
        }
        let mut shared_counts: HashMap<&str, usize> = HashMap::new();
        for shingle in &informative {
            for holder in self.holders_of(*shingle) {
                *shared_counts.entry(holder).or_default() += 1;
            }
        }
        shared_counts
            .into_iter()
            .filter(|(_, shared)| *shared >= minimum_shared_shingles.max(1))
            .map(|(holder, shared)| (holder, shared as f32 / informative.len() as f32))
            .collect()
    }

    fn is_informative(&self, shingle: u64) -> bool {
        self.postings
            .get(&shingle)
            .is_some_and(|holders| holders.len() <= self.settings.max_document_frequency)
    }
}

/// Sampled shingle hashes of `body`, comments removed, words lowercased and split on anything
/// that is not alphanumeric (so punctuation and Markdown markup do not break a match).
pub fn sampled_shingles(body: &str, settings: ShingleSettings) -> Vec<u64> {
    let visible = strip_comments(body).to_lowercase();
    let words: Vec<&str> = visible
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    if words.len() < settings.words_per_shingle {
        return Vec::new();
    }
    let mut shingles: Vec<u64> = words
        .windows(settings.words_per_shingle)
        .map(shingle_hash)
        .filter(|hash| hash % settings.sample_modulus == 0)
        .collect();
    shingles.sort_unstable();
    shingles.dedup();
    shingles
}

/// FNV-1a over the words with a separator byte: stable across runs and builds (unlike the std
/// hasher), so sampling picks the same shingles every time.
fn shingle_hash(words: &[&str]) -> u64 {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    const WORD_SEPARATOR: u8 = 0x1f;
    let mut hash = FNV_OFFSET_BASIS;
    for word in words {
        for byte in word.bytes().chain(std::iter::once(WORD_SEPARATOR)) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    hash
}

#[cfg(test)]
#[path = "shingles_tests.rs"]
mod tests;
