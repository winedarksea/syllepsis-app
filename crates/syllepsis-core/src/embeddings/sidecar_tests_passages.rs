//! Schema-2 passage sections: round trip, bounded decoding, and schema-1 files.

use super::*;
use crate::embeddings::quantized::QuantizedEmbedding;
use crate::embeddings::sidecar_passages::{passage_text_hash, StoredPassage};
use crate::model::ObjectType;

const DIMENSIONS: usize = 3;

fn fingerprint(input_policy_version: &str) -> EmbeddingModelFingerprint {
    EmbeddingModelFingerprint {
        model_id: "embeddinggemma-2".into(),
        model_revision: "abc".into(),
        quantization: "q4".into(),
        dimensions: DIMENSIONS,
        input_policy_version: input_policy_version.into(),
    }
}

fn note() -> Note {
    let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
    note.body = "first paragraph\n\nsecond paragraph".into();
    note
}

fn passage(byte_start: u32, byte_end: u32, values: [f32; DIMENSIONS]) -> StoredPassage {
    StoredPassage {
        byte_start,
        byte_end,
        text_hash: passage_text_hash("book", "text"),
        vector: QuantizedEmbedding::quantize(&Embedding::new(values.to_vec())),
    }
}

fn sidecar_with_passages(passages: Vec<StoredPassage>) -> NoteEmbeddingSidecar {
    let note = note();
    NoteEmbeddingSidecar::new(
        &note,
        fingerprint(INPUT_POLICY_VERSION),
        &crate::embeddings::freshness::TextEmbeddingPolicy::from_config(
            &crate::config::EmbeddingConfig::default(),
        ),
        None,
        Some(Embedding::new(vec![0.0, 1.0, 0.0])),
    )
    .with_passage_set(StoredPassageSet {
        body_hash: passage_body_hash(&note.body, &PassageConfig::default()),
        passages,
    })
}

#[test]
fn passage_set_round_trips_and_is_fresh_for_the_same_body() {
    let sidecar = sidecar_with_passages(vec![
        passage(0, 15, [1.0, 0.0, 0.0]),
        passage(17, 33, [0.0, 0.0, 1.0]),
    ]);
    let decoded = decode_for_model_dimensions(&encode(&sidecar).unwrap(), DIMENSIONS).unwrap();
    assert_eq!(decoded, sidecar);
    let mut note = note();
    let cfg = PassageConfig::default();
    assert!(decoded.passage_set_is_fresh(&note, &cfg));
    note.body.push_str(" edited");
    assert!(!decoded.passage_set_is_fresh(&note, &cfg));
    let other_limits = PassageConfig {
        max_passage_words: 50,
        ..PassageConfig::default()
    };
    assert!(!decoded.passage_set_is_fresh(&self::note(), &other_limits));
}

#[test]
fn schema_one_file_is_a_retired_schema_and_a_future_one_is_unsupported() {
    let mut bytes = encode(&sidecar_with_passages(Vec::new())).unwrap();
    bytes[8..12].copy_from_slice(&1u32.to_le_bytes());
    assert!(is_retired_schema_error(&decode(&bytes).unwrap_err()));
    bytes[8..12].copy_from_slice(&(SIDECAR_SCHEMA_VERSION + 1).to_le_bytes());
    let error = decode(&bytes).unwrap_err();
    assert!(!is_retired_schema_error(&error));
    assert!(
        error.to_string().contains("unsupported schema version"),
        "{error}"
    );
}

#[test]
fn out_of_order_or_empty_passage_ranges_are_rejected() {
    for passages in [
        vec![
            passage(10, 20, [1.0, 0.0, 0.0]),
            passage(5, 8, [1.0, 0.0, 0.0]),
        ],
        vec![passage(4, 4, [1.0, 0.0, 0.0])],
        vec![
            passage(0, 10, [1.0, 0.0, 0.0]),
            passage(9, 12, [1.0, 0.0, 0.0]),
        ],
    ] {
        let sidecar = sidecar_with_passages(passages);
        assert!(encode(&sidecar).is_err());
        // A hand-built file with the same ranges fails decoding too.
        let mut bytes = encode(&sidecar_with_passages(Vec::new())).unwrap();
        let count_offset = bytes.len() - 4;
        bytes.truncate(count_offset);
        let mut section = Vec::new();
        write_passage_set(&mut section, sidecar.passage_set.as_ref());
        bytes.extend_from_slice(&section[1 + 32..]);
        assert!(decode(&bytes).is_err());
    }
}

#[test]
fn passage_count_above_the_limit_is_rejected_before_allocating() {
    let mut bytes = encode(&sidecar_with_passages(Vec::new())).unwrap();
    let count_offset = bytes.len() - 4;
    bytes[count_offset..].copy_from_slice(&u32::MAX.to_le_bytes());
    let error = decode(&bytes).unwrap_err();
    assert!(error.to_string().contains("limit"), "{error}");
    // Under the limit but larger than the file: refused by the remaining-bytes check.
    bytes[count_offset..].copy_from_slice(&1_000u32.to_le_bytes());
    let error = decode(&bytes).unwrap_err();
    assert!(error.to_string().contains("exceed"), "{error}");
}

#[test]
fn passage_vector_length_must_equal_the_model_dimensions() {
    let mut wide = passage(0, 5, [1.0, 0.0, 0.0]);
    wide.vector.values = vec![1, 2, 3, 4].into_boxed_slice();
    assert!(encode(&sidecar_with_passages(vec![wide])).is_err());
}

#[test]
fn a_document_budget_change_stales_only_the_full_note_vector() {
    let sidecar = sidecar_with_passages(vec![passage(0, 15, [1.0, 0.0, 0.0])]);
    let note = note();
    let mut config = crate::config::EmbeddingConfig::default();
    config.max_document_tokens *= 2;
    let doubled = crate::embeddings::freshness::TextEmbeddingPolicy::from_config(&config);
    assert!(!sidecar.full_note_is_fresh(&note, &doubled));
    assert!(sidecar.summary_is_fresh(&note));
    assert!(sidecar.passage_set_is_fresh(&note, &doubled.passages));
}
