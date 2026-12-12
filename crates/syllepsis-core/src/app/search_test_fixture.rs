//! A deterministic book for search regression and timing tests. Note ids, text, categories, dates
//! and lifecycle flags are all fixed, so a ranking (ties included) reproduces exactly across runs.
//! Some notes repeat their predecessor's text (tied scores), some have no body, no sidecar
//! (awaiting embedding), no category, or sit in the archive or trash.

use chrono::{DateTime, Duration, TimeZone, Utc};

use crate::embeddings::repository::write_test_sidecars;
use crate::embeddings::{
    configured_model_fingerprint, Embedding, EmbeddingProvider, HashingEmbedder,
};
use crate::id::NoteId;
use crate::model::{Note, ObjectType};
use crate::storage::{Book, NoteStore};

pub(crate) const FIXTURE_CATEGORIES: [&str; 5] =
    ["garden", "electrical", "kitchen", "windows", "plumbing"];

const FIXTURE_VOCABULARY: [&str; 48] = [
    "compost",
    "soil",
    "roses",
    "garden",
    "watering",
    "seedlings",
    "mulch",
    "hedge",
    "breaker",
    "panel",
    "wiring",
    "outlet",
    "circuit",
    "fuse",
    "kitchen",
    "oven",
    "counter",
    "sink",
    "cabinet",
    "tile",
    "window",
    "frame",
    "insulation",
    "draft",
    "glazing",
    "sill",
    "pipe",
    "valve",
    "drain",
    "boiler",
    "radiator",
    "leak",
    "the",
    "and",
    "of",
    "a",
    "with",
    "for",
    "budget",
    "estimate",
    "contractor",
    "schedule",
    "permit",
    "inspection",
    "repair",
    "paint",
    "ladder",
    "measure",
];

const WORDS_PER_PARAGRAPH: usize = 25;
const MAXIMUM_BODY_WORDS: u64 = 90;
const FIXTURE_EPOCH_SECONDS: i64 = 1_767_225_600; // 2026-01-01T00:00:00Z
/// Fixed ulid timestamp base, so ids (and the id-sorted corpus order) never change.
const FIXTURE_ULID_EPOCH_MILLIS: u64 = 1_767_225_600_000;

pub(crate) struct SearchFixtureBook {
    pub _dir: tempfile::TempDir,
    pub book: Book,
    pub note_ids: Vec<NoteId>,
}

/// A book of `note_count` fixture notes; every note except the "awaiting embedding" ones gets a
/// hashing-embedder sidecar.
pub(crate) fn search_fixture_book(note_count: usize) -> SearchFixtureBook {
    let dir = tempfile::tempdir().unwrap();
    let book = Book::create(dir.path(), "Search fixture").unwrap();
    let mut previous: Option<Note> = None;
    let mut note_ids = Vec::with_capacity(note_count);
    for index in 0..note_count {
        let note = fixture_note(&book, index, previous.as_ref());
        book.save_note(&note).unwrap();
        note_ids.push(note.id.clone());
        previous = Some(note);
    }
    let embedded: Vec<Note> = book
        .store
        .read_all_notes()
        .unwrap()
        .into_iter()
        .filter(|note| !awaits_embedding(fixture_index(note)))
        .collect();
    write_test_sidecars(&book, &embedded);
    SearchFixtureBook {
        _dir: dir,
        book,
        note_ids,
    }
}

/// The query embedding the sidecars' vector space expects (the hashing embedder at the
/// configured model's dimensions).
pub(crate) fn fixture_query_embedding(book: &Book, query: &str) -> Embedding {
    let dimensions = configured_model_fingerprint(&book.config.embedding)
        .unwrap()
        .dimensions;
    HashingEmbedder::new(dimensions).embed_query(query)
}

fn fixture_note(book: &Book, index: usize, previous: Option<&Note>) -> Note {
    let mut words = FixtureWords::seeded(index as u64);
    let (title, summary, body) = match previous {
        // Same text as the previous note: ties in every lane.
        Some(previous) if index % 17 == 5 => (
            previous.title.clone(),
            previous.summary.clone(),
            previous.body.clone(),
        ),
        _ => {
            let title = words.take(2).join(" ");
            let summary = if index.is_multiple_of(4) {
                words.take(6).join(" ")
            } else {
                String::new()
            };
            let body = if index % 29 == 4 {
                String::new()
            } else {
                let word_count = words.next_below(MAXIMUM_BODY_WORDS) as usize;
                words
                    .take(word_count)
                    .chunks(WORDS_PER_PARAGRAPH)
                    .map(|paragraph| paragraph.join(" "))
                    .collect::<Vec<_>>()
                    .join("\n\n")
            };
            (title, summary, body)
        }
    };
    let ulid = ulid::Ulid::from_parts(FIXTURE_ULID_EPOCH_MILLIS + index as u64, index as u128)
        .to_string()
        .to_lowercase();
    let mut note = Note::new(
        ObjectType::Note,
        title.clone(),
        book.config.markdown.dialect_version.clone(),
    );
    note.id = NoteId::with_ulid(ObjectType::Note.id_prefix(), &title, &ulid);
    note.summary = summary;
    note.body = body;
    note.categories = fixture_categories(index);
    let written_at = fixture_time(index);
    note.metadata.dates.created = written_at;
    note.metadata.dates.updated = written_at;
    note.metadata.classification.starred = index.is_multiple_of(7);
    note.metadata.lifecycle.archived = index % 11 == 3;
    if index % 19 == 7 {
        note.metadata.lifecycle.marked_for_deletion_at = Some(written_at);
    }
    note
}

fn fixture_categories(index: usize) -> Vec<String> {
    if index % 13 == 12 {
        return Vec::new();
    }
    let primary = FIXTURE_CATEGORIES[index % FIXTURE_CATEGORIES.len()];
    let mut categories = vec![primary.to_string()];
    if index.is_multiple_of(6) {
        let secondary = FIXTURE_CATEGORIES[(index / 6) % FIXTURE_CATEGORIES.len()];
        if secondary != primary {
            categories.push(secondary.to_string());
        }
    }
    categories
}

fn fixture_time(index: usize) -> DateTime<Utc> {
    Utc.timestamp_opt(FIXTURE_EPOCH_SECONDS, 0).unwrap() + Duration::hours(index as i64)
}

fn awaits_embedding(index: usize) -> bool {
    index % 23 == 9
}

/// The fixture index a note was minted from, recovered from its ulid's random part.
fn fixture_index(note: &Note) -> usize {
    let ulid = ulid::Ulid::from_string(note.id.ulid()).unwrap();
    ulid.random() as usize
}

/// A seeded linear congruential generator over the vocabulary: deterministic on every platform.
struct FixtureWords {
    state: u64,
}

impl FixtureWords {
    fn seeded(seed: u64) -> FixtureWords {
        FixtureWords {
            state: seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1),
        }
    }

    fn next_below(&mut self, bound: u64) -> u64 {
        self.state = self
            .state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.state >> 33) % bound
    }

    fn take(&mut self, count: usize) -> Vec<&'static str> {
        (0..count)
            .map(|_| FIXTURE_VOCABULARY[self.next_below(FIXTURE_VOCABULARY.len() as u64) as usize])
            .collect()
    }
}
