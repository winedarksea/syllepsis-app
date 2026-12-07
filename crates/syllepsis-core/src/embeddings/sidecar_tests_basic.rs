//! Round trip and per-part freshness of the text and image vectors.

use super::*;
use crate::model::ObjectType;

fn fingerprint() -> EmbeddingModelFingerprint {
    EmbeddingModelFingerprint {
        model_id: crate::onnx::manifest::EMBEDDINGGEMMA_ID.into(),
        model_revision: "abc".into(),
        quantization: "q4".into(),
        dimensions: 3,
        input_policy_version: INPUT_POLICY_VERSION.into(),
    }
}

#[test]
fn binary_sidecar_round_trips() {
    let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
    note.summary = "Summary".into();
    note.body = "Body".into();
    let sidecar = NoteEmbeddingSidecar::new(
        &note,
        fingerprint(),
        &TextEmbeddingPolicy::from_config(&crate::config::EmbeddingConfig::default()),
        Some(Embedding::new(vec![1.0, 0.0, 0.0])),
        Some(Embedding::new(vec![0.0, 1.0, 0.0])),
    );
    assert_eq!(decode(&encode(&sidecar).unwrap()).unwrap(), sidecar);
}

#[test]
fn title_changes_invalidate_both_vectors() {
    let mut note = Note::new(ObjectType::Note, "Title", "syllepsis_001");
    note.summary = "Summary".into();
    note.body = "Body".into();
    let sidecar = NoteEmbeddingSidecar::new(
        &note,
        fingerprint(),
        &TextEmbeddingPolicy::from_config(&crate::config::EmbeddingConfig::default()),
        Some(Embedding::new(vec![1.0, 0.0, 0.0])),
        Some(Embedding::new(vec![0.0, 1.0, 0.0])),
    );
    note.title = "Changed".into();
    assert!(!sidecar.summary_is_fresh(&note));
    let policy = TextEmbeddingPolicy::from_config(&crate::config::EmbeddingConfig::default());
    assert!(!sidecar.full_note_is_fresh(&note, &policy));
}

fn text_only_sidecar() -> NoteEmbeddingSidecar {
    let mut note = Note::new(ObjectType::Picture, "Title", "syllepsis_001");
    note.body = "Body".into();
    NoteEmbeddingSidecar::new(
        &note,
        fingerprint(),
        &TextEmbeddingPolicy::from_config(&crate::config::EmbeddingConfig::default()),
        None,
        Some(Embedding::new(vec![0.0, 1.0, 0.0])),
    )
}

const ASSET: &str = "01JASSETULID0000000000000";
const HASH: [u8; 32] = [7; 32];

#[test]
fn image_vectors_and_unembeddable_verdicts_round_trip() {
    let vector = StoredImageEmbedding::vector(ASSET, HASH, Embedding::new(vec![0.0, 0.0, 2.0]));
    assert_eq!(
        vector.embedding().unwrap().0,
        vec![0.0, 0.0, 1.0],
        "stored normalized"
    );
    let verdict = StoredImageEmbedding::unembeddable(ASSET, HASH, "image too large");
    for image in [vector, verdict] {
        let sidecar = text_only_sidecar().with_image(Some(image));
        assert_eq!(decode(&encode(&sidecar).unwrap()).unwrap(), sidecar);
    }
}

#[test]
fn a_schema_two_sidecar_decodes_without_an_image() {
    let sidecar = text_only_sidecar();
    let mut bytes = encode(&sidecar).unwrap();
    // Schema 2 ends at the passage set: drop the image marker and restamp the version.
    assert_eq!(bytes.pop(), Some(0));
    bytes[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&2u32.to_le_bytes());
    assert_eq!(decode(&bytes).unwrap(), sidecar);
}

#[test]
fn image_freshness_follows_the_expectation() {
    use crate::embeddings::image_source::{NoteImageExpectation, NoteImageSource};
    let with_image = text_only_sidecar().with_image(Some(StoredImageEmbedding::vector(
        ASSET,
        HASH,
        Embedding::new(vec![1.0, 0.0, 0.0]),
    )));
    let without_image = text_only_sidecar();
    let available = |source_hash| {
        NoteImageExpectation::Available(NoteImageSource {
            asset_uuid: ASSET.into(),
            path: "assets/picture.png".into(),
            source_hash,
        })
    };
    let unavailable = |asset_uuid: &str| NoteImageExpectation::Unavailable {
        asset_uuid: asset_uuid.into(),
    };
    assert!(with_image.image_is_fresh(&available(HASH)));
    assert!(!with_image.image_is_fresh(&available([8; 32])));
    assert!(!without_image.image_is_fresh(&available(HASH)));
    // Bytes not here yet: keep what was embedded from the same asset; queue nothing.
    assert!(with_image.image_is_fresh(&unavailable(ASSET)));
    assert!(!with_image.image_is_fresh(&unavailable("another-asset")));
    assert!(without_image.image_is_fresh(&unavailable(ASSET)));
    // Embedding turned off (or the note lost its image): a stored image part is stale.
    assert!(!with_image.image_is_fresh(&NoteImageExpectation::NotApplicable));
    assert!(without_image.image_is_fresh(&NoteImageExpectation::NotApplicable));
}

#[test]
fn image_section_bounds_are_enforced() {
    let long_reason = "é".repeat(2_000);
    let verdict = StoredImageEmbedding::unembeddable(ASSET, HASH, &long_reason);
    let crate::embeddings::sidecar_images::StoredImageOutcome::Unembeddable(stored) =
        &verdict.outcome
    else {
        panic!("verdict expected");
    };
    assert!(stored.len() <= 1024 && stored.chars().all(|c| c == 'é'));
    let mut bytes = encode(&text_only_sidecar()).unwrap();
    *bytes.last_mut().unwrap() = 9;
    assert!(decode(&bytes).is_err(), "unknown image marker");
    let wrong_width = text_only_sidecar().with_image(Some(StoredImageEmbedding::vector(
        ASSET,
        HASH,
        Embedding::new(vec![1.0, 0.0]),
    )));
    assert!(encode(&wrong_width).is_err());
}

#[test]
fn corrupt_image_sections_are_rejected_on_decode() {
    let image = StoredImageEmbedding::unembeddable(ASSET, HASH, "reason");
    let good = encode(&text_only_sidecar().with_image(Some(image))).unwrap();
    // The image section is the tail: marker, uuid length + bytes, hash, tag, reason length + bytes.
    let section_start = good.len() - (1 + 4 + ASSET.len() + 32 + 1 + 4 + "reason".len());
    let uuid_length_at = section_start + 1;
    let tag_at = uuid_length_at + 4 + ASSET.len() + 32;
    let reason_length_at = tag_at + 1;
    let corrupt = |at: usize, bytes: &[u8]| {
        let mut copy = good.clone();
        copy[at..at + bytes.len()].copy_from_slice(bytes);
        copy
    };
    assert!(decode(&good).is_ok());
    assert!(
        decode(&corrupt(uuid_length_at, &65u32.to_le_bytes())).is_err(),
        "uuid too long"
    );
    assert!(
        decode(&corrupt(tag_at, &[7])).is_err(),
        "unknown outcome tag"
    );
    assert!(
        decode(&corrupt(reason_length_at, &1025u32.to_le_bytes())).is_err(),
        "reason too long"
    );
    assert!(decode(&good[..good.len() - 2]).is_err(), "truncated reason");
}
