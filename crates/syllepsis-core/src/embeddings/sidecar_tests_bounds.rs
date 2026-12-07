//! Corrupt or foreign sidecar headers are rejected before any header-sized allocation.

use super::*;
use crate::model::ObjectType;

fn fingerprint(dimensions: usize) -> EmbeddingModelFingerprint {
    EmbeddingModelFingerprint {
        model_id: "embeddinggemma-2".into(),
        model_revision: "abc".into(),
        quantization: "q4".into(),
        dimensions,
        input_policy_version: INPUT_POLICY_VERSION.into(),
    }
}

fn valid_sidecar_bytes(dimensions: usize) -> Vec<u8> {
    let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
    note.body = "Body".into();
    let mut values = vec![0.0; dimensions];
    values[0] = 1.0;
    let sidecar = NoteEmbeddingSidecar::new(
        &note,
        fingerprint(dimensions),
        &crate::embeddings::freshness::TextEmbeddingPolicy::from_config(
            &crate::config::EmbeddingConfig::default(),
        ),
        None,
        Some(Embedding::new(values)),
    );
    encode(&sidecar).unwrap()
}

/// Header bytes up to (not including) the model dimensions field, followed by `dimensions`.
fn header_claiming(dimensions: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&SIDECAR_SCHEMA_VERSION.to_le_bytes());
    out.extend_from_slice(&0i64.to_le_bytes());
    for value in ["ulid", "embeddinggemma-2", "abc", "q4"] {
        write_string(&mut out, value).unwrap();
    }
    out.extend_from_slice(&dimensions.to_le_bytes());
    write_string(&mut out, INPUT_POLICY_VERSION).unwrap();
    out
}

#[test]
fn decode_for_model_rejects_header_dimensions_that_differ_from_the_model() {
    let bytes = valid_sidecar_bytes(3);
    let error = decode_for_model_dimensions(&bytes, 768).unwrap_err();
    assert!(error.to_string().contains("dimensions"), "{error}");
    assert!(decode_for_model_dimensions(&bytes, 3).is_ok());
}

#[test]
fn decode_rejects_vector_dimensions_larger_than_the_file() {
    let mut bytes = header_claiming(u32::MAX);
    bytes.push(1);
    bytes.extend_from_slice(&[0u8; 32]);
    bytes.extend_from_slice(&u32::MAX.to_le_bytes());
    let error = decode(&bytes).unwrap_err();
    assert!(error.to_string().contains("exceed"), "{error}");
}

#[test]
fn decode_rejects_string_lengths_larger_than_the_file() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&SIDECAR_SCHEMA_VERSION.to_le_bytes());
    bytes.extend_from_slice(&0i64.to_le_bytes());
    bytes.extend_from_slice(&u32::MAX.to_le_bytes());
    let error = decode(&bytes).unwrap_err();
    assert!(error.to_string().contains("exceed"), "{error}");
}

#[test]
fn read_sidecar_for_model_rejects_a_foreign_dimension_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("note.vec");
    std::fs::write(&path, valid_sidecar_bytes(3)).unwrap();
    assert!(read_sidecar_for_model_dimensions(&path, 256).is_err());
    assert!(read_sidecar_for_model_dimensions(&path, 3).is_ok());
}
