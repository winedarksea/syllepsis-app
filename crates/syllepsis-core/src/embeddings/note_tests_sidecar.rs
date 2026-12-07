//! [`NoteVectors::from_sidecar`]: per-vector freshness, centroid fallback and passage carry-over.

use super::*;
use crate::embeddings::hashing::HashingEmbedder;
use crate::embeddings::passage_set::build_passage_set;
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
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy());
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
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy());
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
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy());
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
        NoteVectors::from_sidecar(&n, &sidecar, &text_policy()).status,
        NoteEmbeddingStatus::NoText
    );
    assert!(!note_has_embeddable_text(&n));
}

#[test]
fn passages_are_carried_while_the_body_matches_and_dropped_after_an_edit() {
    let mut n = note_with_summary("summary", "kitchen wiring panel\n\ngarden roses soil");
    let sidecar = embedded_sidecar(&n);
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy());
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
    assert!(NoteVectors::from_sidecar(&n, &sidecar, &text_policy())
        .passages
        .is_some());
    n.body.push_str(" compost");
    let edited = NoteVectors::from_sidecar(&n, &sidecar, &text_policy());
    assert!(edited.passages.is_none());
}

#[test]
fn a_sidecar_without_a_passage_set_is_embedded_with_stale_passages() {
    let n = note_with_summary("summary", "body");
    let mut sidecar = embedded_sidecar(&n);
    sidecar.passage_set = None;
    let vectors = NoteVectors::from_sidecar(&n, &sidecar, &text_policy());
    assert_eq!(
        vectors.status,
        NoteEmbeddingStatus::Embedded {
            centroid_source: CentroidSource::FullNote,
            passages_fresh: false,
        }
    );
}
