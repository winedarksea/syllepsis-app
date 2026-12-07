//! [`NoteVectors::from_sidecar`]: per-vector freshness, centroid fallback, image parts and passage
//! carry-over.

use super::*;
use crate::embeddings::hashing::HashingEmbedder;
use crate::embeddings::image_source::NoteImageExpectation::{self, NotApplicable};
use crate::embeddings::image_source::NoteImageSource;
use crate::embeddings::passage_set::build_passage_set;
use crate::embeddings::sidecar_images::StoredImageEmbedding;
use crate::model::ObjectType;

fn note(title: &str, body: &str) -> Note {
    let mut n = Note::new(ObjectType::Note, title, "syllepsis_001");
    n.body = body.to_string();
    n
}

fn text_policy() -> TextEmbeddingPolicy {
    TextEmbeddingPolicy {
        passages: crate::config::PassageConfig {
            min_passage_words: 1,
            ..crate::config::PassageConfig::default()
        },
        ..TextEmbeddingPolicy::from_config(&EmbeddingConfig::default())
    }
}

fn sidecar_fingerprint() -> crate::embeddings::EmbeddingModelFingerprint {
    crate::embeddings::EmbeddingModelFingerprint {
        model_id: "test-model".into(),
        model_revision: "r1".into(),
        quantization: "fp32".into(),
        dimensions: 2,
        input_policy_version: crate::embeddings::INPUT_POLICY_VERSION.into(),
    }
}

fn embedded_sidecar(note: &Note) -> NoteEmbeddingSidecar {
    let passage_set = build_passage_set(
        &HashingEmbedder::new(2),
        note,
        &text_policy().passages,
        "test-book",
        None,
    )
    .unwrap();
    NoteEmbeddingSidecar::new(
        note,
        sidecar_fingerprint(),
        &text_policy(),
        Some(Embedding::new(vec![1.0, 0.0])),
        Some(Embedding::new(vec![0.0, 1.0])),
    )
    .with_passage_set(passage_set)
}

fn note_with_summary(summary: &str, body: &str) -> Note {
    let mut n = note("Title", body);
    n.summary = summary.into();
    n
}

#[test]
fn body_only_edit_falls_back_to_the_fresh_summary_vector() {
    let mut n = note_with_summary("short summary", "original body");
    let sidecar = embedded_sidecar(&n);
    n.body = "rewritten body".into();
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable);
    assert_eq!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::Summary,
            passages_fresh: false,
        }
    );
    assert_eq!(vectors.centroid, Embedding::new(vec![1.0, 0.0]));
    assert_eq!(
        vectors.parts.len(),
        1,
        "the stale full-note vector is dropped"
    );
    assert!(vectors.full_note.is_none());
}

#[test]
fn summary_only_edit_keeps_the_full_note_centroid() {
    let mut n = note_with_summary("short summary", "body");
    let sidecar = embedded_sidecar(&n);
    n.summary = "a different summary".into();
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable);
    assert_eq!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::FullNote,
            passages_fresh: true,
        }
    );
    assert_eq!(vectors.centroid, Embedding::new(vec![0.0, 1.0]));
    assert!(vectors.summary.is_none());
}

#[test]
fn body_edit_without_a_summary_awaits_re_embedding() {
    let mut n = note_with_summary("", "original body");
    let sidecar = NoteEmbeddingSidecar::new(
        &n,
        sidecar_fingerprint(),
        &text_policy(),
        None,
        Some(Embedding::new(vec![0.0, 1.0])),
    );
    n.body = "rewritten body".into();
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable);
    assert_eq!(
        vectors.status,
        NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Stale)
    );
    assert!(!vectors.has_semantic_signal());
    assert!(vectors.parts.is_empty());
}

#[test]
fn a_note_without_text_is_no_text_whatever_its_sidecar_says() {
    let mut n = note_with_summary("summary", "body");
    let sidecar = embedded_sidecar(&n);
    n.title.clear();
    n.summary.clear();
    n.body = "  \n".into();
    assert_eq!(
        NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable).status,
        NoteEmbeddingStatus::NoText
    );
    assert!(!note_has_embeddable_text(&n));
}

#[test]
fn passages_are_carried_while_the_body_matches_and_dropped_after_an_edit() {
    let mut n = note_with_summary("summary", "kitchen wiring panel\n\ngarden roses soil");
    let sidecar = embedded_sidecar(&n);
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable);
    let passages = vectors
        .passages
        .as_ref()
        .expect("passage set matches the body");
    assert_eq!(passages.len(), 2);
    let second = passages.get(1).unwrap();
    assert_eq!(
        &n.body[second.byte_start as usize..second.byte_end as usize],
        "garden roses soil"
    );
    assert!(matches!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            passages_fresh: true,
            ..
        }
    ));

    n.summary = "edited summary".into();
    assert!(
        NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable)
            .passages
            .is_some()
    );
    n.body.push_str(" compost");
    let edited = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable);
    assert!(edited.passages.is_none());
}

#[test]
fn a_sidecar_without_a_passage_set_is_embedded_with_stale_passages() {
    let n = note_with_summary("summary", "body");
    let mut sidecar = embedded_sidecar(&n);
    sidecar.passage_set = None;
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &NotApplicable);
    assert_eq!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::FullNote,
            passages_fresh: false,
        }
    );
}

const ASSET: &str = "01JASSETULID0000000000000";
const IMAGE_HASH: [u8; 32] = [3; 32];

fn picture(title: &str) -> Note {
    let mut n = Note::new(ObjectType::Picture, title, "syllepsis_001");
    n.asset = Some(crate::model::AssetMetadata {
        uuid: ASSET.into(),
        media_type: "image/png".into(),
        intrinsic_dimensions: (64, 48),
        original_filename: "sunset.png".into(),
    });
    n
}

fn image_present() -> NoteImageExpectation {
    NoteImageExpectation::Available(NoteImageSource {
        asset_uuid: ASSET.into(),
        path: "assets/picture.png".into(),
        source_hash: IMAGE_HASH,
    })
}

/// A picture sidecar with a summary-less full-note vector `[0, 1]` and image vector `[1, 0]`.
fn picture_sidecar(note: &Note, image: StoredImageEmbedding) -> NoteEmbeddingSidecar {
    NoteEmbeddingSidecar::new(
        note,
        sidecar_fingerprint(),
        &text_policy(),
        None,
        Some(Embedding::new(vec![0.0, 1.0])),
    )
    .with_image(Some(image))
}

fn image_vector() -> StoredImageEmbedding {
    StoredImageEmbedding::vector(ASSET, IMAGE_HASH, Embedding::new(vec![1.0, 0.0]))
}

#[test]
fn text_and_image_centroid_is_their_normalized_mean() {
    let n = picture("Sunset");
    let vectors = NoteVectors::from_sidecar(
        &n,
        &picture_sidecar(&n, image_vector()),
        &text_policy(),
        &image_present(),
    );
    assert!(matches!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::TextAndImage,
            ..
        }
    ));
    let half = std::f32::consts::FRAC_1_SQRT_2;
    assert!(
        (vectors.centroid.0[0] - half).abs() < 1e-6 && (vectors.centroid.0[1] - half).abs() < 1e-6
    );
    assert_eq!(vectors.parts.len(), 2, "full note and image");
    assert_eq!(vectors.image, Some(Embedding::new(vec![1.0, 0.0])));
    // A query matching only the pixels still finds the note through its image part.
    assert!((vectors.best_similarity(&Embedding::new(vec![1.0, 0.0])) - 1.0).abs() < 1e-6);
}

#[test]
fn an_untitled_picture_is_its_image_vector() {
    let n = picture("");
    let sidecar = NoteEmbeddingSidecar::new(&n, sidecar_fingerprint(), &text_policy(), None, None)
        .with_image(Some(image_vector()));
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &image_present());
    assert!(matches!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::Image,
            ..
        }
    ));
    assert_eq!(vectors.centroid, Embedding::new(vec![1.0, 0.0]));
}

#[test]
fn stale_or_unembeddable_images_leave_the_text_centroid() {
    let n = picture("Sunset");
    let replaced = NoteImageExpectation::Available(NoteImageSource {
        source_hash: [4; 32],
        ..match image_present() {
            NoteImageExpectation::Available(source) => source,
            _ => unreachable!(),
        }
    });
    let unembeddable = StoredImageEmbedding::unembeddable(ASSET, IMAGE_HASH, "too large");
    for (image, expectation) in [
        (image_vector(), replaced),
        (unembeddable, image_present()),
        // Image embedding turned off: the stored part no longer belongs.
        (image_vector(), NotApplicable),
    ] {
        let vectors = NoteVectors::from_sidecar(
            &n,
            &picture_sidecar(&n, image),
            &text_policy(),
            &expectation,
        );
        assert!(matches!(
            vectors.status,
            NoteEmbeddingStatus::Embedded {
                centroid_source: CentroidSource::FullNote,
                ..
            }
        ));
        assert_eq!(vectors.image, None);
        assert_eq!(vectors.parts.len(), 1);
    }
}

#[test]
fn an_image_still_syncing_keeps_its_stored_vector() {
    let n = picture("Sunset");
    let unavailable = NoteImageExpectation::Unavailable {
        asset_uuid: ASSET.into(),
    };
    let vectors = NoteVectors::from_sidecar(
        &n,
        &picture_sidecar(&n, image_vector()),
        &text_policy(),
        &unavailable,
    );
    assert!(vectors.image.is_some());
}

#[test]
fn an_untitled_picture_with_an_unembeddable_image_has_no_text() {
    let n = picture("");
    let verdict = StoredImageEmbedding::unembeddable(ASSET, IMAGE_HASH, "too large");
    let sidecar = NoteEmbeddingSidecar::new(&n, sidecar_fingerprint(), &text_policy(), None, None)
        .with_image(Some(verdict));
    // Every part is fresh, so the worker never requeues it: it must not read as awaiting.
    assert!(sidecar.summary_is_fresh(&n) && sidecar.full_note_is_fresh(&n, &text_policy()));
    assert!(sidecar.image_is_fresh(&image_present()));
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &image_present());
    assert_eq!(vectors.status, NoteEmbeddingStatus::NoText);
    // Not yet synced, nothing stored: it will be embedded once it arrives.
    let unsynced = NoteEmbeddingSidecar::new(&n, sidecar_fingerprint(), &text_policy(), None, None);
    let unavailable = NoteImageExpectation::Unavailable {
        asset_uuid: ASSET.into(),
    };
    assert_eq!(
        NoteVectors::from_sidecar(&n, &unsynced, &text_policy(), &unavailable).status,
        NoteEmbeddingStatus::Awaiting(AwaitingEmbeddingReason::Stale)
    );
}

#[test]
fn a_picture_with_stale_text_is_found_by_its_image_meanwhile() {
    let mut n = picture("Sunset");
    n.body = "original caption".into();
    let sidecar = picture_sidecar(&n, image_vector());
    n.body = "rewritten caption".into();
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy(), &image_present());
    assert!(matches!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::Image,
            ..
        }
    ));
    assert_eq!(vectors.parts, vec![Embedding::new(vec![1.0, 0.0])]);
}
