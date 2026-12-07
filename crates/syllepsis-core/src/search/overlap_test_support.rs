//! Test fixtures shared by the shingle, overlap and overlap-cache tests: paragraphs with
//! disjoint vocabularies and an in-memory corpus embedded with the hashing embedder.

use crate::config::Config;
use crate::embeddings::note::{CentroidSource, NoteEmbeddingStatus, NoteVectors};
use crate::embeddings::PassageVectors;
use crate::embeddings::{segment_passages, EmbeddingProvider, HashingEmbedder, QuantizedEmbedding};
use crate::model::{Note, ObjectType};
use crate::search::semantic_corpus::SemanticCorpus;

pub(crate) const WORDS_PER_TEST_PARAGRAPH: usize = 40;

/// A paragraph whose words appear in no other seed's paragraph (letters only, so every
/// tokenizer keeps them whole).
pub(crate) fn distinct_paragraph(seed: usize) -> String {
    (0..WORDS_PER_TEST_PARAGRAPH)
        .map(|word_index| letters_for(seed * 1_000 + word_index))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Paragraphs for `seeds`, separated by blank lines.
pub(crate) fn body_of_paragraphs(seeds: impl IntoIterator<Item = usize>) -> String {
    seeds
        .into_iter()
        .map(distinct_paragraph)
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn letters_for(mut number: usize) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push(b'a' + (number % 26) as u8);
        number /= 26;
        if number == 0 {
            break;
        }
    }
    letters.extend_from_slice(b"q");
    String::from_utf8(letters).expect("ascii letters")
}

pub(crate) fn test_note(title: &str, body: &str) -> Note {
    let mut note = Note::new(ObjectType::Note, title, "syllepsis_001");
    note.body = body.to_string();
    note
}

/// Vectors as a fresh v2 sidecar would give them: a full-note centroid and one int8 vector per
/// segmented passage.
pub(crate) fn embedded_vectors(note: &Note, config: &Config) -> NoteVectors {
    let provider = HashingEmbedder::new(config.embedding.dimensions);
    let centroid = provider.embed(&note.body);
    let spans = segment_passages(&note.body, &config.embedding.passages);
    let mut passages = PassageVectors::with_capacity(provider.dimensions(), spans.len());
    for span in spans {
        let vector = QuantizedEmbedding::quantize(&provider.embed(&span.text));
        passages.push(span.byte_start as u32, span.byte_end as u32, vector.view());
    }
    NoteVectors {
        note_id: note.id.clone(),
        centroid: centroid.clone(),
        parts: vec![centroid],
        summary: None,
        full_note: None,
        image: None,
        passages: Some(std::sync::Arc::new(passages)),
        status: NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::FullNote,
            passages_fresh: true,
        },
    }
}

/// A corpus of `notes` sorted by id like the cache builds it.
pub(crate) fn embedded_corpus(mut notes: Vec<Note>, config: &Config) -> SemanticCorpus {
    notes.sort_by(|left, right| left.id.as_str().cmp(right.id.as_str()));
    let vectors = notes
        .iter()
        .map(|note| embedded_vectors(note, config))
        .collect();
    SemanticCorpus::new(notes, vectors)
}
